# verify1 — skeptic verification of hostile.md and backends.md

All repros rebuilt from scratch in `run/verify1` (own stubs in `run/verify1/home/stubs`,
made from `shtar/test/stub.sh` plus apt/sudo wrappers of my own). Nothing reused from the
original reporters' machines.

Environment: `./box verify1 sh -c '…'`, `S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl`.

---

### OVERSTATED — `link:` with `@target=~` empties the home directory, then fails with a bare EBUSY

- Repro:
  ```
  cd /home/shaul/shall-hunt
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "x\n" > ~/.config/shall/dotfiles/f.txt
    printf "important\n" > ~/my-document.txt
    echo "link:./dotfiles/f.txt @target=~" > ~/.config/shall/modules/starter.txt
    timeout 30 $S sync --yes; echo rc=$?
    ls -a ~
    ls -la /home
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: /home/u: Resource busy (os error 16)
  rc=1
  .  ..  .local
  drwx------ 4 shaul users 80 ... .
  drwxr-xr-x 3 shaul users 4096 ... u
  drwxr-xr-x 5 shaul users 120 ... u.shall-backup
  ```
- Why the data loss is a sandbox artifact: before removing `~` the code backs it up to
  `backup_path(~)` = `/home/u.shall-backup` (`src/backends/link.rs:154-156`, `:908`, `:943-948`).
  That write only succeeds because this sandbox's `/home` is owned by `shaul` and writable
  (on the host `/home` is `nobody:nogroup 755`, and inside the box `/home` is a private
  writable dir). Reproduced the real-world shape by putting the target under a read-only
  parent instead (`/tmp/ro` chmod 555):
  ```
  link:./dotfiles/f.txt @target=/tmp/ro/sub
  ```
  ```
  shall-failure-class: unknown
  Error: I/O error: Permission denied (os error 13)
  rc=1
  total 4
  drwxr-xr-x 2 shaul users  60 ... .
  dr-xr-xr-x 3 shaul users  60 ... ..
  -rw-r--r-- 1 shaul users   5 ... keep.txt
  ```
  On a real (non-root) machine the backup to `/home/u.shall-backup` fails `EACCES` *before*
  `remove_deployed_path`, the home is untouched, and the user gets a bare error instead.
- Corrected severity: misleading (the destructive path needs a writable `/home`, which a
  normal user does not have; what a user really meets is an unexplained Permission denied).
  The missing guard against `@target=` an ancestor of the config repo is still real, and as
  root the same declaration would destroy `/root` content — but that is not the claim made.
- Why: the report's "data-loss" outcome is produced by criterion (a), a sandbox-writable `/home`.

---

### CONFIRMED — `rollback --dry-run` either refuses (telling you to pass `--dry-run`) or mutates the manifests

- Repro (real git in the box; apt added to priority + stub apt from run/verify1/home/stubs):
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    git config --global user.email u@example.com; git config --global user.name U
    $S init >/dev/null 2>&1
    printf "apt\n" > ~/.config/shall/priority
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S git init >/dev/null
    $S sync --yes >/dev/null 2>&1
    printf "apt:alpha\napt:beta\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "apt:gamma\n" >> ~/.config/shall/modules/starter.txt
    cat ~/.config/shall/modules/starter.txt
    $S --dry-run rollback HEAD~1; echo rc=$?
    $S --dry-run --yes rollback HEAD~1 >/dev/null 2>&1; echo rc=$?
    cat ~/.config/shall/modules/starter.txt
    git -C ~/.config/shall status --short
  '
  ```
- Observed:
  ```
  apt:alpha
  apt:beta
  apt:gamma
  Refusing to roll back without confirmation in a non-interactive shell. Re-run with --yes to proceed, or --dry-run to preview.
  rc=3
  rc=0
  apt:alpha
  M  modules/starter.txt
  ```
  The uncommitted `apt:gamma` is discarded by a dry run with `--yes`, and the refusal message
  tells the user to pass the flag they are already passing.
- Expected: `docs/start-here.md:10` promises every `--dry-run` is read-only; the command's own
  help lists `-n, --dry-run`. `src/verbs/history.rs:79-90` never checks `dry_run` and
  `:93` runs `checkout_files` whenever `--yes` is given.
- Corrected severity: data-loss (uncommitted manifest edits silently lost during a preview);
  also misleading (the refusal).
- Why: reproduced verbatim; no doc or test says rollback's dry-run is a lie.

---

### CONFIRMED — resources placed before a mid-resource failure are never recorded, so removing them later leaves them behind

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles; printf hi > ~/.config/shall/dotfiles/f.txt
    printf x > ~/afile
    M=~/.config/shall/modules/starter.txt
    printf "link:./dotfiles/f.txt @target=~/linka\nlink:./dotfiles/f.txt @target=~/linkb\nlink:./dotfiles/f.txt @target=~/afile/child\n" > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
    ls ~/.config/shall/locks/
    : > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: Not a directory (os error 20)
  rc=1
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linka -> /home/u/.config/shall/./dotfiles/f.txt
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linkb -> /home/u/.config/shall/./dotfiles/f.txt
  (locks/ is empty)
  already up to date
  rc=0
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linka -> ...
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linkb -> ...
  ```
- Expected, and why: the applied-extras ledger exists so "removing a line removes the thing"
  (`src/app/apply/extras.rs:250-256`). The only `ledger.save` is at `:402`, after the
  place/dependents phase, so an abort at the failing third `link:` loses the two that were
  created; `check unmanaged` still reports them as managed.
- Corrected severity: wrong-result (orphaned links that no later sync or check sees).
- Why: reproduced; `docs/spec/bugs.md` S20/S28 make the ledger the record of what was applied,
  with no exception for a partial run.

---

### CONFIRMED — a non-UTF-8 or unreadable manifest is reported as `no module named …`, with "did you mean the module …?"

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "\377\376\0bad\n" > ~/.config/shall/modules/starter.txt
    $S check config 2>&1; echo rc=$?
    chmod 000 ~/.config/shall/modules/starter.txt; $S check config 2>&1 | head -3
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  rc=1
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  ```
- Expected: the file exists; the failure is a read error (invalid UTF-8 / permission denied)
  and should say so. `src/model/modules.rs:55-60` maps every `read_to_string` error to
  `no module named` and hints the module it just failed to read.
- Corrected severity: misleading (kept from the report).
- Why: reproduced; the error text names neither the read failure nor the real cause.

---

### CONFIRMED — a torn (non-UTF-8) WAL line bricks every command, including `heal`, and cannot be recovered

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "\377\376\n" >> ~/.local/share/shall/journal.jsonl
    for c in "heal" "list" "check config" "--dry-run sync" "path"; do $S $c 2>&1 | head -1; done
  '
  ```
- Observed (all five):
  ```
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  ```
- Expected: `src/core/journal.rs:284-300` (S10) says a corrupt WAL must not brick every
  command — it should be moved aside with a warning so commands run again. The whole-file
  `read_to_string` at `:252-257` fails on invalid UTF-8 before the per-line recovery block is
  ever reached, so the recovery the comment promises does not run for this input.
- Corrected severity: crash (every verb, including the recovery verb, is unusable until the
  user deletes a file they are not told to delete). Kept.
- Why: reproduced. A kill -9 mid-append can leave a partial multibyte sequence, so the input
  is realistic.

---

### CONFIRMED — a `dir:` through a symlink loop fails with a bare `I/O error: File exists`, naming neither path nor declaration

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub ~/loop
    $S init >/dev/null 2>&1
    ln -s ~/loop ~/loop
    echo "dir:~/loop/sub" > ~/.config/shall/modules/starter.txt
    timeout 20 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: unknown
  Error: I/O error: File exists (os error 17)
  rc=1
  ```
- Expected: a validation error naming the declaration and path (`dir:~/loop/sub`), as
  `dir:` does elsewhere (`src/backends/dir.rs:99-103`).
- Corrected severity: misleading (low).
- Why: reproduced; `ensure_parent_dir_for_user` (`src/backends/link.rs:120-148`) sees the loop
  as missing, calls `create_dir` and propagates raw `EEXIST`.

---

### CONFIRMED — a dotfiles tree containing a non-UTF-8 filename fails as "names a file that is not there"

- Repro:
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "hi\n" > "$(printf "/home/u/.config/shall/dotfiles/bad\377.txt")"
    printf "dotfiles:./dotfiles @target=~/dot\n" > ~/.config/shall/modules/starter.txt
    timeout 30 $S sync --yes; echo rc=$?
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Validation error: `link:/home/u/.config/shall/./dotfiles/bad?.txt` names a file that is not there (/home/u/.config/shall/./dotfiles/bad?.txt). A relative source is read from your config repo at /home/u/.config/shall — check the path, or make it absolute. Shall will not place a link to nothing: it would exist, and nothing could open it.
  rc=1
  ```
  (`?` is the U+FFFD replacement character; `bad\377.txt` does exist — `ls -b` shows it.)
- Expected: either place it or say the name is not valid UTF-8; claiming the file is not there
  while printing a path with a replacement character sends the reader to the wrong file.
- Corrected severity: misleading (low).
- Why: reproduced; the name goes through lossy conversion during dotfiles expansion before
  the source validator sees it.

---

### CONFIRMED — `apt` and `dnf` `list --outdated` run the listing binary, not the manager, so updates are never reported

- Repro (apt):
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "apt\n" > ~/.config/shall/priority
    printf "apt:jq\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    cat > ~/stubs/dpkg-query <<EOF
  #!/bin/sh
  echo "dpkg-query \$*" >> ~/.stub/log
  case "\$*" in *list*) echo "dpkg-query: error: unknown option list" >&2; exit 2;; esac
  case "\$*" in *Essential*) echo "no optional jq";; *) echo "installed jq 1.6";; esac
  EOF
    chmod +x ~/stubs/dpkg-query
    : > ~/.stub/log
    $S list --outdated; echo rc=$?
    cat ~/.stub/log
  '
  ```
  Observed:
  ```
  Everything is up to date (for backends that report a latest version).
  rc=0
  dpkg-query -W -f=${db:Status-Status} ${Package} ${Version}\n
  dpkg-query list --upgradable
  ```
  Repro (dnf, stubs rpm/dnf written for this run):
  ```
  rpm -qa --queryformat %{NAME}|%{VERSION}

  rpm check-update -q
  ```
  Output: `Everything is up to date …`, rc=0.
- Expected: `apt list --upgradable` and `dnf check-update -q` — the commands documented in
  `src/backends/registry/system.rs:139` and `:383` and parsed by `src/parsers/apt.rs:146` /
  `src/parsers/dnf.rs:133`. Cause as reported: the probe's `binary: None` falls back to the
  `list_binary` (`src/backends/generic/search.rs:56-59`), so both rows invoke their listing
  program (`dpkg-query`, `rpm`) instead of the manager.
- Corrected severity: wrong-result (updates are never reported on apt or dnf).
- Why: reproduced with a dpkg-query stub that behaves like the real one on the invalid
  option; the command logged is wrong before any parsing happens.

---

### CONFIRMED (traced, not driven in this sandbox) — `firewalld` default-policy command passes `allow`/`deny` to `--set-target`, which accepts only `ACCEPT`/`DROP`/`REJECT`/`default`

- Repro: could not be driven here because the sandbox inherits `/etc/NIXOS` from the host, so
  the NixOS backend claims every `firewall:` line before the firewall adapter runs (verified:
  `owns_extras` asks `registry.get("nixos").is_available()`, `src/backends/nixos.rs:1015-1017`
  = `Path::new("/etc/NIXOS").exists()`). The sandbox binds `/etc` read-only, so the marker
  cannot be removed to reach `Firewall::apply`.
- Traced, from source:
  - `firewall:default/incoming @value=deny` is legal: `docs/spec/target-state.md:354` says
    `value` on `firewall:default/…` is `allow` or `deny`.
  - `src/app/apply/firewall.rs:223` takes `opts.one("value").unwrap_or("deny")` unchanged and
    `:226` calls `adapter.default_command(Direction::Incoming, policy)`.
  - `src/backends/firewall.rs:79-88` fills `default_in` with `{policy}`: the shipped row
    `src/backends/firewall_adapters.toml:41` is
    `["firewall-cmd", "--permanent", "--set-target={policy}"]`, so the argv is
    `firewall-cmd --permanent --set-target=deny`.
  - firewalld's `--set-target` takes a zone target (`default`, `ACCEPT`, `DROP`, `REJECT`),
    not `deny`/`allow`, so the command fails on a Fedora machine.
- No test covers the default-policy command for firewalld
  (`tests/backends/firewall/one_declaration_becomes_each_firewalls_own_command.rs` only checks
  the allow command).
- Corrected severity: wrong-result (kept). Note the report labelled it UNREPRODUCED; this
  verification confirms the trace and that nothing in the code translates the words.
- Why: the trace holds line by line; the only reason it cannot be executed here is the
  host's `/etc/NIXOS`, not a stub or an unrealistic argument.

---

## Checked and fine (verification notes)

- Every repro above used my own `run/verify1` box and my own stubs; no original run dirs were
  reused.
- hostile finding 1 is the only one whose claimed impact depends on the sandbox: writable
  `/home`. Its non-destructive real-world analogue (read-only parent) was run and shown above.
- Finding 3's ledger gap was re-run with the failing declaration both left and removed; the
  links placed before the failure remain unrecorded in `locks/`.
- The two `backends.md` findings were each re-run against stubs written for this verification;
  the apt and dnf commands logged were wrong regardless of stub behavior.
