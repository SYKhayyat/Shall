# Shall #349: snapshots from a provider using the default id template never age, so retention never prunes them

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  cd $HUNT/run/transaction/home
  rm -rf cfg2 data2 && mkdir -p cfg2/modules cfg2/profiles cfg2/adapters
  cat > cfg2/adapters/snapshot.toml <<'TOML'
  [[snapshot]]
  name = "fakesnap"
  detect = "fakesnap"
  create = ["fakesnap", "create", "x"]
  list = ["fakesnap", "list"]
  list_pattern = '(\S+)'
  delete = ["fakesnap", "delete", "{id}"]
  TOML
  printf 'use base\n' > cfg2/profiles/Default; printf 'Default\n' > cfg2/active
  printf 'pacman\n' > cfg2/priority; printf '# empty\n' > cfg2/modules/base.txt
  cat > cfg2/preferences.toml <<'TOML'
  [retention.snapshots]
  keep_last = 1
  keep_days = 1
  TOML
  cat > stubs/fakesnap <<'SH'
  #!/bin/sh
  db="$HOME/.stub/fakesnap"; mkdir -p "$db"
  printf '%s %s\n' fakesnap "$*" >> "$HOME/.stub/log"
  case "$1" in create) touch "$db/$2";; list) for f in "$db"/*; do [ -e "$f" ] && basename "$f"; done;; delete) rm -f "$db/$2";; *) exit 1;; esac
  SH
  chmod +x stubs/fakesnap
  mkdir -p .stub/fakesnap
  touch .stub/fakesnap/shall_pre_sync_20200101_000000 \
        .stub/fakesnap/shall_pre_sync_20200102_000000 \
        .stub/fakesnap/shall_pre_sync_20200103_000000
  cd $HUNT
  ./box transaction sh -c 'export SHALL_CONFIG_DIR=/home/u/cfg2 SHALL_DATA_DIR=/home/u/data2 SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl; $SHALL lock >/dev/null 2>&1; $SHALL snapshot prune; echo PRUNE=$?; ls .stub/fakesnap'
  ```
- Observed (verbatim):
  ```
  PRUNE=0
  shall_pre_sync_20200101_000000
  shall_pre_sync_20200102_000000
  shall_pre_sync_20200103_000000
  ```
  (no delete commands in `.stub/log`). Replacing those ids by 14-digit-contiguous ids
  (`shall_pre_sync_20200101000000` etc.) prunes 2 of 3 as expected, confirming the id shape is
  the cause.
- Expected, and why: `Snapshot::time_from_id` (`src/core/snapshot.rs:39-56`) exists so
  `list()` can recover creation time from the id Shall generated and retention can fire. It
  handles btrfs's `{ts}` 14-digit form and zfs's `@shall_YYYYMMDD_HHMMSS` form, but
  `ConfigSnapshotProvider::generated_id` (`src/core/snapshot.rs:351-374`) defaults to
  `shall_<label>_<%Y%m%d_%H%M%S>` with an underscore, whose last `_` segment is only 6 digits
  (`HHMMSS`), so `civil_from_digits` returns `None`. `list()` then falls back to
  `Timestamp::now()` (`src/core/snapshot.rs:585-586`) and every snapshot looks brand new, so an
  age rule (`keep_days`) never deletes anything (`prune_with_policy`, `src/core/snapshot.rs:930`).
- Cause: mismatch between `generated_id`'s default `%Y%m%d_%H%M%S` (`src/core/snapshot.rs:371`)
  and `time_from_id`'s `rsplit('_').next()` 14-digit check (`src/core/snapshot.rs:49-53`).

---

<details><summary>Skeptic's notes</summary>

- Repro (fresh box): a `adapters/snapshot.toml` provider `fakesnap` with no `id_template`, a
  shell stub answering create/list/delete, and three old ids created by Shall's default
  template (`shall_pre_sync_20200101_000000`, …):
  ```
  $SHALL lock >/dev/null 2>&1
  : > .stub/log
  $SHALL snapshot prune; echo PRUNE=$?; ls .stub/fakesnap; cat .stub/log
  ```
- Output:
  ```
  PRUNE=0
  shall_pre_sync_20200101_000000
  shall_pre_sync_20200102_000000
  shall_pre_sync_20200103_000000
  fakesnap list
  ```
  No `fakesnap delete` was issued. With 14-digit ids (`…20200101000000`) the same run prunes 2 of
  3, so the id shape is the cause.
- Why: `ConfigSnapshotProvider::generated_id`'s default is
  `shall_<label>_<%Y%m%d_%H%M%S>` (`src/core/snapshot.rs:368-373`), while
  `Snapshot::time_from_id` checks the trailing `_` segment for 14 digits
  (`src/core/snapshot.rs:49-53`); the default's last segment is 6 digits, so `list()` falls back
  to `Timestamp::now()` (`src/core/snapshot.rs:585-586`) and `keep_days` never fires.
- Corrected severity: **wrong-result** (unchanged) — retention silently keeps everything for
  any config-defined snapshot provider without an explicit 14-digit `id_template`.

---

</details>

