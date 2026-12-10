#!/usr/bin/env bash
# Boot a NixOS machine built from a **flake** and let `shall apply nixos:hello` rebuild it (#299, C70).
#
# The classic layout is `scripts/nixos-switch-vm.sh`: one `configuration.nix`, and the rebuild is
# `nixos-rebuild switch -I nixos-config=<file>`. A flake is `--flake <dir>#<host>` and no `-I`, and
# until this leg existed that branch of `switch_argv` had only ever been read by a mock.
#
# The pass condition is **which system was built**. The flake's entry point and the file a `-I`
# switch would read are two module files that disagree about the hostname, so the store path the VM
# is running after the switch says which branch rebuilt it. A green transaction over an untouched
# machine — or one that built the configuration the flake does not name — is the failure this leg
# exists to see.
#
#   ./scripts/nixos-flake-vm.sh        # build shall with nix, build the VM, boot it, judge the log
#
# Needs nix and, for a sane runtime, /dev/kvm. The VM fetches from cache.nixos.org.
set -euo pipefail

ROOT="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
WORK="$ROOT/target/nixos-flake-vm"
rm -rf "$WORK"
mkdir -p "$WORK/xchg"

# A CI runner's nix comes with no channel: name nixpkgs here, as nixos-switch-vm.sh does.
if ! nix-instantiate --find-file nixpkgs >/dev/null 2>&1; then
  export NIX_PATH="nixpkgs=${SHALL_NIXOS_NIXPKGS:-https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz}"
  echo "-> no nixpkgs on NIX_PATH; using $NIX_PATH"
fi
echo "-> nix build -f nix shall flake-vm"
nix build -f "$ROOT/nix" shall -o "$WORK/shall"
nix build -f "$ROOT/nix" flake-vm -o "$WORK/vm"
install -m 755 "$WORK/shall/bin/shall" "$WORK/xchg/shall"
# The rebuilt generation has to carry this module's oneshot unit unchanged, or systemd stops the
# script doing the rebuild and `--delete` never runs. Same reason `nixos-switch-vm.sh` copies its
# module; a base that only held the packages would be the failure, not the fix.
cp "$ROOT/nix/flake-vm.nix" "$WORK/xchg/base.nix"

echo "-> booting (the log is $WORK/xchg/run.log)"
(
  cd "$WORK"
  USE_TMPDIR=1 TMPDIR="$WORK" NIX_DISK_IMAGE="$WORK/disk.qcow2" \
    timeout 3000 "$WORK"/vm/bin/run-*-vm >"$WORK/console.log" 2>&1
) || echo "the VM exited non-zero; judging what it logged"

LOG="$WORK/xchg/run.log"
[ -s "$LOG" ] || { echo "FAIL: the scenario wrote no log; the console said:"; tail -n 80 "$WORK/console.log"; exit 1; }
grep '^SWITCH: ' "$LOG" || true

rc=0
# `CLASSIC_SYSTEM` is the specific failure this leg was built to catch: the flake settings were
# present and the rebuild still passed `-I nixos-config=`, so the machine that came back is the one
# the flake does not name.
for want in APPLY_RC=0 SYSTEM_CHANGED FLAKE_SYSTEM HELLO_PRESENT IMPORT_IN_FLAKE_MODULE \
            CLASSIC_FILE_UNTOUCHED DELETE_RC=0 HELLO_GONE DONE; do
  if ! grep -qx "SWITCH: $want" "$LOG"; then
    echo "FAIL: missing 'SWITCH: $want'"
    rc=1
  fi
done
if grep -qx 'SWITCH: CLASSIC_SYSTEM' "$LOG"; then
  echo "FAIL: the rebuild built configuration.nix — the flake branch was not taken"
  rc=1
fi
if [ "$rc" = 0 ]; then
  echo "PASS: shall rebuilt a flake-configured NixOS machine and switched it back"
else
  # On a CI runner the VM's files are gone when the job ends: the reason has to be in the job log.
  echo "---- $LOG"
  cat "$LOG"
  echo "---- last of $WORK/console.log"
  tail -n 80 "$WORK/console.log"
fi
exit "$rc"
