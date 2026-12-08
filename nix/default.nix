# `nix build -f nix` gives `./result/bin/shall`; `nix build -f nix activation-test` boots a NixOS VM
# and drives `nixos-rebuild switch` through it (issue #72). Everything here is `import <nixpkgs>`
# rather than a flake lock, because the rest of this repo's Nix usage (`scripts/nix-validate.sh`)
# reads the channel too and a lock file would be a second answer to "which nixpkgs".
{ nixpkgs ? import <nixpkgs> { } }:

let
  pkgs = nixpkgs;
  shall = pkgs.callPackage ./package.nix { };
in
{
  inherit shall;
  activation-test = pkgs.callPackage ./activation.nix { nixosTest = pkgs.testers.nixosTest; inherit shall; };
  # A booted NixOS machine with a disk and a network, for the switch `activation-test` cannot reach
  # (`scripts/nixos-switch-vm.sh`, #225).
  switch-vm = (import (pkgs.path + "/nixos") { configuration = ./switch-vm.nix; inherit (pkgs) system; }).vm;
}
