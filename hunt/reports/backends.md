# backends — bug hunt report

Area: `Shall/src/backends/` command lines (install/remove/upgrade/list/query), driven with stubs
and read from the stub log. No source modified.

---

### wrong-result — `apt` and `dnf` `list --outdated` run the listing binary, not the manager, so updates are never reported

- Repro (apt):
  ```
  # machine run/bk-apt; stubs/ holds dpkg-query, apt, apt-cache, apt-mark; apt in priority
  printf 'apt:jq\n' > run/bk-apt/home/.config/shall/modules/tools.txt
  # stub: dpkg-query answers the -W listing with "installed jq 1.6", and answers the
  #        outdated probe the way real dpkg-query does (unknown option, exit 2):
  #        dpkg-query list --upgradable -> "dpkg-query: error: unknown option list" (exit 2)
  ./box bk-apt /hunt/bin/shall/shall-x86_64-unknown-linux-musl list --outdated
  cat run/bk-apt/home/.stub/log
  ```
  Observed:
  ```
  Everything is up to date (for backends that report a latest version).
  ---
  dpkg-query -W -f=${db:Status-Status} ${Package} ${Version}\n
  dpkg-query list --upgradable
  ```
  `apt list --upgradable` is never run; `apt-cache` is never called either (the probe returns
  an empty-but-successful answer and the fallback is skipped).
- Repro (dnf):
  ```
  # machine run/bk-dnf; stubs/ holds dnf and rpm; dnf in priority
  printf 'dnf:jq\n' > run/bk-dnf/home/.config/shall/modules/tools.txt
  # stub: rpm answers "-qa" with "jq|1.6" and answers "check-update" like rpm does
  #       ("rpm: unknown option check-update", exit 1)
  ./box bk-dnf /hunt/bin/shall/shall-x86_64-unknown-linux-musl list --outdated
  cat run/bk-dnf/home/.stub/log
  ```
  Observed:
  ```
  Everything is up to date (for backends that report a latest version).
  ---
  rpm -qa --queryformat %{NAME}|%{VERSION}

  rpm check-update -q
  ```
  `dnf check-update -q` is never run. On a real machine both probes exit nonzero with a usage
  message on stderr; `run_output_maybe_silent` returns that (non-empty stderr, exit non-zero
  counts as having said something), the parser reads no packages, and a two-line/empty answer is
  accepted as "nothing is outdated" — so `shall list --outdated` reports everything current.
- Expected: `apt list --upgradable` for apt and `dnf check-update -q` for dnf. That is what
  both rows say in their own comments — `src/backends/registry/system.rs:139`
  ("`apt list --upgradable` also warns about an unstable CLI on stderr") and
  `src/backends/registry/system.rs:383` ("`dnf check-update -q` exits **100** when it finds
  something") — and what the outdated parsers (`src/parsers/apt.rs:146`,
  `src/parsers/dnf.rs:133`) and the `Q44` comment in `src/core/manager.rs:468` document.
- Cause: `GenericSearchable::outdated_all` resolves a probe with `binary: None` to
  `self.core.config.list_binary` before `self.core.binary()`
  (`src/backends/generic/search.rs:56-59`), and both rows leave `binary` unset while setting
  `list_binary` to a different program: apt has `list_binary: Some("dpkg-query")` with
  `outdated: OutdatedProbe { binary: None, args: ["list","--upgradable"], … }`
  (`src/backends/registry/system.rs:140-145`), dnf has `list_binary: Some("rpm")` with
  `cfg.outdated = OutdatedProbe { binary: None, args: ["check-update","-q"], … }`
  (`src/backends/registry/system.rs:386-390`). Either the probe fallback order or the two rows
  are wrong; every other manager with an outdated verb (pacman, apk, zypper, gem, pip, winget,
  scoop, choco, npm, pnpm, composer) has no separate `list_binary`, so they are unaffected.

### wrong-result (UNREPRODUCED — traced) — `firewalld` default-policy command passes `allow`/`deny` to `--set-target`, which accepts only `ACCEPT`/`DROP`/`REJECT`/`default`

- Repro (not drivable in this sandbox: the box's host `/etc/NIXOS` makes the NixOS backend claim
  every `firewall:` line, so the firewalld adapter is never reached; confirmed by
  `run/bk-fw/home/etc-nixos/shall-packages.nix` being written instead):
  ```
  # on Fedora with firewalld, a module line:
  firewall:default/incoming@value=deny
  ```
- Observed (from the row and caller, by reading):
  `firewall-cmd --permanent --set-target=deny` (and `…--set-target=allow` for `@value=allow`).
  `firewalld`'s `--set-target` takes a zone target — `default`, `ACCEPT`, `DROP`, `REJECT` — so
  `allow`/`deny` are rejected by the tool (`Error: INVALID_TARGET`). The declaration's two
  documented values (`value`: "`allow` or `deny`", `docs/spec/target-state.md:354`) are passed
  straight through with no translation.
- Expected: the policy mapped to firewalld's vocabulary (`allow`→`ACCEPT`, `deny`→`DROP`) before
  filling `{policy}`; every other adapter takes the declaration's words as-is (ufw's
  `--set-target`-equivalent is `ufw default deny incoming`, which does use `deny`), but
  firewalld's target words differ.
- Cause: `src/backends/firewall_adapters.toml:41`
  (`default_in = ["firewall-cmd", "--permanent", "--set-target={policy}"]`) filled with the raw
  option value from `src/app/apply/firewall.rs:145` and `:223`
  (`let policy = opts.one("value").unwrap_or("deny");`).

---

## Checked and fine

- Generic `--` terminator plumbing (`src/core/argv.rs`): all shipped backend binaries checked
  against the `TERMINATORS` table; every default-false manager (`slackpkg`, `asdf`, `spack`,
  `gem`, `nimble`, `scoop`, `mas`, `code`, `gsettings`, `sc`, `update-rc.d`, `service`, `stack`)
  matches its evidence, and omitted bins (`moss`, `defaults`, `reg`, `ufw`, `firewall-cmd`,
  `zfs`/`lvm`, `btrfs`) default to no `--` (safe direction). Names via `push_names` in all
  generic install/remove/purge/search/enumerate/depends/upgrade paths.
- Export of hand-built argv (`shall export --format bash --from-declaration`) for ~40 backends:
  install commands all correct for their managers (`npm install -g -- name`,
  `pnpm add -g -- name`, `cargo install -- name`, `pip install -- name`,
  `conda install -n base -y -- name`, `dotnet tool install --global -- name`,
  `emerge --ask=n --quiet -- name`, `zypper install -y -- name`, `apk add -- name`,
  `xbps-install -Sy -- name`, `pacman -S --noconfirm --needed -- name`, etc.), and the presence
  guards read the same listing command the backend itself uses.
- Version pin templates (`composer name:ver`, `opam name.ver`, `pixi name=ver`, `spack name@ver`,
  `pub`/`luarocks`/`mix` trailing bare version, `gem -v`, `cargo --version` before `--`,
  `dotnet`/`winget`/`choco --version` trailing, `apt`/`apk`/`zypper` `name=ver`, `dnf name-ver`,
  `pip`/`pipx`/`uv` `name==ver`, `conda name=ver`, `npm`/`yarn`/`pnpm`/`bun name@ver`) — all
  syntactically valid for their manager; `emits_trailing_option`/`is_one_per_command` handling
  correct.
- Remove verbs and non-interactive flags: apt/dnf/zypper/eopkg `-y`, pacman/apk/xbps
  `--noconfirm`/flags, `emerge --ask=n`, `mix archive.uninstall --force`, `slackpkg
  -default_answer=y`, flatpak `-y --noninteractive`, choco `-y`, pip `uninstall -y`, conda
  `remove -y`, `winget uninstall --silent`, etc.
- List/query commands: apt's `dpkg-query -W -f=${db:Status-Status}…` + `apt-mark showmanual` +
  `dpkg-query -W -f=${Essential}…`; dnf's `rpm -qa --queryformat` + `dnf repoquery
  --userinstalled`; pacman `-Q`/`-Qe`/`-Qmq`/`-Qdtq`; xbps `xbps-query -l`/`-m`/`-O`;
  apk `info -v` + `/etc/apk/world`; emerge `qlist -I`; brew `list --versions`/`leaves`/`info
  --json=v1`; gem `list --local`; pip `list --format=json`; pipx/uv/pub/npm/pnpm/yarn/dotnet/
  conda/krew/guix/spack/mise/emacs/vscode/psresource list commands — all valid.
- Metadata probes: `npm prefix -g`, `pnpm root -g`, `pnpm bin -g`, `yarn global dir`,
  `yarn global bin`, `pipx environment --value PIPX_HOME`, `uv tool dir`; `brew deps`,
  `apt-cache depends`, `dnf repoquery --requires`, `xbps-query -x`.
- Upgrade verbs: `apt dist-upgrade -y`, `dnf upgrade -y`, `pacman -Syu --noconfirm`,
  `zypper update -y`, `xbps-install -Suy`, `apk upgrade`, `emerge … @world`,
  `guix upgrade`, `pipx upgrade-all`, `uv tool upgrade --all`, `composer global update`,
  `opam upgrade -y`, `pixi global update`, `conda update … --all`, `dotnet tool update --global
  --all`, `brew upgrade`, `flatpak update`, `snap refresh`, `nix profile upgrade --all`,
  `mas upgrade`, `scoop update *`, `choco upgrade all -y`, `winget upgrade --all --silent`,
  `mise upgrade`, and the `upgrade_reinstall_args` path for npm/pnpm/yarn/cargo/pub.
- Repo add/remove/list rows: apt `add-apt-repository -y <url>` / `--remove -y <name>`,
  dnf `config-manager --add-repo` + `rm -f /etc/yum.repos.d/<name>.repo`,
  apk's `sh -c` grep/append and file removal, pacman's drop-in scripts, zypper
  `addrepo`/`removerepo`/`repos --uri`, gem `sources -a/-r`, winget/scoop/choco source verbs.
- Outdated probes for pacman (`-Qu` + `silence_is_none`), apk (`version -l '<'`), zypper
  (`--non-interactive list-updates`), gem (`outdated`), pip (`list --outdated --format=json`),
  npm/pnpm (`outdated -g --json`), composer (`global outdated --format=json`), brew
  (`outdated --json=v2`), winget/scoop/choco — command and exit-code handling correct.
- Hand-written backends: snap install/refresh/remove, flatpak install/uninstall/update, nix
  profile install/remove/upgrade, go install/`version -m`/binary removal, mise
  use/uninstall/upgrade/prune, vscode `code --install-extension`/`--uninstall-extension`/
  `--list-extensions`, emacs batch Lisp install/remove/list, service init providers (systemd,
  OpenRC, sysvinit, launchd, sc), setting stores, firewall ufw/defender rows, storage
  (zfs/lvm/btrfs), psresource cmdlets, system package handoff (`dpkg -i`, `rpm -U
  --replacepkgs`, `dpkg-deb -f`, `rpm -qp --queryformat`) — all valid command shapes.
- `sudo` (needs_root) wiring: system managers and flatpak/system, nixos writes, service,
  firewall run escalated; language managers, nix user profile, go, mise, brew, pipx, uv,
  vscode, emacs, psresource do not. No mismatch found.
