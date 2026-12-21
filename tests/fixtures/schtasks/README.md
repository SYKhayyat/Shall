# Task Scheduler fixture (C41, `#217`)

`listing.xml` is what `schtasks /Query /XML ONE` prints, as `adopt` reads it: thirty-four tasks,
the last one cut off mid-document. `whoami.csv` is what `whoami /user /fo csv /nh` prints for the
account most of them run as.

**It was written by hand, on a Mac, from the task schema — it is not a capture.** The element
names and nesting are the schema's. Three things about the real command's output are assumed and
have not been seen here: that each task is preceded by a `<!-- \path -->` comment, that a piped
read arrives one byte per character, and that a task the invoking account may not read is left
out rather than printed as an error. The first has a fallback (`RegistrationInfo`'s `URI`, which
`\Uri Only` exercises); the other two do not.

`bin/schtasks` and `bin/whoami` answer those two queries with the two files, so the built binary
can be run against the fixture on a machine with no Task Scheduler.

| File | What it is |
|---|---|
| `expected-schedules.txt` | the `schedules` file `adopt --user` writes |
| `expected-left-alone.txt` | the refusals that run puts in the manifest |
| `expected-reader.txt` | what `schedulers::schtasks::listing_jobs` returns, for every account and for `--user` |

The first two are reproduced by the binary, from outside the repository so nothing lands in it:

```bash
F=$PWD/tests/fixtures/schtasks; B=$PWD/target/debug/shall; T=$(mktemp -d); cd "$T"
export HOME=$T/home SHALL_CONFIG_DIR=$T/cfg SHALL_DATA_DIR=$T/data PATH="$F/bin:$PATH"
mkdir -p "$HOME" && "$B" init -y >/dev/null && "$B" adopt --user -y >/dev/null
diff cfg/schedules "$F/expected-schedules.txt"
grep '^#   schedule:schtasks' cfg/modules/adopted.txt | diff - "$F/expected-left-alone.txt"
```

`expected-reader.txt` holds more than the binary shows: `adopt --user` never states
`\System Sweep` (it runs as `S-1-5-18`) or refuses `\Everyone` (a `GroupId`). `\Acme\Reports`
and `\Licence`, whose cron fields hold a list, are now adopted too: a schedule is written in
block form where a comma belongs to the value, and the model accepts comma lists. Only a test
calling `listing_jobs` can check that file, and no such test exists in this checkout.

## One armed, one held

`one-disabled.xml` is two tasks out of the listing above: `\Backup Nightly`, and `\Paused`, whose
`Settings` say `<Enabled>false</Enabled>`. The same commands with
`export SCHTASKS_FIXTURE_LISTING=$F/one-disabled.xml` write one line —
`schedule:schtasks-Backup-Nightly-1`, `cron = 30 3 * * *` — and leave `schedule:schtasks-Paused`
alone, by name, because the line adopt writes carries no "held" and would arm it.
