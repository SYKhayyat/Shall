# Shall #353: deleting the last `firewall:` line closes no port, clears the ledger, and then reports no drift

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** cause confirmed by Claude reading the code (not re-driven); skeptic pass: **CONFIRMED**

- Severity: wrong-result (a declared port is never closed; `check drift` then says the machine matches)
- Repro (non-NixOS host, ufw adapter):
```
./box svc-ufw sh -c '
  mkdir -p $HOME/stubs $HOME/.stub $HOME/cfg
  cp -a /etc $HOME/etc2; rm -f $HOME/etc2/NIXOS
  cat > $HOME/stubs/ufw <<"EOF"
#!/bin/sh
echo "ufw $*" >> $HOME/.stub/log
s=$HOME/.stub/ufw; mkdir -p $s
case "$1" in
  allow) touch $s/$(echo $2 | tr / _) ;;
  delete) rm -f $s/$(echo $3 | tr / _) ;;
  status) echo "Status: active"; echo "Default: deny (incoming), allow (outgoing), disabled (routed)";
          for f in $s/*; do [ -f "$f" ] || continue; b=$(basename $f); echo "${b%_*}/${b#*_}  ALLOW IN  Anywhere"; done ;;
  *) exit 0 ;;
esac
EOF
  cat > $HOME/stubs/sudo <<"EOF"
#!/bin/sh
while [ $# -gt 0 ]; do case "$1" in -n|-v) shift;; --) shift; break;; -*) shift;; *) break;; esac; done
case "$1" in "") exit 0;; *) exec "$@";; esac
EOF
  chmod +x $HOME/stubs/ufw $HOME/stubs/sudo
  export SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl SHALL_CONFIG_DIR=/home/u/cfg SHALL_DATA_DIR=/home/u/data
  $SHALL init >/dev/null; printf "apt\n" > $HOME/cfg/priority
  printf "firewall:22/tcp\nfirewall:80/tcp\n" > $HOME/cfg/modules/res.txt
  printf "use res\n" > $HOME/cfg/profiles/Main
  BW="…(nested bwrap above)…"
  $BW $SHALL sync -y            # places both
  printf "firewall:22/tcp\n"   > $HOME/cfg/modules/res.txt
  $BW $SHALL sync -y            # closes 80 — works: `ufw delete allow 80/tcp`
  printf ""                    > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $BW $SHALL sync -y            # last line removed
  echo LOG; cat $HOME/.stub/log
  echo STATE; ls $HOME/.stub/ufw
  echo LEDGER; cat $HOME/cfg/locks/extras.*.toml
'
```
- Observed:
```
 WARN `firewall:22/tcp` is no longer declared — undoing it.
LOG                      (empty — no ufw command ran)
STATE
22_tcp                   (the port is still open)
LEDGER
schema = 2
records = []             (the row is gone, so nothing will retry)
```
  and `shall check drift` afterwards prints
  `System matches your manifests; nothing to install, no drift, nothing undeclared.` (exit 0).
  `shall apply --delete "firewall:22/tcp"` from a clean state is the same: it removes the line,
  runs no `ufw delete`, and leaves the port open.
- Expected: deleting the last `firewall:` line closes the ports Shall opened, the way deleting one
  of two lines does (that case did run `ufw delete allow 80/tcp`). The spec says the same for every
  resource: `docs/spec/target-state.md:1877-1882` — "`service:`, `setting:`, `shim:`, `schedule:` or
  `repo:` line that leaves the model is torn down", and the firewall section says removing a
  declaration closes the port (N5, `docs/spec/target-state.md:1080-1081` / firewall adapter docs).
- Cause: `src/app/apply/firewall.rs:47` — `if declared.is_empty() { return Ok(()); }` returns before
  any listing or diff, so an empty firewall model closes nothing. Then the teardown path
  (`src/app/apply/extras.rs:658-663`, `K::Firewall => Ok(())`) treats the undo as done and
  `reconcile` saves a ledger with the row dropped. The comment there says "Firewall::apply diffs
  what is in force against what is declared and closes the difference", which is true only when
  `declared` is non-empty.

<details><summary>Skeptic's notes</summary>

- Repro (fresh box): hide the host's `/etc/NIXOS` with a nested bwrap re-binding a copy of
  `/etc` without it (so the ufw adapter is selected, as on a non-NixOS machine); ufw stub
  records allow/delete into `$HOME/.stub/ufw` and answers `status`; `cfg/modules/res.txt` holds
  `firewall:22/tcp` + `firewall:80/tcp`.
  ```
  $SHALL sync -y      # places both
  printf 'firewall:22/tcp\n' > cfg/modules/res.txt; $SHALL sync -y   # closes 80
  printf '' > cfg/modules/res.txt; : > .stub/log; $SHALL sync -y
  cat .stub/log; ls .stub/ufw; cat cfg/locks/extras.*.toml
  $SHALL check drift
  ```
- Output:
  ```
  s3=0
  LOG          (empty — no ufw command issued)
  STATE        22_tcp
  LEDGER       schema = 2 / records = []
  System matches your manifests; nothing to install, no drift, nothing undeclared.
  DRIFT=0
  ```
  The port stays open and the ledger row is dropped, so nothing retries; `check drift` also
  claims the machine matches. The same result occurs for `apply --delete "firewall:22/tcp"`.
- Why: `src/app/apply/firewall.rs:47` returns `Ok(())` when `declared` is empty, before the
  listing/diff that closes undeclared ports; `extras::undo_extra`'s `K::Firewall => Ok(())`
  treats the undo as done and drops the ledger row. The intended behaviour is documented for
  firewall teardown (port closure is a budgeted change, `docs/spec/target-state.md:3111`, and
  the removal of a declared firewall entry closes ports).
- Corrected severity: **wrong-result** (unchanged).

---

</details>

