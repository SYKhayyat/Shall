# On-miss fixture (C45, `#124`)

A command the shell could not find, declared and installed — driven through the built binary
against a package manager that has four packages in it, three of which cannot be installed.

| File | What it is |
|---|---|
| `bin/luarocks` | stands in for `luarocks`, a built-in manager row, and logs every call to `$ON_MISS_ROOT/argv`. `hello` installs a program of that name into `$ON_MISS_ROOT/bin`. `broken` is found and its install exits 1. `ghost` is found, its install exits 0, and nothing is installed or listed. `mute` is `ghost`, after which `list` fails |
| `on-pty.py` | runs a command on a terminal and types at it — `apply` refuses to act without one, so the path a shell handler takes can only be driven from one |
| `run.sh` | sets up a throwaway config whose `priority` is `luarocks`, runs every case, prints one `ok` / `FAIL` / `skip` line per check |
| `expected.txt` | what `run.sh` printed on this host (Linux, python3, zsh 5.9, bash 5.3, no fish) — its first line is the host it was recorded on |

```bash
cargo build
tests/fixtures/on-miss/run.sh target/debug/shall | diff - tests/fixtures/on-miss/expected.txt
```

It takes about two minutes: each terminal case waits for the screen to go quiet before it types.
That is why it is `scripts/smoke.sh`'s step 5 and not a `cargo test` — the suite is the place for
checks that cost milliseconds.

**The first line is the host, and that is what makes one golden honest.** `env   python3=yes
zsh=yes bash4=yes fish=no` — the tools this fixture cannot assume, and the reason an earlier golden
recorded on a Mac failed on correct output: bash 3.2 never calls `command_not_found_handle`, so
that check is a `skip` there and an `ok` here. Rather than keep one file per bash version,
`scripts/smoke.sh` compares the first line first and **skips, by name, on a host that is not the
one the golden was recorded on** — a skip that says which tool differs, instead of sixteen
failures that are the diff's opinion about a different machine.

The PATH this fixture sets is the stub's directory followed by the host's own, not
`/usr/bin:/bin`: those two literals do not exist on NixOS, and every check failed there with
`grep: command not found` — a missing basic tool reported as sixteen product defects.

**What the three that cannot be installed show.** `broken`: the run fails with the manager's own
error and there is no line, no registry row and no receipt. `ghost` and `mute`: Shall's engine
records an install on the exit code, so `on-miss` asks the manager and looks on PATH, and when
both come back empty it takes the registry row and the line back and fails the run. The receipt
(`data/receipts.jsonl`) and the journal's `Completed` line for `ghost` stay, because nothing can
take a line out of either; no check looks at them.

**What it does not reach.** A manager that cannot be asked at all (the *unconfirmed* branch): a
listing that fails here comes back as an empty one. `luarocks` here is a shell script, so no real manager's search or
install answered a miss, and how long one takes behind a shell prompt was not measured. The zsh
cases run `zsh -fc`, not an interactive session with a user's own rc file. `hooks shell-init
fish` is checked as text, and the `fish` cases run only on a host that has fish.

**What a withdrawn miss takes back.** The `hello` line, the module wiring (`modules/imperative.txt`
and its `use imperative` line when the write created them) and the bare-name lock entry are all
taken back (`#287`); the fixture asserts each one.
