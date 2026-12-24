# Shall #354: a `firewall:default/incoming` policy is never reverted when its line is removed

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Severity: wrong-result (default-deny stays in force after the declaration is deleted, and the ledger forgets it)
- Repro: same `svc-ufw` box as above, with
```
printf "firewall:22/tcp\nfirewall:default/incoming @value=deny\n" > $HOME/cfg/modules/res.txt
$BW $SHALL sync -y     # runs `ufw default deny incoming`
printf "firewall:22/tcp\n" > $HOME/cfg/modules/res.txt
: > $HOME/.stub/log
$BW $SHALL sync -y
cat $HOME/.stub/log     # only `ufw status verbose` — no `ufw default ...`
```
- Observed: `WARN firewall:default/incoming is no longer declared — undoing it.` and the log shows
  only `ufw status verbose`; `ufw default` is not called, while the ledger row is cleared. (If the
  last line was a policy line only, the first bug's early return applies too.)
- Expected: the default policy Shall set (`ufw default deny incoming`) is undone when the line goes
  away, like every other resource.
- Cause: `src/app/apply/firewall.rs:223-264` only ever loops over `declared` `Rule::Default`
  entries to set the policy; there is no removal branch for a default declaration, and
  `extras::undo_extra`'s `K::Firewall` arm returns `Ok(())` trusting `Firewall::apply` to have done
  it.

<details><summary>Skeptic's notes</summary>

- Repro (same non-NixOS ufw box):
  ```
  printf 'firewall:22/tcp\nfirewall:default/incoming @value=deny\n' > cfg/modules/res.txt
  $SHALL sync -y           # runs ufw default deny incoming
  printf 'firewall:22/tcp\n' > cfg/modules/res.txt
  : > .stub/log; $SHALL sync -y; cat .stub/log; cat cfg/locks/extras.*.toml
  ```
- Output:
  ```
   WARN `firewall:default/incoming` is no longer declared — undoing it.
  LOG
  ufw status verbose
  LEDGER
  schema = 2
  [[records]] kind = "firewall" subject = "22/tcp"
  ```
  No `ufw default ...` command ran, the policy is left denied, and the ledger row is gone.
- Why: `src/app/apply/firewall.rs:244-268` only iterates over remaining declared `Rule::Default`
  entries; there is no removal branch for a default policy, and `extras::undo_extra`'s
  `K::Firewall` arm assumes `Firewall::apply` handled it.
- Corrected severity: **wrong-result** (unchanged).

---

</details>

