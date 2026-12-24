# hostile — Shall 0.10.0-rc1

Area: kill -9 / SIGINT mid-sync, two syncs at once, idempotence, broken/empty/non-UTF8
manifests, paths with spaces/quotes/newlines/symlink loops, unwritable or missing directories,
a failing manager halfway, heal/rollback — verifying the disk after each.

Environment note for repro: every command runs through `/home/shaul/shall-hunt/box NAME sh -c '…'`
with `S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl`. The standard stub was extended in
`run/NAME/home/stubs/` to make the `apt` backend drivable at all, and to drive slow/failing
installs:

- `sudo`: answers `-n -v` with 0 and execs the command (NOPASSWD).
- `apt` (new wrapper): `exec /home/u/stubs/apt-get "$@"`.
- `apt-mark`: `showmanual` lists `$HOME/.stub/apt`.
- `apt-cache`: exits 1.
- `dpkg-query`: for a format containing `Status-Status` prints `installed NAME VERSION`; for
  `Essential` prints `no optional NAME`.
- `apt-get`: honors `STUB_SLOW=N` (touch `$HOME/.stub/started.NAME`, sleep N before the put/drop)
  and `STUB_FAIL_PKG=NAME` (prints `E: Unable to locate package NAME` and exits 100 before the
  put/drop).

Seed for a fresh machine: copy that stub set into `run/NAME/home/stubs/`, then
`$S init`.

---

### data-loss — `link:` with `@target=~` empties the home directory, then fails with a bare EBUSY

- Repro:
  ```
  mkdir -p run/hostile-home2/home/stubs && cp run/hostile/home/stubs/* run/hostile-home2/home/stubs/ && chmod +x run/hostile-home2/home/stubs/*
  box hostile-home2 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles
    printf "x\n" > ~/.config/shall/dotfiles/f.txt
    printf "important\n" > ~/my-document.txt
    echo "link:./dotfiles/f.txt @target=~" > ~/.config/shall/modules/starter.txt
    ls -a ~
    timeout 30 $S sync --yes; echo rc=$?
    ls -a ~
    ls -la /home
  '
  ```
- Observed:
  ```
  . .. .config .local my-document.txt stubs
  shall-failure-class: unknown
  Error: I/O error: /home/u: Resource busy (os error 16)
  rc=1
  . .. .local
  drwx------  4 shaul users   80 ... u
  drwxr-xr-x  5 shaul users  120 ... u.shall-backup
  ```
  `~/my-document.txt`, `~/.config/shall` and everything else are gone from `~`; the copies are at
  `/home/u.shall-backup` (outside the home, and in this sandbox outside the persisted
  `run/hostile-home2/home`). The config repo itself is now only inside the backup, so the
  declaration cannot be edited to remove itself.
- Expected, and why: a `link:` is "a managed file" (`docs/spec/target-state.md:163`,
  `docs/spec/target-state.md:462` T6 — a file, or a directory at the target, is backed up *before*
  the link replaces it). Replacing the user's home itself is not a file link, and the failure
  should name the offending declaration and path. At minimum the target should be refused when it
  is the home directory (or an ancestor of the config repo), not have its contents removed with
  `remove_dir_all`.
- Cause: `src/backends/link.rs:1132-1186` — plain-link mode backs up the target and then calls
  `remove_deployed_path(&target_path)`; for a directory that reaches
  `src/utils/file.rs:409-411` `fs::remove_dir_all(path)`. `backup_path()` is `<target>.shall-backup`
  (`src/backends/link.rs:154-156`), i.e. `/home/u.shall-backup` when the target is `~`.
  There is no target-is-home guard. A directory at the target is intentionally supported
  (`tests/backends/link/a_directory_at_the_target_is_backed_up_before_the_link_replaces_it.rs`),
  which is why this needs an explicit refusal for the home/repo root.

### data-loss — `rollback --dry-run` either refuses (telling you to pass `--dry-run`) or mutates the manifests

- Repro (fresh box with real git in the box's `PATH`; the `git` stub was removed so the real
  `/run/current-system/sw/bin/git` is used):
  ```
  box hostile-rb2 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    git config --global user.email u@example.com; git config --global user.name U
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S git init
    $S sync --yes
    printf "apt:alpha\napt:beta\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes
    printf "apt:gamma\n" >> ~/.config/shall/modules/starter.txt   # uncommitted edit
    echo "--- preview without --yes:"
    $S --dry-run rollback HEAD~1; echo rc=$?
    echo "--- preview with --yes:"
    $S --dry-run --yes rollback HEAD~1 >/dev/null 2>&1; echo rc=$?
    echo "manifest now:"; cat ~/.config/shall/modules/starter.txt
  '
  ```
- Observed:
  ```
  --- preview without --yes:
  Refusing to roll back without confirmation in a non-interactive shell. Re-run with --yes to
  proceed, or --dry-run to preview.
  rc=3
  --- preview with --yes:
  rc=0
  manifest now:
  apt:alpha
  ```
  The uncommitted `apt:gamma` was silently discarded by a *dry run*; the working tree was left
  modified (`shall git status` shows `M  modules/starter.txt`).
- Expected, and why: `docs/start-here.md` says "`shall check`, `shall plan`, `shall eval` and every
  `--dry-run` are read-only. `--dry-run` is not a flag some commands remember to honour — it is
  enforced by the single function every file Shall owns is written through, so a preview cannot
  quietly record state, write a snapshot or touch a package." The rollback help text itself lists
  `-n, --dry-run` as an option. A preview must not run `git checkout` on the user's manifests, and
  the non-interactive refusal should not tell the user to pass the flag they just passed.
- Cause: `src/verbs/history.rs:76-90` — `handle_rollback` checks only `if !app.config.yes`
  (and `stdin.is_terminal()`), never `app.config.dry_run`; `git.checkout_files(reference)` at
  `src/verbs/history.rs:93` then mutates the repo unconditionally whenever `--yes` is present.

### wrong-result — resources placed before a mid-resource failure are never recorded, so removing them later leaves them behind

- Repro:
  ```
  box hostile-leak sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    mkdir -p ~/.config/shall/dotfiles; printf hi > ~/.config/shall/dotfiles/f.txt
    printf x > ~/afile
    M=~/.config/shall/modules/starter.txt
    printf "link:./dotfiles/f.txt @target=~/linka\nlink:./dotfiles/f.txt @target=~/linkb\nlink:./dotfiles/f.txt @target=~/afile/child\n" > $M
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb
    ls ~/.config/shall/locks/          # extras.*.toml is absent
    : > $M                            # remove every declaration
    timeout 30 $S sync --yes; echo rc=$?
    ls -la ~/linka ~/linkb             # both still there
    $S check unmanaged 2>&1 | tail -2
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
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linka …
  lrwxrwxrwx 1 shaul users 38 ... /home/u/linkb …
  ok  unmanaged   everything you chose is managed
  ```
  (The same happens whether the failing declaration is fixed or removed next: because the first
  sync aborted, neither `linka` nor `linkb` is in `locks/extras.desktop.toml`; the second sync
  has nothing to diff against and reports `already up to date`.)
- Expected, and why: the extras ledger exists so "removing a line removes the thing"
  (`src/app/apply/extras.rs:250-275`): "the applied-extras ledger (`locks/extras.HOST.toml`)
  closes that: this diffs the currently-declared extras against what the last sync recorded,
  undoes the difference, and records the new set." Resources that were actually placed must be
  recorded even when a later declaration in the same pass fails; otherwise they are orphaned
  forever and `check unmanaged` does not see them.
- Cause: `src/app/apply/extras.rs:264-403` — `reconcile` is the only place that saves the ledger
  (`ledger.save(&path)?` at `:402`), and it only runs after the placement/dependents phase
  succeeds. A failing placement (here `link:` target's parent is a file,
  `src/backends/link.rs:1132-1186`) aborts the run before `reconcile`, so nothing is recorded.

### misleading — a non-UTF-8 or unreadable manifest is reported as `no module named …`, with "did you mean the module …?"

- Repro:
  ```
  box hostile-utf8 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    printf "\377\376\0bad\n" > ~/.config/shall/modules/starter.txt
    $S check config 2>&1; echo rc=$?
    chmod 000 ~/.config/shall/modules/starter.txt; $S check config 2>&1 | head -2
  '
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: /home/u/.config/shall/active: no module named `starter`
    did you mean the module `starter`? Profiles are Capitalized, modules are lowercase.
  rc=1
  ```
  (and the same for a `chmod 000` module; a non-UTF-8 `profiles/Main` likewise reports
  `no profile named \`Main\`` with hint `Profiles on this machine: Main.`)
- Expected, and why: the file exists; the failure is reading it (invalid UTF-8 / permission
  denied). The error must name the read failure and the file, not tell the user the module does
  not exist — and certainly not suggest the module it just failed to load. `docs/start-here.md`
  and the grammar rule promise errors that name the file and what was wrong.
- Cause: `src/model/modules.rs:55-60` — `std::fs::read_to_string(&path).map_err(|_| …)` discards
  every read error and fabricates `no module named`; `src/model/profiles.rs:135` does the same
  for profiles.

### crash — a torn (non-UTF-8) WAL line bricks every command, including `heal`, and cannot be recovered

- Repro (the state is exactly what a `kill -9` during an append leaves when the cut lands inside a
  multi-byte character, or simply a damaged file):
  ```
  box hostile-state sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    $S init >/dev/null 2>&1
    printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    printf "\377\376\n" >> ~/.local/share/shall/journal.jsonl
    for c in "heal" "list" "check config" "--dry-run sync" "path"; do $S $c 2>&1 | head -1; done
  '
  ```
- Observed:
  ```
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  Error: I/O error: Failed to read WAL Journal at "/home/u/.local/share/shall/journal.jsonl": stream did not contain valid UTF-8
  ```
  Even `shall path` and `shall heal` fail; there is no message naming the file to delete, and the
  recovery path (`heal`) cannot run.
- Expected, and why: `src/core/journal.rs:20-30` and `:213-224` document the torn-tail rule and
  S10: "A crash partway through an append leaves one truncated line, and every complete line
  before it is still a true record. ... a corrupt WAL must NOT brick every command." A torn line
  is expected and handled when the file decodes as UTF-8; invalid UTF-8 must take the same
  corrupt-file route (move aside, warn, start fresh), not fail every command.
- Cause: `src/core/journal.rs:252-256` — `std::fs::read_to_string(&self.path)` is called before
  the line-by-line `unreadable` accounting; its `Err` (invalid UTF-8) is returned directly, so
  the S10 recovery block at `:272-310` is never reached.

### misleading — a `dir:` through a symlink loop fails with a bare `I/O error: File exists`, naming neither path nor declaration

- Repro:
  ```
  box hostile-loop sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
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
- Expected, and why: an unrecognised or impossible declaration should be an error naming the
  declaration, the path and what was expected (the grammar error style; e.g.
  `src/backends/dir.rs:99-103` gives `dir:… names … which is not a directory`). Here the failure
  does not say which line or which path, and the errno (EEXIST) is not the loop error a reader
  would expect.
- Cause: `src/backends/dir.rs:150-153` calls `ensure_parent_dir_for_user` (`src/backends/link.rs:120-148`);
  its `current.exists()` is false for the loop and it then runs `create_dir` on `/home/u/loop`
  (`src/backends/link.rs:143`), which returns EEXIST; `map_err(Error::from)` propagates the raw
  `std::io::Error` as `Error::Io` with no declaration/path context.

### misleading — a dotfiles tree containing a non-UTF-8 filename fails as "names a file that is not there"

- Repro:
  ```
  box hostile-nonutf8path sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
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
  Error: Validation error: `link:/home/u/.config/shall/./dotfiles/bad?.txt` names a file that is not there
  (/home/u/.config/shall/./dotfiles/bad?.txt). A relative source is read from your config repo
  at /home/u/.config/shall — check the path, or make it absolute. …
  rc=1
  ```
  (`?` is the UTF-8 replacement character.) The file does exist; the whole `dotfiles:` tree fails,
  nothing is placed, and the path shown is not the real filename.
- Expected, and why: either handle the raw name or report that the path is not valid UTF-8; a
  false "not there" and a replacement-character path sends the reader looking for the wrong file.
- Cause: dotfiles expansion converts names through a lossy string before validating the source
  (`src/model/dotfiles.rs`), so the non-UTF-8 name no longer names the existing file; the
  validator then reports "not there".

---

## Checked and fine

- **kill -9 mid-install (apt).** WAL rows left `InProgress`; with a slow stub the child finished
  and the next `shall heal` replayed it, recording `Recovered` plus a fresh `Completed`; `apt`
  state matched the manifest. Repeating after SIGINT (exit 130, children stopped) recovered the
  same way.
- **kill -9 mid-removal.** Interrupted `Remove` rows were replayed by `heal`, the remaining
  packages were removed, and a following `sync` reported `already up to date`.
- **SIGINT.** `shall: interrupted — stopping what it started before exiting`, rc=130; the WAL
  stayed recoverable and `heal` restored the disk.
- **Two syncs at once.** 2 and 5 simultaneous syncs with a slow stub: one ran, the rest printed
  `shall: waiting for the data directory — held by shall sync (pid N)` and then
  `already up to date`; packages installed once, journal consistent. Killing the holder made the
  waiter heal the interrupted run and converge.
- **Idempotence.** Second sync reported `already up to date` for apt packages, `dir:`, plain
  `link:`, `dotfiles:` (including names with spaces, double quotes, apostrophes, tabs, newlines
  and non-ASCII), and `exec:` (the script ran once; the next sync said `already run 1 time(s),
  ceiling 1; will not run`). Removing declarations undid the links/dirs and restored
  `.shall-backup` originals.
- **Malformed manifests.** Empty file, comments/whitespace only, CRLF, UTF-8 BOM, NUL byte,
  unclosed `when` block, missing `use` module, path-like `use`, empty package name
  (`apt:`), unknown backend, duplicate declaration, present+`absent:` conflict, lowercase
  profile/active, self- and mutual module cycles: each was refused with a clear file:line
  message (the UTF-8-decode/unreadable cases are the two exceptions reported above).
- **`active` parsing.** BOM, CRLF, surrounding spaces, blank/comment lines and duplicate profile
  names were all accepted; a lowercase profile name was rejected clearly.
- **`--dry-run` generally.** Preview of sync, heal and resource placement made no machine changes;
  the only thing a preview created in a fresh home was an empty `~/.local/share/shall` and
  `shall.lock` (noted, not counted as a state change).
- **Read-only / missing directories.** Read-only data dir produced a clean
  `Journal/WAL failure … Permission denied` before any package change; read-only config repo
  still synced; an unwritable home during teardown warned, kept the ledger row, and the next sync
  retried and succeeded; `data dir is a file`, `config dir is a file`, missing `priority`,
  missing `profiles/`, missing `active` all gave clear errors (or, for missing `active`, treated
  the machine as having no profiles).
- **Failing manager halfway.** A failing apt command aborted before the resource phase, wrote
  `Failed` journal rows and no registry; `--keep-going` produced a DEGRADED summary naming the
  failed operation; a later successful sync converged and took ownership of what was installed.
  (Stubs that did not implement a manager's query format produced "could not be asked" warnings —
  attributed to the stub, not reported as bugs.)
- **Heal and rollback happy paths.** `heal --dry-run` previewed without replaying; real `heal`
  recovered interrupted installs/removals; `rollback <ref> --yes` restored manifests and converged
  packages, was idempotent on a repeat, and a bad ref left the manifests untouched.
- **Non-UTF-8 registry.** A corrupt `registry.json` was reported with a clear message telling the
  user to move it aside and run `shall adopt`; it did not crash.
