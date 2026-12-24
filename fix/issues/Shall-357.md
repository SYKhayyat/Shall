# Shall #357: a `repo:` added with `@url=` is removed by its name, not by the address that was added

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Severity: wrong-result (the repo is not removed on a real manager; the command is wrong)
- Repro (apt manager, stub `add-apt-repository` logs its argv):
```
./box svc-repo sh -c '
  …(apt/apt-get/dpkg/apt-mark/apt-cache/sudo stubs)…
  printf "repo:apt:myrepo @url=https://example.com/repo\n" > $HOME/cfg/modules/res.txt
  $SHALL sync -y       # logs: add-apt-repository -y https://example.com/repo
  printf "" > $HOME/cfg/modules/res.txt
  : > $HOME/.stub/log
  $SHALL sync -y       # logs: add-apt-repository --remove -y myrepo
  cat $HOME/.stub/log
'
```
- Observed:
```
add-apt-repository --remove -y myrepo
```
  where the add ran `add-apt-repository -y https://example.com/repo`. The name is the *identifier*
  from the declaration; the source that was actually added is the `@url=` address.
- Expected: the removal passes the same source the add was given (or resolves the listing to the
  url), as `GenericRepoManager::url_for` already does for rows whose `remove_args` carry `{url}`.
  `docs/spec/target-state.md` and `src/config/grammar/statement/mod.rs:222-227` define `@url=` as
  "where the repository actually lives"; `adopt` writes `repo:apt:NAME @url=URL` lines
  (`src/app/adopt/mod.rs:1524-1529`) so this path is the normal one for adopted repositories.
- Cause: `src/backends/generic/search.rs:595-640` — `remove_repo` fills `{name}` with the
  identifier and only calls `url_for` when the `remove_args` template itself contains `{url}`.
  apt's row (`src/backends/registry/system.rs:92-100`: `remove_args = ["--remove","-y","{name}"]`)
  uses `{name}` while its `add_args` uses `{url}`, and the `Update` path never carries the
  declaration's `@url=` into the teardown (`extras::undo_extra` `K::Repo` passes only `spec`).

<details><summary>Skeptic's notes</summary>

- Repro (fresh box; apt stubs as above plus an `add-apt-repository` stub that only logs argv
  and appends to `.stub/sources`, and `apt-cache`/`apt update` answering empty):
  ```
  printf 'repo:apt:myrepo @url=https://example.com/repo\n' > cfg/modules/res.txt
  $SHALL -y sync                       # log: add-apt-repository -y https://example.com/repo
  printf '' > cfg/modules/res.txt
  : > .stub/log; $SHALL -y sync; cat .stub/log
  ```
- Output:
  ```
  S1=0
  LOG1
  add-apt-repository -y https://example.com/repo
  apt update
  S2=0
   WARN `repo:apt:myrepo` is no longer declared — undoing it.
  LOG2
  add-apt-repository --remove -y myrepo
  ```
  The add used the URL; the removal uses the declaration's identifier `myrepo`, which was
  never the address given to the manager.
- Why: apt's registry row has `add_args = ["-y", "{url}"]` and
  `remove_args = ["--remove", "-y", "{name}"]` (`src/backends/registry/system.rs:92-100`), and
  `remove_repo` (`src/backends/generic/search.rs:595-640`) only substitutes `{url}` when the
  remove template asks for it. The `@url=` option is documented as "where the repository
  actually lives when the manager prints its name and its address as two different strings"
  (`src/config/grammar/statement/mod.rs:222-227`), and `adopt` writes `repo:apt:NAME @url=URL`
  lines (`src/app/adopt/mod.rs:1524-1529`), so this is the ordinary adopted path.
- Corrected severity: **wrong-result** (unchanged) — on a real manager the removal targets a
  repository that does not exist under that name.

---

</details>

