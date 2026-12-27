# launchd fixture (C41, `#217`)

`LaunchAgents/` and `LaunchDaemons/` are two launchd directories as `adopt` finds them: thirteen
plists and two. One is binary (`com.example.binary.plist`), one is cut off mid-document
(`com.example.truncated.plist`), and `com.example.bare-prolog.plist` has the unquoted XML
declaration Apple ships in `/System/Library/LaunchAgents/com.apple.familycircled.plist`.

| File | What it is |
|---|---|
| `expected-schedules.txt` | the `schedules` file `adopt --user` writes when `LaunchAgents/` is the account's own |
| `expected-left-alone.txt` | the refusals that run puts in the manifest, with the home directory written `~` |
| `expected-reader.txt` | what `schedulers::launchd::read_store` returns for each directory, daemons included |
| `print-mdworker-run.txt` | `launchctl print` for one run of `com.apple.mdworker.shared`: `original` names the job, `path` the plist it came from |
| `print-application-instance.txt` | `launchctl print` for an `application.<bundle>.<n>.<n>` instance: no `original`, and `path` is the program |
| `print-real-job.txt` | `launchctl print` for `com.apple.trustd.agent`: its own plist in `path`, with a nested socket `path` that must not be read as the job's |

The first two are reproduced by the binary, from outside the repository so nothing lands in it:

```bash
F=$PWD/tests/fixtures/launchd; B=$PWD/target/debug/shall; T=$(mktemp -d)
mkdir -p "$T/home/Library" && cp -R "$F/LaunchAgents" "$T/home/Library/" && cd "$T"
export HOME=$T/home SHALL_CONFIG_DIR=$T/cfg SHALL_DATA_DIR=$T/data
"$B" init -y >/dev/null && "$B" adopt --user -y >/dev/null
diff cfg/schedules "$F/expected-schedules.txt"
grep '^#   schedule:launchd' cfg/modules/adopted.txt | sed "s#$T/home#~#g" | diff - "$F/expected-left-alone.txt"
```

It needs a Mac: the binary plist is converted by `plutil`. `LaunchDaemons/` cannot be reached this
way — `adopt` reads the real `/Library/LaunchDaemons` — so `expected-reader.txt` is the one of the
three that only a test calling `read_store` can check, and no such test exists in this checkout.
