# The flake leg (#299, C70): a NixOS machine whose system is built from a **flake**, so
# `shall apply nixos:hello` has to rebuild it with `--flake <dir>#<host>` and no `-I nixos-config=`.
#
# `switch-vm.nix` next door covers the classic layout — one `configuration.nix`, `-I nixos-config=`.
# Until this file existed, that other branch of `NixosBackendCore::switch_argv` had only ever been
# read by a mock: the argv was asserted, and nothing had run it against a real `nixos-rebuild`.
#
# **The pass condition is which system was built, not that a build happened.** Two module files sit
# side by side and disagree about exactly one option:
#
#   flake-module.nix       hostName = "shall-flake"     ← named by the flake's module list
#   configuration.nix      hostName = "shall-classic"   ← what `-I nixos-config=` would read
#
# so `/run/current-system` after the switch is either `…-nixos-system-shall-flake-…` (the flake
# branch ran) or `…-nixos-system-shall-classic-…` (the old argv did). An outcome, not an argv.
# Hostnames live in those two generated files and not here, because a module that named one would
# be the same option defined twice once the flake imports it.
#
# **The rebuilt machine is this same module.** `scripts/nixos-flake-vm.sh` copies this file into the
# share as `base.nix`, and the scenario copies it to `/etc/nixos/base.nix`, where both entry
# points import it. A rebuilt system without this file's oneshot unit would make systemd stop the
# very script doing the rebuild, so the `--delete` and the poweroff would never run — the failure
# `switch-vm.nix` records for the classic leg, one layout over.
#
# **Both new keys are exercised at once**: the flake entry point is `flake-module.nix`, so the one
# `imports` line has to land there — `[nixos] import_into = "flake-module.nix"` — while
# `[nixos] flake = "shall-flake"` changes the rebuild. On the classic layout both default.
#
# **Nothing here may name a path outside this file**, for the reason `switch-vm.nix` gives: the
# scenario copies the files into `/etc/nixos` and the rebuild re-reads that copy.
{ modulesPath, pkgs, config, ... }:
let
  shall = "/root/shall --config-dir /root/cfg --data-dir /root/data";

  # `path:${pkgs.path}` rather than a channel: the VM has a network, but a flake input that has to
  # be fetched makes this leg depend on cache.nixos.org answering at that moment. A `path:` input
  # is offline by construction and pins exactly the nixpkgs this VM was built from.
  flake_nix = ''
    {
      inputs.nixpkgs.url = "path:${pkgs.path}";

      outputs = { self, nixpkgs }: {
        nixosConfigurations.shall-flake = nixpkgs.lib.nixosSystem {
          system = "${pkgs.system}";
          modules = [ ./flake-module.nix ];
        };
      };
    }
  '';

  scenario = pkgs.writeShellScript "shall-flake-switch" ''
    exec > /tmp/xchg/run.log 2>&1
    set -x
    for i in $(seq 60); do curl -sfI https://cache.nixos.org >/dev/null && break; sleep 2; done
    install -m 755 /tmp/xchg/shall /root/shall
    cp /tmp/xchg/base.nix /etc/nixos/base.nix
    cp /etc/shall-flake-test/flake.nix /etc/nixos/flake.nix
    # The flake's entry point. Shall inserts exactly one `imports` path into this file.
    cat > /etc/nixos/flake-module.nix <<'FLAKE'
    { ... }: {
      imports = [ ./base.nix ];
      networking.hostName = "shall-flake";
    }
    FLAKE
    # What a `-I nixos-config=` switch would have built instead, so the marker below can tell them
    # apart. Nothing in the flake names this file.
    cat > /etc/nixos/configuration.nix <<'CLASSIC'
    { ... }: {
      imports = [ ./base.nix ];
      networking.hostName = "shall-classic";
    }
    CLASSIC

    ${shall} init --force
    cat > /root/cfg/preferences.toml <<'EOF'
    [nixos]
    manage_imports = true
    import_into = "flake-module.nix"
    flake = "shall-flake"
    EOF

    before=$(readlink /run/current-system)
    echo "SWITCH: BEFORE=$before"

    ${shall} apply nixos:hello -y; echo "SWITCH: APPLY_RC=$?"
    after=$(readlink /run/current-system)
    echo "SWITCH: AFTER=$after"
    [ "$after" != "$before" ] && echo "SWITCH: SYSTEM_CHANGED" || echo "SWITCH: SYSTEM_UNCHANGED"

    # Which layout rebuilt this machine, read off the store path it is now running.
    # The version and the `dirty` tag follow the host name, so the glob has to allow them —
    # `…-nixos-system-shall-flake-26.05.19700101.dirty` is the host the flake names.
    case "$after" in
      *-nixos-system-shall-flake-*)   echo "SWITCH: FLAKE_SYSTEM" ;;
      *-nixos-system-shall-classic-*) echo "SWITCH: CLASSIC_SYSTEM" ;;
      *)                              echo "SWITCH: OTHER_SYSTEM" ;;
    esac
    test -x /run/current-system/sw/bin/hello && echo "SWITCH: HELLO_PRESENT" || echo "SWITCH: HELLO_ABSENT"
    # The import went into the file it was told to: the classic entry point never mentions it.
    grep -q 'shall-packages.nix' /etc/nixos/flake-module.nix \
      && echo "SWITCH: IMPORT_IN_FLAKE_MODULE" || echo "SWITCH: IMPORT_MISSING"
    grep -q 'shall-packages.nix' /etc/nixos/configuration.nix \
      && echo "SWITCH: IMPORT_IN_CLASSIC_FILE" || echo "SWITCH: CLASSIC_FILE_UNTOUCHED"

    ${shall} apply nixos:hello --delete -y; echo "SWITCH: DELETE_RC=$?"
    test -x /run/current-system/sw/bin/hello && echo "SWITCH: HELLO_STILL_PRESENT" || echo "SWITCH: HELLO_GONE"

    echo "SWITCH: DONE"
    sync
    systemctl poweroff
  '';
in
{
  imports = [ "${modulesPath}/virtualisation/qemu-vm.nix" ];
  boot.loader.grub.enable = false;
  system.stateVersion = "26.05";
  virtualisation = {
    memorySize = 4096; cores = 4; graphics = false; diskSize = 8192;
    useNixStoreImage = true;
    writableStore = true;
  };
  documentation.enable = false;

  # `--flake` is a nix-command, so the machine must enable the experimental features the switch
  # needs. In `nix.settings` rather than in the scenario's environment, because `nixos-rebuild`
  # reads them from the nix configuration file, and Shall passes no extra flags.
  nix.settings.experimental-features = [ "nix-command" "flakes" ];
  nix.nixPath = [ "nixpkgs=${pkgs.path}" ];

  systemd.services.shall-flake-switch = {
    wantedBy = [ "multi-user.target" ];
    after = [ "network-online.target" ];
    wants = [ "network-online.target" ];
    restartIfChanged = false;
    stopIfChanged = false;
    path = with pkgs; [ coreutils curl config.system.build.nixos-rebuild config.nix.package git util-linux systemd ];
    serviceConfig = { Type = "oneshot"; StandardOutput = "journal+console"; };
    script = "${scenario}";
  };

  # Written beside the script rather than inside it, so the quoting of a Nix expression does not
  # have to survive two levels of shell.
  environment.etc."shall-flake-test/flake.nix".text = flake_nix;
}
