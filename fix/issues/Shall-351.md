# Shall #351: `apt` and `dnf` `list --outdated` run the listing binary, not the manager, so updates are never reported

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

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

<details><summary>Skeptic's notes</summary>

- Repro (apt):
  ```
  ./box verify1 sh -c '
    S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
    rm -rf ~/.config ~/.local ~/.stub
    $S init >/dev/null 2>&1
    printf "apt\n" > ~/.config/shall/priority
    printf "apt:jq\n" > ~/.config/shall/modules/starter.txt
    $S sync --yes >/dev/null 2>&1
    cat > ~/stubs/dpkg-query <<EOF
  #!/bin/sh
  echo "dpkg-query \$*" >> ~/.stub/log
  case "\$*" in *list*) echo "dpkg-query: error: unknown option list" >&2; exit 2;; esac
  case "\$*" in *Essential*) echo "no optional jq";; *) echo "installed jq 1.6";; esac
  EOF
    chmod +x ~/stubs/dpkg-query
    : > ~/.stub/log
    $S list --outdated; echo rc=$?
    cat ~/.stub/log
  '
  ```
  Observed:
  ```
  Everything is up to date (for backends that report a latest version).
  rc=0
  dpkg-query -W -f=${db:Status-Status} ${Package} ${Version}\n
  dpkg-query list --upgradable
  ```
  Repro (dnf, stubs rpm/dnf written for this run):
  ```
  rpm -qa --queryformat %{NAME}|%{VERSION}

  rpm check-update -q
  ```
  Output: `Everything is up to date …`, rc=0.
- Expected: `apt list --upgradable` and `dnf check-update -q` — the commands documented in
  `src/backends/registry/system.rs:139` and `:383` and parsed by `src/parsers/apt.rs:146` /
  `src/parsers/dnf.rs:133`. Cause as reported: the probe's `binary: None` falls back to the
  `list_binary` (`src/backends/generic/search.rs:56-59`), so both rows invoke their listing
  program (`dpkg-query`, `rpm`) instead of the manager.
- Corrected severity: wrong-result (updates are never reported on apt or dnf).
- Why: reproduced with a dpkg-query stub that behaves like the real one on the invalid
  option; the command logged is wrong before any parsing happens.

---

</details>

