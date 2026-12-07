# Two-domain fixture (C41)

One job in the invoking account's domain and one in the system's, for each scheduler whose both
domains the built binary can be handed on a machine that has neither:

| Scheduler | The account's own | The system's |
|---|---|---|
| systemd | `backup.timer` in the user instance, 09:00 | `backup.timer` in the system instance, 03:30 — the same unit name |
| Task Scheduler | `\Backup Nightly`, the invoking account's SID | `\System Sweep`, `S-1-5-18` |
| cron | the account's crontab | — |

`bin/systemctl` and `bin/crontab` answer the queries `adopt` makes; `listing.xml` is those two
tasks out of `../schtasks/listing.xml`, read through that fixture's `schtasks` and `whoami`.

| File | What it is |
|---|---|
| `expected-user.txt` | the three blocks `adopt --user` writes: the system instance and SYSTEM's task are not asked about, and nothing is said of them |
| `expected-all.txt` | the five blocks `adopt` writes: the two system jobs arrive as lines carrying `user =` |

```bash
F=$PWD/tests/fixtures; B=$PWD/target/debug/shall
export PATH="$F/two-domains/bin:$F/schtasks/bin:$PATH" SCHTASKS_FIXTURE_LISTING=$F/two-domains/listing.xml
for run in user all; do
  T=$(mktemp -d); mkdir -p "$T/home"
  ( cd "$T"; export HOME=$T/home SHALL_CONFIG_DIR=$T/cfg SHALL_DATA_DIR=$T/data
    "$B" init -y >/dev/null
    if [ $run = user ]; then "$B" adopt --user -y >/dev/null; else "$B" adopt -y >/dev/null; fi
    awk '/^schedule:(cron-user|schtasks|timer)-/,/^}/' cfg/schedules | diff - "$F/two-domains/expected-$run.txt" )
done
```

The `awk` keeps the blocks this fixture answers for. The run without `--user` also opens the
host's own `/etc/crontab`, `/etc/cron.d`, `/etc/anacrontab`, `/Library/LaunchAgents` and
`/Library/LaunchDaemons`, and whatever those hold is the host's and not the fixture's.

**What it does not reach.** A LaunchDaemon, an `/etc/crontab` line and an anacron job are system
jobs the binary reads only from the real paths, so their half of this is checked at the reader
(`../launchd/expected-reader.txt` has `user=root` and `user=_www`; `../anacron/expected-reader.txt`
is refusals). Neither `systemctl` nor `schtasks` here is the real one.
