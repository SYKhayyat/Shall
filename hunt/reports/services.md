# services — non-package declarations (services, settings, firewall, schedules, repos, adapters, hooks, vars providers)

Environment note: the sandbox binds the host's `/etc`, and the host is NixOS, so `/etc/NIXOS`
exists inside every box and Shall routes `service:`/`firewall:` through the NixOS module writer
(and its `[nixos] config_dir`). For the non-NixOS paths (ufw, sysvinit) I hid the marker with a
nested bwrap that re-binds `/etc` from a copy without `NIXOS`:

    cp -a /etc $HOME/etc2 && rm -f $HOME/etc2/NIXOS
    BW="/hunt/bin/bwrap-root/bin/bwrap --ro-bind / / --bind $HOME/etc2 /etc --bind $HOME /home/u \
        --proc /proc --dev /dev --tmpfs /tmp --chdir /home/u --clearenv \
        --setenv HOME /home/u --setenv USER u \
        --setenv SHALL_CONFIG_DIR /home/u/cfg --setenv SHALL_DATA_DIR /home/u/data \
        --setenv PATH /home/u/stubs:/run/current-system/sw/bin"
    $BW $SHALL <command>

All other steps in each repro run through `/home/shaul/shall-hunt/box NAME sh -c '…'` directly.

---

### wrong-result — deleting the last `firewall:` line closes no port, clears the ledger, and then reports no drift
- Severity: wrong-result (a declared port is never closed; `check drift` then says the machine matches)
- Repro (non-NixOS host, ufw adapter):
```
./box svc-ufw sh -c '
  mkdir -p $HOME/stubs $HOME/.stub $HOME/cfg
  cp -a /etc $HOME/etc2; rm -f $HOME/etc2/NIXOS
  cat > $HOME/stubs/ufw <<"EOF"
#!/bin/sh
echo "ufw $*" >> $HOME/.stub/log
s=$HOME/.stub/ufw; mkdir -p $s
case "$1" in
  allow) touch $s/$(echo $2 | tr / _) ;;
  delete) rm -f $s/$(echo $3 | tr / _) ;;
  status) echo "Status: active"; echo "Default: deny (incoming), allow (outgoing), disabled (routed)";
          for f in $s/*; do [ -f "$f" ] || continue; b=$(basename $f); echo "${b%_*}/${b#*_}  ALLOW IN  Anywhere"; done ;;
  *) exit 0 ;;
esac
EOF
  cat > $HOME/stubs/sudo <<"EOF"
#!/bin/sh
while [ $# -gt 0 ]; do case "$1" in -n|-v) shift;; --) shift; break;; -*) shift;; *) break;; esac; done
case "$1" in "") exit 0;; *) exec "$@";; esac
EOF
  chmod +x $HOME/stubs/ufw $HOME/stubs/sudo
  export SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl SHALL_CONFIG_DIR=/home/u/cfg SHALL_DATA_DIR=/home/u/data
  $SHALL init >/dev/null; printf "apt\n" > $HOME/cfg/priority
  printf "firewall:22/tcp\nfirewall:80/tcp\n" > $HOME/cfg/modules/res.txt
  printf "use res\n" > $HOME/cfg/profiles/Main
  BW="…(nested bwrap above)…"
  $BW $SHALL sync -y            # places both
  printf "firewall:22/tcp\n"   > $HOME/cfg/modules/res.txt
  $BW $SHALL sync -y            # closes 80 — works: `ufw delete allow 80/tcp`
  printf ""                    > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $BW $SHALL sync -y            # last line removed
  echo LOG; cat $HOME/.stub/log
  echo STATE; ls $HOME/.stub/ufw
  echo LEDGER; cat $HOME/cfg/locks/extras.*.toml
'
```
- Observed:
```
 WARN `firewall:22/tcp` is no longer declared — undoing it.
LOG                      (empty — no ufw command ran)
STATE
22_tcp                   (the port is still open)
LEDGER
schema = 2
records = []             (the row is gone, so nothing will retry)
```
  and `shall check drift` afterwards prints
  `System matches your manifests; nothing to install, no drift, nothing undeclared.` (exit 0).
  `shall apply --delete "firewall:22/tcp"` from a clean state is the same: it removes the line,
  runs no `ufw delete`, and leaves the port open.
- Expected: deleting the last `firewall:` line closes the ports Shall opened, the way deleting one
  of two lines does (that case did run `ufw delete allow 80/tcp`). The spec says the same for every
  resource: `docs/spec/target-state.md:1877-1882` — "`service:`, `setting:`, `shim:`, `schedule:` or
  `repo:` line that leaves the model is torn down", and the firewall section says removing a
  declaration closes the port (N5, `docs/spec/target-state.md:1080-1081` / firewall adapter docs).
- Cause: `src/app/apply/firewall.rs:47` — `if declared.is_empty() { return Ok(()); }` returns before
  any listing or diff, so an empty firewall model closes nothing. Then the teardown path
  (`src/app/apply/extras.rs:658-663`, `K::Firewall => Ok(())`) treats the undo as done and
  `reconcile` saves a ledger with the row dropped. The comment there says "Firewall::apply diffs
  what is in force against what is declared and closes the difference", which is true only when
  `declared` is non-empty.

### wrong-result — a `firewall:default/incoming` policy is never reverted when its line is removed
- Severity: wrong-result (default-deny stays in force after the declaration is deleted, and the ledger forgets it)
- Repro: same `svc-ufw` box as above, with
```
printf "firewall:22/tcp\nfirewall:default/incoming @value=deny\n" > $HOME/cfg/modules/res.txt
$BW $SHALL sync -y     # runs `ufw default deny incoming`
printf "firewall:22/tcp\n" > $HOME/cfg/modules/res.txt
: > $HOME/.stub/log
$BW $SHALL sync -y
cat $HOME/.stub/log     # only `ufw status verbose` — no `ufw default ...`
```
- Observed: `WARN firewall:default/incoming is no longer declared — undoing it.` and the log shows
  only `ufw status verbose`; `ufw default` is not called, while the ledger row is cleared. (If the
  last line was a policy line only, the first bug's early return applies too.)
- Expected: the default policy Shall set (`ufw default deny incoming`) is undone when the line goes
  away, like every other resource.
- Cause: `src/app/apply/firewall.rs:223-264` only ever loops over `declared` `Rule::Default`
  entries to set the policy; there is no removal branch for a default declaration, and
  `extras::undo_extra`'s `K::Firewall` arm returns `Ok(())` trusting `Firewall::apply` to have done
  it.

### wrong-result — `@after_install=` (and every per-declaration hook option) parses, is approved, and never runs
- Severity: wrong-result (a hook the user declared never executes; no warning, no approval entry)
- Repro:
```
./box svc-hooks sh -c '
  …(apt/apt-get/sudo stubs as in the run)…
  cat > $HOME/cfg/setup.sh <<"EOF"
#!/bin/sh
echo ran >> $HOME/.stub/pkg-hooks
EOF
  chmod +x $HOME/cfg/setup.sh
  printf "apt:nginx {\n  after_install = ./setup.sh\n}\n" > $HOME/cfg/modules/starter.txt
  $SHALL sync -y
  ls $HOME/.stub/pkg-hooks
'
```
- Observed: the package installs (`apt install -y nginx`), `$HOME/.stub/pkg-hooks` does not exist,
  `shall lock` prints only `Lock: approved 0 hook(s)`, and `shall check config` does not list the
  hook. There is no warning and no error. (The equivalent `[hooks.after_install] nginx = "…"` in
  `preferences.toml` does run — verified in the same box, after `shall lock` — so the hook engine
  itself works; the per-declaration option is simply never read.)
- Expected: `docs/spec/target-state.md:2204-2205` — "Per-package hooks are attached to a
  declaration (`apt:nginx { after_install = ./setup.sh }`) and fire inside the engine for that one
  package, keyed per package (`after_install:nginx` ≠ `after_install:redis`)" — and
  `docs/spec/target-state.md:2562` maps the old hooks table to `apt:nginx@after_install=./setup.sh`.
  The grammar accepts the option on purpose (`src/config/grammar/statement/validate.rs:679`,
  `tests/config/grammar/a_declaration_block_body_is_options.rs`).
- Cause: no code reads a hook option off a package statement. `LuaHooks::run_hook`
  (`src/app/hooks.rs:217-236`) reads only `config.hooks` (the `[hooks]` table from
  `preferences.toml`, `src/config/declaration.rs:857`). `run_hook` is called by the transaction
  (`src/core/transaction/retry.rs:348,564`) with the package name; a search of `src/` for
  `after_install`/`before_install` finds no consumer of `PackageSpec.options`.

### misleading — removing a schedule warns that Shall "had registered nothing for it" after just removing it
- Severity: misleading
- Repro:
```
./box svc-sched sh -c '
  …(systemctl stub)…
  printf "schedule:nightly @cron=0 3 * * *,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  : > $HOME/cfg/schedules
  $SHALL sync -y
'
```
- Observed:
```
 WARN Schedule: removed 1 schedule(s) this machine still ran and no line needs: nightly. Shall put them there.
 WARN `schedule:nightly` is no longer declared — undoing it.
 WARN `schedule:nightly`: Shall had registered nothing for it. If the line was adopted, the job still runs from where it was found; stop it there.
```
  with `$HOME/.config/systemd/user/` now empty (the timer was really removed). The same warning
  appears on a rename (`nightly` → `nightly2`) and on every normal schedule deletion.
- Expected: no "adopted, still running" warning for a timer this run just removed. That message is
  for a schedule found in a foreign cron/systemd entry (`#329`); here the scheduler phase
  (`remove_what_is_no_longer_declared`) already deprovisioned it, and then `extras::undo_extra`
  looks for it and finds nothing.
- Cause: `src/app/apply/extras.rs:578-587` — `undo_extra`'s `K::Schedule` arm checks
  `scheduler.installed(...)` after the schedule phase has already removed the unit, so its
  "Shall had registered nothing for it" branch fires after every normal removal.

### wrong-result — a `repo:` added with `@url=` is removed by its name, not by the address that was added
- Severity: wrong-result (the repo is not removed on a real manager; the command is wrong)
- Repro (apt manager, stub `add-apt-repository` logs its argv):
```
./box svc-repo sh -c '
  …(apt/apt-get/dpkg/apt-mark/apt-cache/sudo stubs)…
  printf "repo:apt:myrepo @url=https://example.com/repo\n" > $HOME/cfg/modules/res.txt
  $SHALL sync -y       # logs: add-apt-repository -y https://example.com/repo
  printf "" > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $SHALL sync -y       # logs: add-apt-repository --remove -y myrepo
  cat $HOME/.stub/log
'
```
- Observed:
```
add-apt-repository --remove -y myrepo
```
  where the add ran `add-apt-repository -y https://example.com/repo`. The name is the *identifier*
  from the declaration; the source that was actually added is the `@url=` address.
- Expected: the removal passes the same source the add was given (or resolves the listing to the
  url), as `GenericRepoManager::url_for` already does for rows whose `remove_args` carry `{url}`.
  `docs/spec/target-state.md` and `src/config/grammar/statement/mod.rs:222-227` define `@url=` as
  "where the repository actually lives"; `adopt` writes `repo:apt:NAME @url=URL` lines
  (`src/app/adopt/mod.rs:1524-1529`) so this path is the normal one for adopted repositories.
- Cause: `src/backends/generic/search.rs:595-640` — `remove_repo` fills `{name}` with the
  identifier and only calls `url_for` when the `remove_args` template itself contains `{url}`.
  apt's row (`src/backends/registry/system.rs:92-100`: `remove_args = ["--remove","-y","{name}"]`)
  uses `{name}` while its `add_args` uses `{url}`, and the `Update` path never carries the
  declaration's `@url=` into the teardown (`extras::undo_extra` `K::Repo` passes only `spec`).

### misleading — `sync` adds/refreshes a repository and still prints `already up to date`
- Severity: misleading (a real change happened; the summary says nothing did)
- Repro:
```
./box svc-repo2 sh -c '
  …(apt + add-apt-repository + sh stubs; sh stub feeds `$HOME/.stub/sources` so the
    apt listing is readable and empty)…
  : > $HOME/.stub/sources
  rm -f $HOME/cfg/locks/extras.*.toml
  printf "repo:apt:ppa:foo/bar\n" > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $SHALL sync -y
  cat $HOME/.stub/log
  cat $HOME/.stub/sources
'
```
- Observed:
```
 WARN Repo: apt index refresh failed: `apt` failed (exit 1): stub: no idea how to be apt — a package from a new repo may not be found yet.
already up to date
```
  and the log holds `add-apt-repository -y ppa:foo/bar` + `apt update`, and `.stub/sources`
  gained the repo. The same state asked of `shall check drift` says
  `+ declared and not in effect — sync would place (1): repo:apt:ppa:foo/bar`,
  and `shall plan --dry-run` says `1 resource(s) to place`.
- Expected: a run that ran `add-apt-repository` does not report `already up to date` — that
  sentence is the claim `Reconciled::placed_resources`/`applied` is supposed to carry (the same
  claim N-2 fixed for `link:`, `service:` and `setting:`).
- Cause: `src/verbs/sync.rs:305` applies `app.repositories().apply(&state)` **before**
  `apply_non_package_phases`, where `resources = app.extras().changes(state)` is computed
  (`src/verbs/sync.rs:728`). By then the repo is already listed, `in_effect` is true, `place`
  is empty and `phases.changed` is 0, so `handle_sync` prints `already up to date`
  (`src/verbs/sync.rs:1203`). The dry-run path (`--dry-run sync`) reports the repo correctly.

### wrong-result — editing a schedule between `@reboot` and a cron time leaves the old carrier unit armed
- Severity: wrong-result (the job runs twice, or at the old time after the edit)
- Repro:
```
./box svc-sched sh -c '
  …(systemctl stub that records enabled units)…
  export SHALL=… SHALL_CONFIG_DIR=/home/u/cfg SHALL_DATA_DIR=/home/u/data
  printf "schedule:boot @cron=@reboot,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  ls $HOME/.stub/systemd            # shall-boot.service (enabled)
  printf "schedule:boot @cron=0 5 * * *,run=sync\n" > $HOME/cfg/schedules
  $SHALL sync -y
  ls $HOME/.stub/systemd            # shall-boot.service AND shall-boot.timer
  # and the reverse:
  printf "schedule:boot @cron=0 5 * * *,run=sync\n" > $HOME/cfg/schedules; $SHALL sync -y
  printf "schedule:boot @cron=@reboot,run=sync\n" > $HOME/cfg/schedules; $SHALL sync -y
  ls $HOME/.config/systemd/user     # shall-boot.service AND shall-boot.timer (timer never removed)
'
```
- Observed: after `@reboot` → cron the old `shall-boot.service` is still enabled (only
  `systemctl --user enable --now shall-boot.timer` was issued; no `disable` of the service).
  After cron → `@reboot` the old `shall-boot.timer` file and its enablement remain on disk
  (`shall-boot.timer` is still under `.config/systemd/user` and still enabled), while only
  `enable shall-boot.service` was issued. So the edited schedule keeps firing under the previous
  shape beside the new one.
- Expected: one schedule line is one armed job — changing its shape replaces the carrier.
  Provisioning elsewhere is idempotent and removal (`remove_task`) removes both units
  (`src/app/scheduler/systemd.rs:475-520`).
- Cause: `src/app/scheduler/systemd.rs` `add_task` (the `LinuxSystemdProvisioner` arm around
  lines 400-470) writes the `.service` unconditionally and the `.timer` only when
  `cron != "@reboot"`, but never removes a leftover `.timer` when switching to `@reboot` and never
  disables a previously enabled `.service` when switching from `@reboot` to a timer.

### misleading — `shall lock` on an unapproved adapter prints the unapproved refusal at it first
- Severity: misleading (small)
- Repro:
```
./box svc-adapter sh -c '
  …write adapters/backends.toml, approve nothing…
  $SHALL lock
'
```
- Observed:
```
ERROR `adapters:backends.toml` (adapter definition) has never been approved.
  It runs code on this machine, and Shall will not run what it has not seen.
  Review it, then run `shall lock` to approve it.
Lock: approved `adapters/backends.toml` at its current hash.
```
- Expected: the command that approves does not tell the user to run itself.
- Cause: the error is emitted when the config registry is built (`src/backends/onboarder.rs:935-939`,
  `read_approved_definitions` → `unapproved` logs `error!`) before `handle_lock` runs.

### misleading — `shall adapters` reports a skipped user backend row as "in use" with 1 row
- Severity: misleading (small)
- Repro:
```
./box svc-adapter2 sh -c '
  …adapters/backends.toml with name = "apt" (a name that already exists)…
  $SHALL lock >/dev/null 2>&1
  $SHALL adapters
'
```
- Observed:
```
 WARN Skipping custom backend 'apt': a backend with that name already exists. Add `overrides = true` …
SURFACE     ROW                STANDING     ROWS
backends    [[backend]]        in use       1
```
  (the `--json` form says `"rows_in_force": 1` too) although the only row was skipped and no
  `apt` override is in effect.
- Expected: `rows_in_force` counts the rows actually in force (the skipped row contributed 0).
- Cause: `src/app/adapters.rs:192` reports `InUse { rows: rows.len() }` from the parsed TOML
  array; the duplicate-name skip happens later in `register_custom_backends`
  (`src/backends/onboarder.rs`), so the count and the "in use" word are not reduced by it.

---

## Checked and fine

- `setting:` (gsettings store): place, idempotent second sync (`already up to date`), value change,
  and delete (`gsettings reset`) all work and revert. `@scope=system` on a store with no system
  commands is refused by name; a `setting:` without `@value=` is refused at parse. Ledger keeps
  `kind="setting" subject="<schema>/<key>"` and empties cleanly on delete.
- `service:` through the sysvinit adapter (`service` + `update-rc.d` stubs): `@enabled=true,status=running`
  → `update-rc.d nginx enable` + `service nginx start`; second sync is `already up to date`;
  `@enabled=false` change disables; deleting the line stops and disables it and clears the ledger;
  `shall apply` / `shall apply --delete` do the same and write/remove the line in
  `modules/imperative.txt`.
- `service:` through the NixOS route (`servers.nginx.enable`) with the NixOS `[nixos] config_dir`
  set: writes only the touched attributes, idempotent with a live init, change `@status=running` →
  `@status=stopped` rewrites `enable = false`, deletion rewrites the module, runs rebuild, and
  with an init present the extras teardown stops/disables via the init and clears the ledger.
  (With no init at all — which the sandbox always has unless a stub is provided — the teardown
  cannot stop the service and keeps the ledger row, which is the provider's stated
  "no init running here" behaviour rather than a file bug.)
- `firewall:` ports through the NixOS route: place, idempotent, removing one of two, removing all,
  and the default-policy line all rewrite the module and rebuild as expected.
- `firewall:` through the ufw adapter, while at least one firewall line remains: opening, closing
  the undeclared port, and the lockout/listing guard work (`ufw status verbose` before any change).
- `schedule add` / `schedule list` / `schedule remove`: writes the `schedule:` block into the
  `schedules` file, provisions the timer, lists it, and removal deprovisions and empties the file
  (aside from the spurious warning listed above).
- `schedule:` in `schedules`: provision (`shall-nightly.timer`/`.service` under
  `~/.config/systemd/user`, `systemctl --user daemon-reload`, `enable --now`), idempotent second
  sync, cron change rewrites the timer, rename deprovisions old and provisions new, `enabled=false`
  disables, deleting the line removes both units and clears the ledger.
- `repo:` (apt): `repo:apt:ppa:foo/bar` adds with `add-apt-repository -y ppa:foo/bar`, a sync with
  the same line does not add it twice when the manager lists it, delete runs
  `add-apt-repository --remove -y ppa:foo/bar` and clears the ledger, and an `@url=` on a manager
  with no `{url}` add template is refused by name.
- `adapters/settings.toml`: a user `[[setting_store]]` (myconf) is refused until `shall lock`, then
  is used for `setting:` read-before-write, change and `reset` removal; `shall adapters` lists it.
- `adapters/backends.toml`: unapproved and changed files are refused by name and not parsed;
  `shall adapters` shows standing and row count (`no rows` for a wrong `[[backends]]` table);
  `shall lock` approves; custom `mytool:` installs, converges (`already up to date`), and removes.
- Hooks: `[hooks.after_install]` Lua/shebang hooks refuse until `shall lock`, then run inside the
  install for the named package; event hooks in `hooks/after_sync` refuse until `lock`, then fire on
  a sync that changed the machine (and not on a no-op sync); deleting/changing a hook makes it
  unapproved again.
- Vars providers: `vars.sh` (external) and `vars.shall` (embedded) require `shall lock` before
  running, report the resolved typed values from `shall vars`, and are refused again after an edit;
  two provider files present without `[vars] source` is refused naming both.
