# The switch leg (#225, #72): a NixOS machine that boots the ordinary way, with its own writable
# disk and a network, so `nixos-rebuild switch` can fetch what it needs and install a generation.
#
# **Why not `activation.nix`.** That is a `nixosTest`: it shares the host's store and has no
# network, so a rebuild finishes only when every input is already in that store, and it never
# reached a switch (`activation.nix` records the measurement). This is a `build-vm` machine instead,
# driven by a oneshot unit rather than a test driver, and the switch it runs replaces the very
# system that is running: no driver connection to lose.
#
# **Nothing here may name a path outside this file**, for the reason `vm-machine.nix` gives: the
# scenario copies this file to `/etc/nixos/base.nix` and the rebuild re-reads that copy. `shall` and
# the copy arrive through the `xchg` share `scripts/nixos-switch-vm.sh` fills.
#
# The scenario prints `SWITCH: <marker>` lines into `/tmp/xchg/run.log`; the script reads them.
{ modulesPath, pkgs, config, ... }:
let
  shall = "/root/shall --config-dir /root/cfg --data-dir /root/data";
  scenario = pkgs.writeShellScript "shall-switch" ''
    exec > /tmp/xchg/run.log 2>&1
    set -x
    for i in $(seq 60); do curl -sfI https://cache.nixos.org >/dev/null && break; sleep 2; done
    install -m 755 /tmp/xchg/shall /root/shall
    cp /tmp/xchg/base.nix /etc/nixos/base.nix
    printf '%s\n' '{ ... }: { imports = [ ./base.nix ]; }' > /etc/nixos/configuration.nix
    ${shall} init --force
    printf '[nixos]\nmanage_imports = true\n' > /root/cfg/preferences.toml
    before=$(readlink /run/current-system)

    ${shall} apply nixos:hello -y; echo "SWITCH: APPLY_RC=$?"
    after=$(readlink /run/current-system)
    [ "$after" != "$before" ] && echo "SWITCH: SYSTEM_CHANGED" || echo "SWITCH: SYSTEM_UNCHANGED"
    ls /nix/var/nix/profiles/system-1-link >/dev/null && echo "SWITCH: GENERATION_1"
    test -x /run/current-system/sw/bin/hello && echo "SWITCH: HELLO_PRESENT" || echo "SWITCH: HELLO_ABSENT"
    ${shall} list | grep -q hello && echo "SWITCH: LIST_HAS_HELLO" || echo "SWITCH: LIST_MISSING_HELLO"

    ${shall} apply nixos:hello --delete -y; echo "SWITCH: DELETE_RC=$?"
    ls /nix/var/nix/profiles/system-2-link >/dev/null && echo "SWITCH: GENERATION_2"
    test -x /run/current-system/sw/bin/hello && echo "SWITCH: HELLO_STILL_PRESENT" || echo "SWITCH: HELLO_GONE"

    # #291: an activation that fails after the profile moved must leave the profile generation
    # where the run started, with the generated files restored alongside it.
    profile_before=$(readlink /nix/var/nix/profiles/system)
    touch /run/shall-fail-switch
    ${shall} apply nixos:hello -y; echo "SWITCH: FAILED_APPLY_RC=$?"
    profile_after=$(readlink /nix/var/nix/profiles/system)
    [ "$profile_after" = "$profile_before" ] && echo "SWITCH: PROFILE_ROLLED_BACK" || echo "SWITCH: PROFILE_MOVED"
    test -x /run/current-system/sw/bin/hello && echo "SWITCH: HELLO_PRESENT_AFTER_FAILURE" || echo "SWITCH: HELLO_GONE_AFTER_FAILURE"
    ! grep -q hello /etc/nixos/shall-packages.nix && echo "SWITCH: FILE_ROLLED_BACK" || echo "SWITCH: FILE_NOT_ROLLED_BACK"
    rm -f /run/shall-fail-switch

    echo "SWITCH: DONE"
    sync
    systemctl poweroff
  '';
in
{
  imports = [ "${modulesPath}/virtualisation/qemu-vm.nix" ];
  # qemu-vm boots the kernel directly; a grub install onto the virtio disk can only fail, and a
  # failed bootloader install fails the switch for a reason that says nothing about Shall.
  boot.loader.grub.enable = false;
  system.stateVersion = "26.05";
  networking.hostName = "shall-switch";
  virtualisation = {
    memorySize = 4096; cores = 4; graphics = false; diskSize = 8192;
    # The store on its own disk rather than the host's over 9p: evaluating nixpkgs inside the VM
    # opens enough of it at once that, on a CI runner, the share answered "Too many open files in
    # system" and the switch failed for a reason that says nothing about Shall.
    useNixStoreImage = true;
    writableStore = true;
  };
  documentation.enable = false;
  nix.nixPath = [ "nixpkgs=${pkgs.path}" ];
  # An activation script that fails on purpose while the marker exists, so the scenario can make
  # a real `nixos-rebuild switch` fail AFTER it moved the system profile generation (#291).
  system.activationScripts.shallFailSwitch = {
    deps = [];
    text = ''
      if [ -e /run/shall-fail-switch ]; then
        echo "SWITCH: ACTIVATION_REFUSED_ON_PURPOSE" >&2
        exit 1
      fi
    '';
  };
  systemd.services.shall-switch = {
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    # The scenario's own switch must not restart the unit that is running it.
    restartIfChanged = false;
    stopIfChanged = false;
    path = with pkgs; [ coreutils curl config.system.build.nixos-rebuild config.nix.package git util-linux systemd ];
    environment.NIX_PATH = "nixpkgs=${pkgs.path}:nixos-config=/etc/nixos/configuration.nix";
    serviceConfig = { Type = "oneshot"; StandardOutput = "journal+console"; };
    script = "${scenario}";
  };
}
