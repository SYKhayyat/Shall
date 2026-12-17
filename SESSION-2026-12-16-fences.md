# Shall — test-machinery session, 2026-12-16 (second half)

Branch `main`, base `72a1e3e4` (0.9.2), fence commit `a7b0252c` plus the two fences below.
The README/docs edits in the working tree are somebody else's and were left alone.

## Fences delivered

| file | population | what it asks |
| --- | --- | --- |
| `tests/e2e/a_preview_promises_what_the_run_does_for_every_kind_tests.rs` | `ResourceKind::ALL` | the preview names the declaration, the run keeps the promise, a second run promises nothing, the ledger is byte-identical |
| `tests/e2e/a_sync_leaves_every_foreign_artifact_where_it_found_it_tests.rs` | `ResourceKind::ALL` × 6 sentinel shapes | a sync touches what it declared and nothing else — 72 comparisons, and the declaration must actually be placed or the row is `not-watched` |
| `tests/e2e/removing_a_line_de_configures_exactly_that_resource_tests.rs` | `ResourceKind::ALL` | deleting a line removes exactly that resource, names the removal, and leaves a foreign file beside it alone |

Measured todays's answers:

- teardown: `dir link shim dotfiles generate setting` → removed-and-named; `exec` → **silent-removal (#310)**; `clone` → **never-placed (#305)**; `repo schedule service firewall` → deferred with the run's own reason.
- sentinels: every kind that places anything is `untouched`; nothing to clobber for the host kinds (deferred) and for `clone` (never placed).

## Issues filed this session (9)

#303 sync reports nothing for the resources it placed · #304 setting: promise repeats, ledger
lies · #305 failed `git clone` recorded as placed, exit 0 · #306 dotfiles: promise repeats ·
#307 link: two spellings in two previews · #308 `OptionKind::ALL` short by `Repo`/`Clone` ·
#309 relative `@undo=` runs from the wrong directory, never recovers, exit 0 · #310 a successful
`@undo=` is silent · #311 the file → model → file round trip cannot be fenced (no writer).

## Watchability survey (measured, not assumed)

- teardown per kind: watchable for `dir link shim dotfiles exec`; `setting` needs a store (a user
  `[[setting_store]]` row + `shall lock` works — measured — and the fence does not build it yet);
  `clone` passes vacuously until #305, hence the placement precondition.
- sentinels: watchable at the filesystem level for every place-kind.
- `service schedule repo firewall` apply: **not watchable from a spawned binary** (the act goes
  through `sudo`, and a fake `sudo` on `PATH` is never called — measured, 0 calls), but watchable
  in-process through `CommandExecutor::with_layer(MockExecutor, vfs)` + `Config::sandboxed`, the
  harness `tests/app/adopt/*` and `tests/app/reachable/mod.rs` already use.
- option round-trip: pure parse, no fixture — blocked on #308 for the population.
- statement round-trip: **not fenceable** (#311).

| `tests/e2e/apply_delete_and_a_synced_removal_leave_the_same_machine_tests.rs` | `Phase::all()` | `apply --delete '<line>'` and "delete the line, then `sync`" leave the same machine: same effect, same ledger rows, same paths under `$HOME` |

Two-door answers today: `Dependents` and `Dotfiles` agree; `Resolution` refuses-to-undo in the
product's words; `Execs` **differs** — the verb removes the line, runs no `@undo=`, leaves
`exec-ran` behind (#312); `Repositories`, `Packages`, `Schedules`, `Firewall` deferred with reasons.

| `tests/config/grammar/statement/a_declaration_carries_back_every_option_it_says_tests.rs` | `ResourceKind::ALL` × `keys_for_kind` | every advertised option is carried back off the parsed model, and the model invents nothing the line did not say |
| `tests/e2e/a_placement_names_only_the_resource_it_declared_tests.rs` | `ResourceKind::ALL` filtered by the registry's own `as_installable` | a placement's commands name the declaration and nothing else |

Option round trip: 39 options asked, 35 carried, 4 filed (#313 firewall `@value`, #314 clone's
`options()`).

Blast radius: `service`, `link`, `setting` declared-only; `dir` outside-the-recorder (its effect
never reaches the executor — measured, and a `--dry-run` really does not create it); `shim`,
`schedule`, `repo`, `firewall`, `dotfiles`, `clone`, `exec`, `generate` have **no backend under
their keyword**, so their act is app-level and this layer cannot reach it.

## Mutants (each fence proven able to go red)

**Sentinel fence** — mutant: `src/backends/link.rs`, the `info!("Link: Creating link …")` placement
gains `remove_dir_all(target_path.parent())` before the symlink (a "clean slate" placement). Red
lines, verbatim:

```text
`link`: a file in a link's destination directory — `…/sentinel-link/dest/sentinel.txt` was
        "dest sentinel\n" and is now "absent"
`link`: a nested directory in a link's destination directory — `…/sentinel-dir/nested.txt` was
        "nested sentinel\n" and is now "absent"
`link`: a symbolic link in the destination, pointing out of the tree — `…/sentinel-link` was
        "link -> …/.sentinel-home-file" and is now "absent"
`dotfiles`: a file in $HOME … was "home sentinel\n" and is now "absent"        (all six)
link      6  3  1  clobbered
dotfiles  6  6  0  clobbered  (it wiped $HOME, which broke its own run)
```

**Teardown fence** — first attempt was the *wrong function*: `undo_one` is only reached by
`apply --delete` (`src/verbs/apply.rs:508,528`), while a `sync` tears down through the loop at
`src/app/apply/extras.rs:332-346` calling `undo_extra`. A mutant in `undo_one` left the fence
green — which is itself a measurement: the fence watches the sync path, not the imperative one.

The mutant that hits the fence: in `undo_extra`'s `K::Service | K::Link | K::Dir | K::Setting` arm,
`if matches!(kind, K::Dir) { return Ok(()); }` — the exact bug the doc comment above that function
says was fixed ("`Ok(())` here reports the undo as done to a caller that then clears the extras
lock").

**Two-door fence** — mutant: `Phase::Dependents` turned into `Ok(())` in `remove_one`
(`src/verbs/apply.rs`), the verb reporting the removal done and undoing nothing. Red line:

```text
Dependents  8  differs  verb exit 0, sync exit 0; only after the verb: ["effect-present:true",
   "ledger:dir:…/dest/fence-dir", "path:dir:dest/fence-dir"]; only after a synced removal:
   ["effect-present:false"]
`Dependents` answered `differs`, and this fence's grid expects ["agrees"]
```

**Option fence** — `Options::insert` made to accept `@jitter` and store it nowhere: `schedule` 8
asked / 7 carried, red line "`@jitter`: the line says `0` and the model carries no `jitter` at
all — accepted by the parser and dropped by it".

**Blast-radius fence** — the systemd `start` row in `init_providers.toml` changed from
`systemctl --no-pager start -- {name}` to `… start --all`: `service` → `unattributable`, red line
"ran work that names nothing in the declaration: systemctl --no-pager start --all".

**The `setting:` teardown row, store-backed** — the fixture builds a five-line store script, the
`[[setting_store]]` row that points at it, and approves it with the program's own `shall lock`. The
row now measures the value, not the record: placed = `org.shall.fence/key=1` is in the store file;
removed = it is not. Mutant: the reset composed and not run in `setting.rs` → `setting` answered
`still-there`, red line quoting the store line and the file.

## Final accounting

| property | fence | mutant |
| --- | --- | --- |
| verbs reachable, in `--help` | pre-existing `help_map_tests` | ✓ `heal` dropped from `COMMAND_MAP` |
| backends declared ⇔ implemented | pre-existing `backends::registry::*` | ✓ `opam` row deleted |
| dry-run ≡ the plan the run acts on | `a_preview_promises…` | ✓ two mutants |
| idempotence per kind | same file | ✓ |
| probe/apply agreement | same file | ✓ |
| leaves everything else alone | `a_sync_leaves_every_foreign…` + `a_placement_names_only…` | ✓ two mutants |
| removal semantics (per kind, per phase, with a real store) | `removing_a_line…` + `apply_delete_and_a_synced…` | ✓ three mutants |
| file → model → file | `a_declaration_carries_back…` covers the parser arrow; the writer arrow is impossible | ✓ one mutant; #311 files the impossible half |
| host kinds placed by name, no blanket selector | `a_host_placement_names_its_declaration_and_no_blanket_selector_tests` | ✓ ufw `allow` row → `--force reset` |

Host blast radius, all eight kinds driven (no `no-driver` rows left):

```text
repo           3  declared-only        sh -c cat /etc/yum.repos.d/*.repo
shim           0  outside-the-recorder a shim is a file, no command
schedule       3  declared-only        systemctl --no-pager --user daemon-reload
exec           1  declared-only        /bin/sh <sandbox>/bin/fence-step.sh
generate       0  not-a-placement      a generator's stdout is declarations
dotfiles       0  outside-the-recorder the tree places links, no command
firewall       2  declared-only        sudo -n ufw status verbose
clone          1  declared-only        git clone --depth 1 https://github.com/... <sandbox>/fence-clone
```

The four doors, and why the first pass called them unreachable: `exec` → `app.execs()` (facet named
`execs`), `generate` → `app.extras().reconcile` (and a generator is **not** a placement),
`dotfiles` → `app.dotfiles().apply(&Held::default())` (`Held` has a `Default`), `clone` →
`app::apply::checkouts::apply` (a free function, not a facet). Two needed the real approval, not a
bypass: `exec` writes the hook-ledger entry `shall lock` writes; `clone`'s address is the subject and
`checkouts::apply` wants the expanded URL.

Mutants for this fence: ufw's `allow` row → `--force reset` (`unattributable`), and the schedule's
`daemon-reload` given `--all` (`blanket-selector`). Both reverted.

## Open (comtai)

#21 option round-trip fence (needs #308) · #22 sentinels (done) · #23 teardown (done) ·
setting's store-backed teardown row · a sentinel row for the mock-layer kinds.
