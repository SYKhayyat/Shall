# Shall #358: `sync` adds/refreshes a repository and still prints `already up to date`

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** skeptic pass: **CONFIRMED**

- Severity: misleading (a real change happened; the summary says nothing did)
- Repro:
```
./box svc-repo2 sh -c '
  …(apt + add-apt-repository + sh stubs; sh stub feeds `$HOME/.stub/sources` so the
    apt listing is readable and empty)…
  : > $HOME/.stub/sources
  rm -f $HOME/cfg/locks/extras.*.toml
  printf "repo:apt:ppa:foo/bar\n" > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $SHALL sync -y
  cat $HOME/.stub/log
  cat $HOME/.stub/sources
'
```
- Observed:
```
 WARN Repo: apt index refresh failed: `apt` failed (exit 1): stub: no idea how to be apt — a package from a new repo may not be found yet.
already up to date
```
  and the log holds `add-apt-repository -y ppa:foo/bar` + `apt update`, and `.stub/sources`
  gained the repo. The same state asked of `shall check drift` says
  `+ declared and not in effect — sync would place (1): repo:apt:ppa:foo/bar`,
  and `shall plan --dry-run` says `1 resource(s) to place`.
- Expected: a run that ran `add-apt-repository` does not report `already up to date` — that
  sentence is the claim `Reconciled::placed_resources`/`applied` is supposed to carry (the same
  claim N-2 fixed for `link:`, `service:` and `setting:`).
- Cause: `src/verbs/sync.rs:305` applies `app.repositories().apply(&state)` **before**
  `apply_non_package_phases`, where `resources = app.extras().changes(state)` is computed
  (`src/verbs/sync.rs:728`). By then the repo is already listed, `in_effect` is true, `place`
  is empty and `phases.changed` is 0, so `handle_sync` prints `already up to date`
  (`src/verbs/sync.rs:1203`). The dry-run path (`--dry-run sync`) reports the repo correctly.

<details><summary>Skeptic's notes</summary>

- Repro (fresh box; repo/search stubs as in finding 9, plus a `sh` stub that answers the apt
  listing command from `$HOME/.stub/sources`, which the `add-apt-repository` stub appends to):
  ```
  printf 'repo:apt:myrepo @url=https://example.com/repo\n' > cfg/modules/res.txt
  : > .stub/log; : > .stub/sources; $SHALL -y sync
  cat .stub/log; cat .stub/sources
  ```
- Output:
  ```
  S1=0
  already up to date
  LOG
  add-apt-repository -y https://example.com/repo
  apt update
  SOURCES
  deb https://example.com/repo ./
  ```
  The run did add the repository yet the summary says nothing changed. (After the run,
  `check drift` and `plan --dry-run` correctly say there is nothing to do — the change already
  happened.)
- Why: `src/verbs/sync.rs:305` calls `app.repositories().apply(&state)` *before*
  `apply_non_package_phases` computes `resources = app.extras().changes(state)`
  (`src/verbs/sync.rs:728`); by then the repo is already listed/in effect, `place` is empty and
  `phases.changed` is 0, so `handle_sync` prints `already up to date`
  (`src/verbs/sync.rs:1203`).
- Corrected severity: **misleading** (unchanged).

---

</details>

