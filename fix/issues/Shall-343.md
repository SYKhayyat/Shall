# Shall #343: a module parameter written `${name}` is not substituted and silently resolves to a global variable or a detected fact instead

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** wrong-result
**Checked:** skeptic pass: **CONFIRMED**

- Repro:
  ```
  # run/parsing/home/.config/shall/modules/p.txt
  param user = someone
  link:/home/${user}/.vimrc@target=/etc/vimrc

  # run/parsing/home/.config/shall/profiles/Main
  use p(user=u)

  # run/parsing/home/.config/shall/active
  Main
  ```
  ```
  ./box parsing /hunt/bin/shall/shall-x86_64-unknown-linux-musl eval
  ```
- Observed:
  ```json
  {
    "schema": 1,
    "vars": {},
    "present": [],
    "absent": [],
    "extras": [
      {
        "kind": "link",
        "name": "/home/u/.vimrc",
        "source": "modules/p.txt:2"
      }
    ],
    "lapsed": []
  }
  ```
  Replacing the line with `link:/home/$user/.vimrc@target=/etc/vimrc` (same file, same `use p(user=u)`) gives `"name": "$HOME/.vimrc"`.
  With no `user` fact available the same line fails with `` `$ver` is not defined `` (tried with `param ver` / `use inner(x=${ver})`).
- Expected: `use p(user=u)` binds the parameter, and `${user}` is the same reference as `$user` — the braced form exists precisely so a reference can end where a name character would continue (`src/model/vars.rs`, `split_reference`: *"`${name}` exists so a reference can end where a name character would continue"*). So the link name should be `$HOME/.vimrc`. The decisions entry for module parameters (U32, `docs/spec/decisions.md:1222`) says params are substituted through the existing `$name` machinery, which accepts both spellings.
- Cause: `substitute_params` (`src/model/modules.rs:362`) only scans `$` followed by `is_alphanumeric() || '_'` and never handles a leading `{`, so `${user}` is left verbatim. It then survives to `vars::expand`, which *does* understand the braced form and resolves it against `facts.vars` / detected facts (`user` = `u`), so the wrong scope wins silently — or, with no fact of that name, a misleading "not defined" error.
- Note: `when ${param} == …` has the same gap (`HostFacts::value_for` strips a literal `$`).

<details><summary>Skeptic's notes</summary>

- Repro: module `p.txt` with `param user = someone` and `link:/home/${user}/.vimrc@target=/etc/vimrc`,
  profile `use p(user=u)`, then `shall eval`.
- Observed:
  ```json
  "name": "/home/u/.vimrc"
  ```
  With `$user` in the same place the output is `"name": "$HOME/.vimrc"`.
- Corrected severity: wrong-result (silent wrong path).
- Why: `substitute_params` (`src/model/modules.rs:362-397`) ignores `${...}` while the global
  `split_reference` (`src/model/vars.rs:516-530`) understands it, so the braced form falls through
  to detected fact `user`; decision U32 says params use the existing interpolation.

</details>

