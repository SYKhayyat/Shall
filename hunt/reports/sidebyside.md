# sidebyside — differential test: Shall 0.10.0-rc1 vs shtar 0.3.0

Both tools were run only through `/home/shaul/shall-hunt/box`, on fresh machines
(`run/sbsN{s,t}`), with identical stub state under `$HOME/.stub`.

**Stub extension used.** The shipped `shtar/test/stub.sh` does not provide the programs Shall's
apt backend actually calls (`apt`, `apt-mark`, `apt-cache`), does not accept `dpkg-query -f=...`
(the joined form Shall uses), and its `sudo` cannot answer `sudo -n -v`. A copy with those added
is at `run/sidebyside-stubplus.sh`; it is the shipped stub plus:

- `family=apt` for `apt`, `apt-mark`, `apt-cache` too;
- `dpkg-query -f=...` accepted, and `Status-Status` format answered `installed NAME VERSION`
  (real dpkg-query spelling), `Essential` format answered `no optional NAME`;
- `sudo` drops `-n`/`-v`/`-E`/`--` and exits 0 when nothing is left (so `sudo -n -v` succeeds);
- new cases: `apt` (install/remove/purge), `apt-mark` (`showmanual`), `apt-cache`
  (`search`/`pkgnames`).

This only makes the fake machine look like a machine with apt; nothing here is a bug claim about
the stub.

## 1. What both tools can declare

| thing | Shall | shtar |
|---|---|---|
| package from a manager | `apt:ripgrep`, `npm:typescript`, … | `(apt "ripgrep")`, `(npm "typescript")`, … |
| package that must NOT be installed | `absent:apt:ripgrep` | `(absent (apt "ripgrep"))` |
| directory | `dir:~/scratch` | `(dir "~/scratch")` |
| symlink (file placed in the home) | `link:SRC@target=DEST` | `(symlink SRC DEST)` |
| file copied by content | `link:SRC@target=DEST,@content=…`/`@template=true` | `(file SRC DEST)` |
| service | `service:nginx` | `(service "nginx")` |
| desktop setting | `setting:schema/key@value=…` | `(gsettings …)` |
| git checkout | `clone:` / `github:` package | `(github URL DEST)` |
| adopt what is already installed | `shall adopt` (writes a module) | `shtar adopt BACKEND` (prints statements) |
| remove what is no longer declared | `shall sync` (for what it recorded) / `shall purge-undeclared` | `shtar sync` (record) / `shtar sync --prune` |
| dry run | `shall --dry-run sync`, `shall check` | `shtar check`, `shtar emit sh` |

Managers both ship: apt, apk, brew, cargo, dnf, flatpak, npm, pacman, pipx, zypper. Shall
additionally has many more; shtar has exactly these plus dir, file, symlink, github, service,
pipe, gsettings.

## 2. Shared scenarios — what happened side by side

| scenario | Shall | shtar | verdict |
|---|---|---|---|
| install `apt:ripgrep` | `apt install -y -- ripgrep` (through `sudo -n`), exit 0, `.stub/apt/ripgrep` present | `sudo apt-get install -y ripgrep`, exit 0, `.stub/apt/ripgrep` present | agree |
| already installed | `already up to date`, exit 0, no apply call | `[ ok ]`, exit 0, no apply call, record gains a non-owned entry with `:lock` | agree |
| remove line, package the tool installed | `apt remove -y -- ripgrep`, exit 0, gone | `sudo apt-get remove -y ripgrep`, exit 0, gone | agree |
| remove line, package existed BEFORE declaring it | `sync` claimed it; deleting the line **removes** it | `sync` never claimed it; deleting the line **leaves** it | intended in both (Shall: the file is truth; shtar: "only what shtar installed is ever taken out") |
| prune/purge with an undeclared installed package | `purge-undeclared`: removed the undeclared one **and a declared-but-not-yet-synced one** (finding 2) | `sync --prune`: removed only the undeclared one | DISAGREEMENT — Shall wrong |
| failing install (manager exits 1) | exit 1, nothing installed; tried the apply 4 times then reported `apt: no` | exit 1, nothing installed; one attempt, `[FAIL] … (exit 1) -- apt-get: no` | agree on outcome; retry count is each tool's own setting |
| manager missing (apt programs removed) | skip with WARN, exit 0 | `[skip]`, exit 0 | agree |
| adopt | `shall adopt` writes `modules/adopted.txt` with `apt:jq`, `apt:ripgrep` and marks them managed | `shtar adopt apt` prints `(apt "jq")`, `(apt "ripgrep")` and claims nothing | intended difference (writes a manifest vs prints statements) |
| dry run / probe | `--dry-run sync` previews, changes nothing, exit 0 | `check` probes (exit 1 if unsatisfied, nothing changed); `emit sh` prints guarded script | intended (shtar has no dry-run flag: "no dry-run flag (that is emit)") |
| pre-existing dotfile replaced by a symlink/`link:` | destination backed up to `~/.vimrc.shall-backup`, then linked; removing the line restores the original bytes | destination silently overwritten by `ln -sfn`; removing the line `rm -f` deletes it (finding 1) | DISAGREEMENT — shtar wrong |
| `dir:` create, idempotent, then undeclare while non-empty | second sync `already up to date`; undeclaring leaves it and warns, exit 0 | second sync `[ ok ]`; undeclaring leaves it and reports `[FAIL]`, exit 1 | agree on disk state (both keep it); exit code differs |

## 3. Findings

### data-loss — shtar overwrites a pre-existing dotfile with no backup, and removing the line deletes it

- Repro:
  ```sh
  cd /home/shaul/shall-hunt
  rm -rf run/sbs-f1; mkdir -p run/sbs-f1/home/.config/shtar run/sbs-f1/home/src
  printf 'from repo\n'  > run/sbs-f1/home/src/vimrc
  printf 'handwritten\n' > run/sbs-f1/home/.vimrc
  printf '(symlink "~/src/vimrc" "~/.vimrc")\n' > run/sbs-f1/home/.config/shtar/config.lisp
  ./box sbs-f1 sh -c 'ST=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $ST sync; ls -la ~; cat ~/.vimrc'
  # then remove the line and sync again:
  : > run/sbs-f1/home/.config/shtar/config.lisp
  ./box sbs-f1 sh -c 'ST=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar; $ST sync; ls -la ~; cat ~/.vimrc'
  ```
- Observed:
  ```
  [chg ] symlink  /home/u/src/vimrc /home/u/.vimrc  (.config/shtar/config.lisp:1)
         mkdir -p "$(dirname '/home/u/.vimrc')" && ln -sfn '/home/u/src/vimrc' '/home/u/.vimrc'

  1 statement: 1 changed
  lrwxrwxrwx 1 shaul users 17 ... .vimrc -> /home/u/src/vimrc
  from repo
  ...
  [rm  ] symlink  /home/u/src/vimrc /home/u/.vimrc
         no longer in the file: rm -f '/home/u/.vimrc'
  ...
  cat: /home/u/.vimrc: No such file or directory
  ```
- Expected: a destination that is a hand-written file is preserved before being replaced, and
  put back when the declaration is removed. Shall does exactly this: it writes
  `~/.vimrc.shall-backup` and restores the original bytes when the line is removed (spec T6,
  `Shall/docs/spec/target-state.md:466`: *"A `link:` that replaces a file you wrote backs it up
  first, and removing the declaration puts it back"*). shtar has no such rule anywhere in its
  docs (`shtar/README.org`, `doc/`) and silently destroys the file; the symlink backend's check
  (`test "$(readlink {2})" = {1}`) cannot even see that a regular file was there, and its apply
  is `ln -sfn`.
- Cause: `shtar/backends/symlink.lisp:6-8` (`ln -sfn`), same shape in
  `shtar/backends/file.lisp:6` (`install -m 0644` overwrites). Nothing in shtar reads the
  existing destination before replacing it.

### wrong-result — Shall's `check drift` / `purge-undeclared` calls a package that the config declares "undeclared" and offers to delete it until a sync has claimed it

- Repro:
  ```sh
  cd /home/shaul/shall-hunt
  rm -rf run/sbs-f2; mkdir -p run/sbs-f2/home/stubs
  for p in apt apt-get apt-mark apt-cache dpkg dpkg-query brew pacman npm pipx flatpak cargo dnf zypper apk gsettings systemctl git sudo; do
    cp run/sidebyside-stubplus.sh run/sbs-f2/home/stubs/$p; chmod +x run/sbs-f2/home/stubs/$p; done
  mkdir -p run/sbs-f2/home/.config/shall/{modules,profiles,locks}
  printf 'Main\n' > run/sbs-f2/home/.config/shall/active
  printf 'use tools\n' > run/sbs-f2/home/.config/shall/profiles/Main
  printf 'apt\n' > run/sbs-f2/home/.config/shall/priority
  printf 'apt:jq\n' > run/sbs-f2/home/.config/shall/modules/tools.txt
  mkdir -p run/sbs-f2/home/.stub/apt; echo 1.0 > run/sbs-f2/home/.stub/apt/jq; echo 1.0 > run/sbs-f2/home/.stub/apt/ripgrep
  ./box sbs-f2 sh -c 'SH=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SH sync --yes'   # already installed, claims jq
  # now declare the already-installed ripgrep as well:
  printf 'apt:jq\napt:ripgrep\n' > run/sbs-f2/home/.config/shall/modules/tools.txt
  ./box sbs-f2 sh -c 'SH=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SH check drift'
  ./box sbs-f2 sh -c 'SH=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SH --dry-run purge-undeclared --yes'
  ```
- Observed:
  ```
  ? undeclared — installed, nothing declares it, `purge-undeclared` removes it (1):
      apt:ripgrep
  ...
  Shall manages 1 package(s). This will remove 1:

    apt:ripgrep

  [DRY-RUN] Nothing removed.
  ```
  `modules/tools.txt` line 2 says `apt:ripgrep`.
- Expected: `apt:ripgrep` is declared by an active module (`use tools`, active `Main`), so it is
  not undeclared. Spec II.11 (`Shall/docs/spec/target-state.md:2042-2046`) defines the set as
  *"every installed package nothing declares, dependency closure and all"*, and the same page's
  rule is *"A thing Shall never declared is left alone by sync and removed by purge-undeclared"*.
  shtar's `sync --prune` on the identical machine keeps the declared pairs and removes nothing:
  ```
  [ ok ] apt     jq  (.config/shtar/config.lisp:1)
  [ ok ] apt     ripgrep  (.config/shtar/config.lisp:2)
  2 statements: 2 ok
  ```
  (the same state there is `(apt "jq")\n(apt "ripgrep")` with both stubs pre-installed).
- Cause: `Shall/src/app/inventory.rs:411-414` filters the crawl only by
  `!state.is_managed(&pkg.backend, &pkg.name)` (the registry of what sync installed), never by
  the resolved declaration set. So before the next `sync` claims a declared line, both
  `check drift` (`src/verbs/plan.rs:44`) and `purge-undeclared`
  (`src/verbs/cleanup.rs:344`) report and delete a package the file declares.

### misleading — shtar says a missing manager's command "was not attempted" after it ran it

- Repro: machine with no `apt-get`/`dpkg` on PATH (stubs removed), config `(apt "ripgrep")`,
  `sudo` present; run `shtar sync` and read `~/.stub/log`.
  ```
  [skip] apt     ripgrep  (.config/shtar/config.lisp:1)
         this machine has no apt-get, so sudo apt-get install -y 'ripgrep' was not attempted

  1 statement: 1 skipped
  ```
  while `~/.stub/log` contains `sudo apt-get install -y ripgrep` — the command was run and
  failed (exit 127), and only then classified as a skip.
- Expected: either check the program's presence before running the apply, or word the message as
  "failed because the machine has no apt-get". The skip itself is documented and exit 0 is
  correct; only the sentence claiming nothing was attempted is false.
- Cause: `shtar/src/run/enact.lisp:33-46` runs the command first through `perform` and only
  inspects `absent-manager-p` in the failure branch, then reports "was not attempted".

## 4. Disagreements that are intended (not bugs)

- **Removing a line for a package that pre-dated its declaration.** shtar leaves it in place
  (`README.org`, "Only what shtar installed is ever taken out"); Shall removes it because `sync`
  recorded it as managed and the file is the truth (`Shall/README.md`). Each matches its own
  documentation.
- **`--yes` / confirmation prompts.** Shall refuses to apply in a non-interactive shell without
  `--yes` (exit 3); shtar has no prompts by design (`README.org`, "What it does not do: no
  confirmation prompts").
- **Dry run.** Shall has `--dry-run`; shtar rejects the flag and offers `check` and `emit sh`
  instead (documented: "no dry-run flag (that is `emit`)").
- **Failed install retries.** Shall retried the failing `apt install` 4 times, shtar once;
  retry is a documented per-side setting (`[query] retries` in Shall, `:retry` in shtar), both
  ended exit 1 with nothing installed.
- **`adopt`.** Shall writes `modules/adopted.txt` and records the packages as managed; shtar
  prints `(apt "…")` lines and claims nothing ("`adopt` prints statements and claims nothing").
- **`purge-undeclared` vs `sync --prune` gate.** Shall refuses a mass purge via a ratio guard
  unless `--allow-mass-purge`, and asks for `--yes`; shtar performs `--prune` with no prompt.
  Both documented.
- **Non-empty `dir:` undeclared.** Both leave the directory; Shall warns and exits 0, shtar
  reports `[FAIL]` and exits 1. Both documented/consistent with each tool's own exit-code
  contract.

## 5. Checked and fine

- Install through apt, exit code, stub log and installed-file state: both tools agree.
- Already-installed package: both make no change, exit 0 (Shall only lists; shtar probes and
  records a lock).
- `absent:` on an installed package: both remove it (Shall exit 0, shtar `[chg]` exit 0).
- Removing a line for a package the tool itself installed: both uninstall it.
- Failed install (manager exit 1): both exit 1, nothing on disk, no false success.
- Manager missing: both skip, exit 0.
- `dir:` creation and idempotence: both make it once and report no change the second time.
- `--dry-run sync` (Shall) and `check`/`emit sh` (shtar) change nothing on disk.
- `adopt` on the same machine: both list `jq` and `ripgrep` (shtar as statements, Shall into an
  adopted manifest).
- Non-empty directory undeclared: neither tool deletes the user's file.
