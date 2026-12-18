#!/usr/bin/env bash
# Boot a NixOS machine and let `shall apply nixos:hello` switch it, then take it back (#225, #72).
#
# The pass condition is the machine, not the exit code: each `apply` must exit 0 *and* the running
# system must have moved, a generation must exist, and `hello` must be on the system PATH after the
# install and gone after the removal. A green transaction over an untouched machine is the failure
# this leg exists to see.
#
#   ./scripts/nixos-switch-vm.sh        # build shall with nix, build the VM, boot it, judge the log
#
# Needs nix and, for a sane runtime, /dev/kvm. The VM fetches from cache.nixos.org.
set -euo pipefail

ROOT="$(CDPATH='' cd -- "$(dirname -- "$0")/.." && pwd)"
WORK="$ROOT/target/nixos-switch-vm"
rm -rf "$WORK"
mkdir -p "$WORK/xchg"

# A CI runner's nix comes with no channel: name nixpkgs here, as nixos-activation.sh does.
if ! nix-instantiate --find-file nixpkgs >/dev/null 2>&1; then
  export NIX_PATH="nixpkgs=${SHALL_NIXOS_NIXPKGS:-https://channels.nixos.org/nixos-unstable/nixexprs.tar.xz}"
  echo "-> no nixpkgs on NIX_PATH; using $NIX_PATH"
fi
echo "-> nix build -f nix shall switch-vm"
nix build -f "$ROOT/nix" shall -o "$WORK/shall"
nix build -f "$ROOT/nix" switch-vm -o "$WORK/vm"
install -m 755 "$WORK/shall/bin/shall" "$WORK/xchg/shall"
cp "$ROOT/nix/switch-vm.nix" "$WORK/xchg/base.nix"

echo "-> booting (the log is $WORK/xchg/run.log)"
(
  cd "$WORK"
  USE_TMPDIR=1 TMPDIR="$WORK" NIX_DISK_IMAGE="$WORK/disk.qcow2" \
    timeout 3000 "$WORK"/vm/bin/run-*-vm >"$WORK/console.log" 2>&1
) || echo "the VM exited non-zero; judging what it logged"

LOG="$WORK/xchg/run.log"
[ -s "$LOG" ] || { echo "FAIL: the scenario wrote no log; the console said:"; tail -n 80 "$WORK/console.log"; exit 1; }
grep '^SWITCH: ' "$LOG" || true

FLOOR="$ROOT/scripts/nixos-switch-floor.txt"
rc=0
while IFS= read -r want || [ -n "$want" ]; do
  case "$want" in ''|'#'*) continue ;; esac
  if ! grep -qx "SWITCH: $want" "$LOG"; then
    echo "FAIL: missing 'SWITCH: $want'"
    rc=1
  fi
done < "$FLOOR"
if [ "$rc" = 0 ]; then
  echo "PASS: shall switched a NixOS machine and switched it back"
else
  # On a CI runner the VM's files are gone when the job ends: the reason has to be in the job log.
  echo "---- $LOG"
  cat "$LOG"
  echo "---- last of $WORK/console.log"
  tail -n 80 "$WORK/console.log"
fi
exit "$rc"
