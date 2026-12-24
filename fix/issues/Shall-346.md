# Shall #346: Shall's `check drift` / `purge-undeclared` calls a package that the config declares "undeclared" and offers to delete it until a sync has claimed it

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```sh
  cd $HUNT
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

<details><summary>Skeptic's notes</summary>

- Repro: module `tools.txt` with `apt:jq` after sync, then append `apt:ripgrep` (already installed
  in the stub) and run `check drift` and `--dry-run purge-undeclared --yes`.
- Observed:
  ```
  already up to date
  ? undeclared — installed, nothing declares it, `purge-undeclared` removes it (1):
      apt:ripgrep
  exit=0
  Shall manages 1 package(s). This will remove 1:

    apt:ripgrep

  [DRY-RUN] Nothing removed.
  ```
- Corrected severity: wrong-result (data-loss if purge is actually run).
- Why: `src/app/inventory.rs:411-414` filters only by `state.is_managed`, never by the declared
  set, contradicting spec II.11 (`docs/spec/target-state.md:2042-2046`).

</details>

