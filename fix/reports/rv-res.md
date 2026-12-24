# rv-res — regressions in resources (link, dir, dotfiles, services, schedules, firewall, settings, shims, shells, extras ledger)

Reviewed `git diff 509f3b24..65ae2d82` over `src/app/apply`, `src/backends/link.rs`, `src/backends/dir.rs`, `src/app/scheduler*`, plus the extras-ledger code those paths write to. Nothing edited in `fix/w-review`.

## 1. Removing a `firewall:default/…` line restores the default policy without the lockout precondition

- New code: `src/app/apply/firewall.rs:279-308` (`reset_default_policy`), dispatched from `src/app/apply/extras.rs:744-757`.
- Old code at `509f3b24`: `K::Firewall => Ok(())` — no command was run at all.

Concrete input: a machine reachable over SSH on port 2222 (`SSH_CONNECTION` names 2222), perimeter set by `firewall:default/incoming @value=allow` and no per-port rule (the SSH port is allowed only by that default). The line is recorded in `locks/extras.HOST.toml`.

- User deletes the `firewall:default/incoming` line and runs `sync` (or `apply --delete`).
- Before: the deleted line left the policy alone; the SSH session survived.
- After: `reconcile` -> `undo_extra` -> `reset_default_policy(Incoming)` runs `ufw default deny incoming` (`src/backends/firewall_adapters.toml` `reset_in`) straight through `run_firewall` at `firewall.rs:308`. There is no `would_close_session` / `session_port` check anywhere in this path, and the agent's `apply` path cannot catch it either: with `declared` empty, `default_denies_incoming` is `false` and `to_close` contains only the listed ports (none here). The session is cut on the next packet.

The firewall module's own precondition (`src/model/firewall.rs` N1) says every path that can close a port asks `would_close_session` first (`firewall.rs:132-139` is the only call). Deleting a default-`allow` line via this new reset path is exactly such a path, and it is the one that never asks.

## 2. Deleting the last `firewall:` line closes every rule the firewall lists, not only the ports Shall opened

- New code: `src/app/apply/firewall.rs:48-54` (early return now only when the ledger has no `firewall:` row) plus the unchanged `to_close` computation at `firewall.rs:118-122`.
- Old code at `509f3b24`: `firewall.rs:47` returned `Ok(())` whenever `declared.is_empty()`.

Concrete input: ledger holds one row, `firewall:22/tcp` (recorded when Shall opened it). The user also ran `sudo ufw allow 8080/tcp` by hand (never declared, never in the ledger). `ufw status verbose` lists both `22/tcp` and `8080/tcp`. The `firewall:22/tcp` line is deleted from the manifest.

- Before: `declared.is_empty()` returned early; neither rule was touched.
- After: the ledger has a `firewall:` row, so `apply` proceeds; `wanted_ports` is empty and `to_close` is every rule `parse_rules` read from the live listing (`firewall.rs:118-122`), so both `22/tcp` **and `8080/tcp`** go through `enforce_ports` and `deny_command`. The ledger row names only `22/tcp`, yet it is not consulted when building `to_close`.

The same overreach fires when the only removed line is a default policy: a ledger row `firewall:default/incoming` also satisfies `firewall_was_applied`, so deleting just that line closes every allow rule currently listed, even with no port line ever declared.

## 3. `systemd` `add_task` now kills a running scheduled service on every re-provision, not only when the shape changes

- New code: `src/app/scheduler/systemd.rs:431-448` (in particular `:442-447`).
- Old code at `509f3b24`: after `write_atomic` and `daemon-reload` in `add_task`, only `enable [--now] <carrier>` (or the `enabled = false` disable of `<carrier>`) ran; the service unit was never stopped.

Concrete input: schedule `backup` declared as a timer (`cron = "0 3 * * *"`, long-running `run`). It is currently executing (started by the timer). The user changes only the cron time to `"0 4 * * *"` and runs `sync` while the job is in flight. `Schedules::apply` sees `Standing::Differs` and calls `provision` -> `add_task`, which now executes `systemctl --user disable --now shall-backup.service` unconditionally (`systemd.rs:441-447`) before re-enabling the timer.

- Before: the unit files were rewritten, the timer re-enabled; the running `shall-backup.service` instance kept running.
- After: the same command that is meant to remove the *old carrier* also stops a currently running job, even though the shape did not change (the timer file existed before and after). The boot-job branch has the same unconditional shape at `:432-440` (timer removal is only wanted when transitioning from timer to `@reboot`, but it runs on every `add_task` for a boot job).

## 4. `firewall:` ledger rows are keyed by the parsed rule's spelling, while declarations keep the user's spelling

- New code: `src/app/apply/firewall.rs:356-361` (`record_applied` writes `ExtraKey::new(Firewall, rule.to_string())`, so the normalized `22/tcp`).
- Declaration keys: `src/core/extras_lock.rs:282-289` (`extra_key` uses `stmt.subject()` verbatim; the grammar at `src/config/grammar/statement/parse.rs:139-149` does not normalize it; `validate_firewall` only calls `Rule::parse`, which lowercases for comparison but does not rewrite the name).
- Old code at `509f3b24`: `apply` wrote no row (the row only came from `reconcile`, built from the declaration's own subject), so the two spellings could not disagree.

Concrete input: manifest line `firewall:22/TCP` (accepted by `Rule::parse`).

- Before: the port opened; the ledger row at the end of the run was `firewall:22/TCP`, matching the declaration.
- After: `record_applied` writes `firewall:22/tcp`. Then `Extras::reconcile` (`src/app/apply/extras.rs:341-480`) loads that row, computes `drift` against the declared set `{"firewall:22/TCP"}`, and on the same first sync warns `` `firewall:22/tcp` is no longer declared — undoing it. `` (`extras.rs:446-454`), calls `undo_extra` on it, and then rewrites the ledger with the declaration-keyed row `firewall:22/TCP`. A row written by the mid-run path is thus immediately misread as drift by the end-of-run reconciler, and the port opens fine while the log claims it is being undone.
