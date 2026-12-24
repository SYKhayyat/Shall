# Shall #352: traced) — `firewalld` default-policy command passes `allow`/`deny` to `--set-target`, which accepts only `ACCEPT`/`DROP`/`REJECT`/`default`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result (UNREPRODUCED
**Checked:** skeptic pass: **CONFIRMED (traced, not driven in this sandbox)**; **never reproduced**, traced in code only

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

<details><summary>Skeptic's notes</summary>

- Repro: could not be driven here because the sandbox inherits `/etc/NIXOS` from the host, so
  the NixOS backend claims every `firewall:` line before the firewall adapter runs (verified:
  `owns_extras` asks `registry.get("nixos").is_available()`, `src/backends/nixos.rs:1015-1017`
  = `Path::new("/etc/NIXOS").exists()`). The sandbox binds `/etc` read-only, so the marker
  cannot be removed to reach `Firewall::apply`.
- Traced, from source:
  - `firewall:default/incoming @value=deny` is legal: `docs/spec/target-state.md:354` says
    `value` on `firewall:default/…` is `allow` or `deny`.
  - `src/app/apply/firewall.rs:223` takes `opts.one("value").unwrap_or("deny")` unchanged and
    `:226` calls `adapter.default_command(Direction::Incoming, policy)`.
  - `src/backends/firewall.rs:79-88` fills `default_in` with `{policy}`: the shipped row
    `src/backends/firewall_adapters.toml:41` is
    `["firewall-cmd", "--permanent", "--set-target={policy}"]`, so the argv is
    `firewall-cmd --permanent --set-target=deny`.
  - firewalld's `--set-target` takes a zone target (`default`, `ACCEPT`, `DROP`, `REJECT`),
    not `deny`/`allow`, so the command fails on a Fedora machine.
- No test covers the default-policy command for firewalld
  (`tests/backends/firewall/one_declaration_becomes_each_firewalls_own_command.rs` only checks
  the allow command).
- Corrected severity: wrong-result (kept). Note the report labelled it UNREPRODUCED; this
  verification confirms the trace and that nothing in the code translates the words.
- Why: the trace holds line by line; the only reason it cannot be executed here is the
  host's `/etc/NIXOS`, not a stub or an unrealistic argument.

---

</details>

