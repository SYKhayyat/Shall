# removal

### wrong-result — the schedules phase asks the removal guard with a fresh ledger, so `max_total_changes` lets package and schedule removals each pass and the refusal arrives after both are gone

- Repro (fresh `run/removal` box; stubs extended only for `systemctl --user`):
  ```
  S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
  rm -rf ~/.config ~/.local ~/.stub
  $S init
  printf "apt\n" > ~/.config/shall/priority
  printf "apt:alpha\n" > ~/.config/shall/modules/starter.txt
  printf "schedule:one @cron=0 1 * * *,run=sync\n" > ~/.config/shall/schedules
  $S sync --yes                      # installs apt:alpha, registers shall-one.timer
  printf "[guard]\nmax_total_changes = 1\n" > ~/.config/shall/preferences.toml
  : > ~/.config/shall/modules/starter.txt
  : > ~/.config/shall/schedules
  $S sync --yes; echo exit=$?
  ls ~/.stub/apt/ ~/.config/systemd/user/
  ```
- Observed:
  ```
  Planned changes:
    install 0   remove 1   (total 1 change(s))
  ...
  Status:       SUCCESS
  Removals:     1
    ✓ [apt     ] alpha                (59ms)

   WARN Schedule: removed 1 schedule(s) this machine still ran and no line needs: one. Shall put them there.
  sync: refusing this removal.
    - it makes 2 changes in total, over the limit of 1 ([guard] max_total_changes)
  exit=3
  --- after: installed=[] units=[]
  ```
  The run exits 3 with `sync: refusing this removal` yet has already uninstalled `apt:alpha` **and** deprovisioned the schedule (`shall-one.service`/`.timer` gone).
- Expected: one command's changes share one removal ledger, so the ceiling is a budget for the command. `src/app/sync/guard.rs`'s `Reaping` doc says exactly this ("One value, owned by the command; a caller cannot pass the wrong number because a caller no longer passes a number") and `max_total_changes` is documented as "a command that changes more than this many things ALL". A refused run must refuse *before* the first removal.
- Cause: `src/app/apply/schedules.rs:243` calls `guard::enforce_extras(..., &crate::app::sync::guard::Reaping::new(), ...)` — a fresh ledger for the schedule teardown. The `Schedules` struct has no `reaping` field, so the schedule phase never sees the package removal the transaction just recorded (`reaping.so_far(Package) == 1`) nor the running total; its own 1-extra ask is `1 <= 1` and passes. The extras reconcile that runs afterwards (`src/verbs/sync.rs:808`) uses the shared ledger, sees `2 > 1`, and refuses after both removals have already been executed. The same `Reaping::new()` also means a schedule removal is never recorded in the command's ledger, so anything measured after it undercounts.
### misleading — `shall protected <resource key>` answers "protected: yes" for a `link:`/`service:`/`shim:` key, and `sync` tears that resource down anyway

- Repro:
  ```
  S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
  $S init
  mkdir -p ~/.config/shall/dotfiles; printf "user-vimrc\n" > ~/.config/shall/dotfiles/vimrc
  printf "link:./dotfiles/vimrc @target=~/.vimrc\n" > ~/.config/shall/modules/starter.txt
  printf "vimrc-existing\n" > ~/.vimrc
  $S sync --yes                       # places link:/home/u/.vimrc
  $S protected "link:/home/u/.vimrc"; $S protected "service:nginx"; $S protected "shim:my-tool"
  : > ~/.config/shall/modules/starter.txt
  $S sync --yes                       # tears the link down, restores ~/.vimrc
  ```
- Observed:
  ```
  PACKAGE                        PROTECTED  REASON
  link:/home/u/.vimrc            yes        its manager reports a name no line can hold, so Shall cannot manage it — and removing what you cannot declare is not something you asked for
  service:nginx                  yes        its manager reports a name no line can hold, …
  shim:my-tool                   yes        its manager reports a name no line can hold, …
  ```
  and then the teardown: `WARN \`link:/home/u/.vimrc\` is no longer declared — undoing it.` followed by `~/.vimrc` restored. Nothing was refused.
- Expected: the inspector's answer matches the enforcer's. The guard refuses an extras teardown only when a `protected_packages` rule matches the key or its basename (`guard.rs::inspect_removals`, `RemovalKind::Extra` arm, which uses `protected_names`); `link:`/`service:`/`shim:` keys are not "protected: yes" from removal, and the sentence about "a name no line can hold" is false for them (the grammar holds `link:`, `service:` and `shim:` lines). `src/app/sync/guard.rs:10` says of both the enforcer and the inspector: *"an inspector that contradicts the enforcer is worse than none, because it is believed."*
- Cause: `src/verbs/cleanup.rs::handle_protected` splits the argument with `split_removal_target`, which returns `(None, "link:/home/u/.vimrc")` (the whole string) because the argument parses as a `Statement::Link`, not a `Statement::Package`; the subsequent `protection_of(cfg, None, name, ..)` then fails `is_declarable(None, name)` and returns `Protection::Undeclarable` (`src/app/sync/guard.rs:268`). The guard's own extras path (`inspect_removals` with `RemovalKind::Extra`) never calls `protection_of` and skips the declarability test, so the two answers diverge for every resource key.

## Checked and fine

- **Pre-existing `link:` target (regular file).** `printf original > ~/.vimrc`, declare
  `link:./dotfiles/vimrc @target=~/.vimrc`, `sync --yes`: creates `~/.vimrc` symlink and
  `~/.vimrc.shall-backup` holding `original`; deleting the line and syncing restores `original`
  into `~/.vimrc` and removes the backup.
- **Protected package removal through `sync`.** With `[guard] protected_packages = ["alpha"]`,
  deleting `apt:alpha` and syncing refuses noisily ("1 package(s) installed and declared nowhere
  that `sync` will not remove — protected by config rule `alpha`") and `alpha` stays installed;
  `shall protected apt:alpha` agrees.
- **`purge-undeclared` on a stub machine.** Two managed apt packages + one stray: the preview
  lists exactly `apt:stray`, the engine removes only `stray`, `alpha`/`beta` untouched, and the
  summary reports `Removed 1 package(s); 0 remain installed.`
- **`unmanage` inside a `when` block.** `unmanage apt:jq` removes the single declaration line
  from inside `when os == linux { … }`, leaves the block valid (a later `check config` says OK)
  and drops the registry row; the package stays installed.
- **`dir:` teardown.** A `dir:~/mydir` Shall created is removed with the line; a
  `dir:~/userdir` that already existed (`PreExisting` in the ledger) is left in place with
  "Shall did not create it — the declaration is forgotten and the directory is left alone."
- **`link:` teardown of an untracked edited file.** A file at the target that Shall's
  `written-record` does not own is copied to `<target>.shall-backup.<n>` with a warning before
  the target is removed; no silent loss.
