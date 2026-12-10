# Shall 0.9.2 — shipped, 2026-12-09

## What is on the wire
- Tag `v0.9.1` → `321c9ba6` on `main` (`077f127e` is the release commit's parent chain tip).
- Release **published, not draft, not prerelease, marked Latest**, 8 assets: seven binaries + `SHA256SUMS`.
- Written release body from the CHANGELOG (CI's generated notes were replaced).
- `v0.9.0` stays a **Draft** on purpose — it is the release that failed on a fresh image.

## What the release contains beyond 0.9.0
- `#293` a fresh image's empty package index no longer costs the line (one refresh per manager, `C64`).
- `#292` `check unmanaged` names all six channels `adopt` would take (`C65`).
- `#215` a shell framework / version manager is declared by policy; `clone:` pins a commit (`C66`).
- `#295` **a line this machine cannot express is a skip with a reason; the run continues and exits 0** (`C67`), and `[sync] skipped` / `--skipped` / `--no-skipped` choose how much of that list prints (`C68`).
- New CI gates: the round trip (`docker/integration/round-trip.sh`, three managers) and the `[sync]` module split.

## Rehearsal — all through the published `install.sh` at `v0.9.1`
| image | install | init | apply/delete | adopt | sync | skips | check config |
|---|---|---|---|---|---|---|---|
| Debian 12 | 0 | 0 | 0 / 0 | 0 (136 lines) | 0 | 1 named | 0 |
| Fedora 42 | 0 | 0 | 0 / 0 | 0 (1 line) | 0 | 1 named | 0 |
| Arch | 0 | 0 | 0 / 0 | 0 (14 lines) | 0 | 1 named | 0 |
| NixOS | — | — | — | — | — | — | (activation VM: every section at the floor) |

`check` and `check drift` exit **2** on a fresh image — that is "differences found", the documented answer, not a failure.

## Found by the rehearsal, fixed before the tag
- `#296`-adjacent: a `schedule:` registration Shall cannot read back ended the **whole** run (exit 3). Now a skip with a reason (`38d6acd5`).
- A Windows-only test fixture wrote a `#!/bin/sh` script that Windows cannot execute (`8d68e2f1`).
- `II.18`: the release heading removed the RC's dated entry while the RC tag existed; the RC entry stays as one paragraph (`077f127e`).
- `#294` closed: the pre-commit hook now formats through `nix shell nixpkgs#rustfmt` when `cargo fmt` is missing.

## Round trip across two machines — proven, 2026-12-09
Machine one (fresh Debian 12, published `install.sh` at `v0.9.1`): `shall init`, `apply apt:hello apt:sl`,
`adopt` (137 lines), `shall git init`, commit, served as a git repo on a host-forwarded port.
Machine two (fresh Debian 12, same release): `hello` and `sl` **absent before**, `git clone` of machine
one's config, `shall sync -y` → **both installed**, second sync `already up to date`, one skip row
(the unreadable cron registration), `check config` clean.

That is the promise of 0.9 proved on two machines rather than asserted on one.

## Since 0.9.1: what this session did
- **0.9.2 covers five fixes**, all found by rehearsing rather than reading (the fourth on this
  machine, not on a VM): the `#296` schedules
  loop, the `#297`/`C69` rule that a manager this machine does not have is a skip, and the
  `repo:` channel following the same rule (found when a Debian config hit Fedora and died on
  `add-apt-repository`), and `adopt`/`check unmanaged` no longer counting lines the manifest
  already carries (`#298`, `S100`), and a renamed copy of the binary no longer running as a shim
  of that name (`S101`), so the published asset can be run as it arrives. Both last two were found
  by using 0.9.2 on this NixOS box. `v0.9.2` was re-cut five times rather than renumbered — the owner's rule: refresh the version, do not make a
  release per change.

- **Both last fixes verified on the published file**, not a local build:
  `./shall-x86_64-unknown-linux-musl --version` → `shall 0.9.2`, then a fresh sandbox:
  `adopt` (*21 declarations*) → `adopt` again (*"Nothing to adopt"*) → `check` (*ok unmanaged*).

- **The `#298` fix verified on the shipped asset**, not just in tests: a fresh sandbox on this
  NixOS box ran `init` → `adopt` (*"Adopted 20 declaration(s)"*) → `adopt` again (*"Nothing to
  adopt"*, 8 rows as *"you already declare it"*, manifest still 12 lines) → `check` (*"ok unmanaged
  everything you chose is managed"*). The first attempt at this test failed CI because it asserted
  the whole machine was clean — the runner's `/etc/crontab` has six entries — which is the same
  "passed only on the machine it was written on" mistake, now recorded in the test's own comment.

- **Dogfooding on NixOS (`0.9.2`, sandbox config, no root):** `init`, `adopt` (20 declarations,
  12 packages + 8 schedules), `plan`, `check`, `sync -n` (5 rows named as unplaceable), `export`
  all worked; `nix:hello` really installed (`Hello, world!`) and was removed. `nixos:hello`
  refused cleanly — `/etc/nixos` is root-owned and there is no TTY for a password. **This machine
  has no `/etc/nixos/configuration.nix`** (dangling symlink; the system is a flake at
  `/home/shaul/config`), so `[nixos] config_dir` is what a flake-only NixOS needs — now documented
  in `examples/preferences.toml` and the README.
- **`#296` closed**: the `schedules` phase hands back per-item skips, so one unreadable registration
  names itself and the loop carries on. Three tests, including the control a blanket skip would fail.
- **NixOS switch VM — PASS**: `scripts/nixos-switch-vm.sh` says *"shall switched a NixOS machine and
  switched it back"*, with `hello` present after the install, a generation created, and gone after
  the removal. That closes the last leg of the four-image rehearsal that had no green run behind it.
- **Cross-distribution rehearsal found a live contradiction, filed as `#297`**: a config adopted on a
  NixOS machine, cloned onto Fedora, names every absent manager correctly and then **exits 1** —
  `Q-C` (2026-08-13) says a declaration that could not be acted on fails the run, `C67` (2026-12-08)
  says a line the machine cannot express is a skip and the run exits 0. Both are deliberate. Not
  changed: `Q-C` is dated and explicit, and reversing it silently would be the worst option.

## The four-image round trip (in progress)
| machine | distro | role | result |
|---|---|---|---|
| A | Debian 12 | declares itself (`v0.9.2`), serves its config | 137 lines, serving |
| B | Debian 12 | clones A's config and syncs | **converged**: `hello` + `sl` installed, second sync `already up to date`, 7 skip rows |
| C | Fedora 42 | same config | **exit 0** after the `repo:` fix: 144 skipped rows (2 absent-manager headings, 1 unplaceable), nothing installed it could not express |
| D | Arch | same config | **exit 0**: same 144 rows, `check config` clean |

The complete shape: one machine's declaration, three machines converging it, two of them on a
different distribution — which is where all three fixes came from.

## Open, with where it stands
- **#296 closed** in `cc6c190d`: the `schedules` phase hands back per-item skips.
- **#291 / #72** the NixOS switch-with-a-network leg and the NixOS image rehearsal — the activation leg is green, the switch is not covered.
- **#268, #260, #167, #166, #124, #73, #44** unchanged.

## Next session's first three things
1. **`#297` needs a ruling** before any code: does a carried config's absent manager fail the run
   (`Q-C`) or skip it (`C67`)? Or is `priority` per-machine rather than carried?
2. If the ruling is "skip": `Reconciled::finish` gains the distinction between *a manager on
   `priority` that cannot be reached* and *a manager this machine does not have*, and the Fedora VM
   becomes the test.
3. Then a **four-image** round trip — one machine declaring, three others converging the same file.

`#297` is now ruled (`C69`) and built: a manager this machine does not have is a skip and the run
exits 0, a manager that is here and did not install still fails, and `check drift` calls both
`ManagerAbsent` and `Unplaceable` not-drift while naming them in the same row — so the two commands
agree in both directions, which is what `Q-C` was for.

## How the machines were run
`/tmp/claude-1000/s/483829724278/scratchpad/debvm/`: `run-release.sh <ref> <name> [base]` runs a fresh overlay of a cloud image with `user-data-release` (install.sh at `<ref>` then the scenario), `run-served.sh <name> [base]` does the same against a binary served on `:8101` (for rehearsing before a release exists). Images: `debian.qcow2`, `imgs/fedora.qcow2`, `imgs/arch.qcow2`.
