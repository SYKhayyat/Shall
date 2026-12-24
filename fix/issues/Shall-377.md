# Shall #377: a profile whose name has an extension (`Work.txt`, as `examples/profiles/` ships) is listed as existing and then refused as "no profile named `Work.txt`"

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

- Repro:
  ```
  shall init
  cp examples/profiles/* ~/.config/shall/profiles/    # Search.txt, Work.txt
  shall activate Work.txt
  shall check config
  ```
- Observed:
  ```
  shall-failure-class: permanent
  Error: Configuration error: <argument>: no profile named `Work.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
  ```
  `check config` names the file as a broken profile even while listing it as available:
  ```
    /home/u/.config/shall/profiles: no profile named `Search.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
    /home/u/.config/shall/profiles: no profile named `Work.txt`
    Profiles on this machine: Main, Search.txt, Work.txt.
  ```
- Expected: `Work.txt` is loadable. `examples/profiles/Work.txt:3` states the rule: "A profile's NAME is its filename, extension and all — `active` holds `Work.txt`, not `Work`." `docs/spec/target-state.md:1239` cites `profiles/Work.txt:3`. The message contradicts itself by listing the name it just refused.
- Cause: `src/model/layout.rs:232` `profile_file()` allows only `c.is_alphanumeric() || '_' || '-'`; `.` fails the check, so any profile with an extension maps to the sentinel `"\u{0}invalid-profile"` and reads as missing, while `ProfileLoader::available()` (`src/model/profiles.rs:98`) reads every file name verbatim and lists it.

