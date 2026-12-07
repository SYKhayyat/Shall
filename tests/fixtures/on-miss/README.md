# On-miss fixture (C45, `#124`)

A command the shell could not find, declared and installed — driven through the built binary
against a package manager that has four packages in it, three of which cannot be installed.

| File | What it is |
|---|---|
| `bin/luarocks` | stands in for `luarocks`, a built-in manager row, and logs every call to `$ON_MISS_ROOT/argv`. `hello` installs a program of that name into `$ON_MISS_ROOT/bin`. `broken` is found and its install exits 1. `ghost` is found, its install exits 0, and nothing is installed or listed. `mute` is `ghost`, after which `list` fails |
| `on-pty.py` | runs a command on a terminal and types at it — `apply` refuses to act without one, so the path a shell handler takes can only be driven from one |
| `run.sh` | sets up a throwaway config whose `priority` is `luarocks`, runs every case, prints one `ok` / `FAIL` / `skip` line per check |
| `expected.txt` | what `run.sh` printed on 2026-11-30 (macOS, zsh 5.9, bash 3.2) |

```bash
cargo build
tests/fixtures/on-miss/run.sh target/debug/shall | diff - tests/fixtures/on-miss/expected.txt
```

**`scripts/smoke.sh` runs this as its step 6**, which is where it is wired (`#279`): a fixture no
script ran is a directory claiming coverage, and `cargo test` cannot drive it — `apply` refuses to
act without a terminal, and `python3` is what holds one open.

It takes about two minutes: each terminal case waits for the screen to go quiet before it types.

**Two expected files, because the host's bash answers differently.** `expected-bash3.txt` is
`expected.txt` with the one `skip` line a bash older than 4 must print; `scripts/smoke.sh` picks
the file from the sentence the run itself printed. Normalising the line into one spelling would
have made the check assert neither answer.

**The script is bash, and it keeps the caller's `PATH`.** Its shebang is `#!/usr/bin/env bash`
because `eval`ing `grep -q '…() {'` is a syntax error under `sh` in POSIX mode as bash 5.3
implements it, and it appends `$PATH` instead of spelling `/usr/bin:/bin` because on a
NixOS/Guix host those directories hold nothing: `grep`, `mv` and `rm` went missing and every
check reported `FAIL` for the fixture's own reasons.

**What a `skip` line means.** `expected.txt` has one: this machine's only bash is 3.2, which never
calls `command_not_found_handle`, so the bash handler was printed and not run. On a machine with
bash 4 or newer that line reads `ok` and the diff shows it.

**What the three that cannot be installed show.** `broken`: the run fails with the manager's own
error and there is no line, no registry row and no receipt. `ghost` and `mute`: Shall's engine
records an install on the exit code, so `on-miss` asks the manager and looks on PATH, and when
both come back empty it takes the registry row and the line back and fails the run. The receipt
(`data/receipts.jsonl`) and the journal's `Completed` line for `ghost` stay, because nothing can
take a line out of either; no check looks at them.

**What it does not reach.** A manager that cannot be asked at all (the *unconfirmed* branch): a
listing that fails here comes back as an empty one. `luarocks` here is a shell script, so no real manager's search or
install answered a miss, and how long one takes behind a shell prompt was not measured. The zsh
cases run `zsh -fc`, not an interactive session with a user's own rc file. fish has no handler.

**What a withdrawn miss leaves, and no check looks at.** The `hello` line is taken back; the
manager remembered for it in `locks/bare.pine.toml` is not, and on a config that had never used
`apply` the empty `modules/imperative.txt` and its `use imperative` line in the profile stay too.
