# Shall #375: `shall protected <resource key>` answers "protected: yes" for a `link:`/`service:`/`shim:` key, and `sync` tears that resource down anyway

_Found by an automated bug hunt (2026-12-23) against Shall v0.10.0-rc1 / shtar v0.3.0 release binaries. Filed so it gets considered, even where it may be intended or unproven._

_In the repros, `box NAME CMD` runs CMD in a throwaway sandbox (empty HOME, no network); `$S` / `$SHALL` / `$ST` is the release binary; stubs are copies of shtar's `test/stub.sh`._

**Severity claimed:** misleading
**Checked:** **UNVERIFIED**: only the original hunter has looked at this

- Repro:
  ```
  S=/hunt/bin/shall/shall-x86_64-unknown-linux-musl
  $S init
  mkdir -p ~/.config/shall/dotfiles; printf "user-vimrc\n" > ~/.config/shall/dotfiles/vimrc
  printf "link:./dotfiles/vimrc @target=~/.vimrc\n" > ~/.config/shall/modules/starter.txt
  printf "vimrc-existing\n" > ~/.vimrc
  $S sync --yes                       # places link:/home/u/.vimrc
  $S protected "link:/home/u/.vimrc"; $S protected "service:nginx"; $S protected "shim:my-tool"
  : > ~/.config/shall/modules/starter.txt
  $S sync --yes                       # tears the link down, restores ~/.vimrc
  ```
- Observed:
  ```
  PACKAGE                        PROTECTED  REASON
  link:/home/u/.vimrc            yes        its manager reports a name no line can hold, so Shall cannot manage it — and removing what you cannot declare is not something you asked for
  service:nginx                  yes        its manager reports a name no line can hold, …
  shim:my-tool                   yes        its manager reports a name no line can hold, …
  ```
  and then the teardown: `WARN \`link:/home/u/.vimrc\` is no longer declared — undoing it.` followed by `~/.vimrc` restored. Nothing was refused.
- Expected: the inspector's answer matches the enforcer's. The guard refuses an extras teardown only when a `protected_packages` rule matches the key or its basename (`guard.rs::inspect_removals`, `RemovalKind::Extra` arm, which uses `protected_names`); `link:`/`service:`/`shim:` keys are not "protected: yes" from removal, and the sentence about "a name no line can hold" is false for them (the grammar holds `link:`, `service:` and `shim:` lines). `src/app/sync/guard.rs:10` says of both the enforcer and the inspector: *"an inspector that contradicts the enforcer is worse than none, because it is believed."*
- Cause: `src/verbs/cleanup.rs::handle_protected` splits the argument with `split_removal_target`, which returns `(None, "link:/home/u/.vimrc")` (the whole string) because the argument parses as a `Statement::Link`, not a `Statement::Package`; the subsequent `protection_of(cfg, None, name, ..)` then fails `is_declarable(None, name)` and returns `Protection::Undeclarable` (`src/app/sync/guard.rs:268`). The guard's own extras path (`inspect_removals` with `RemovalKind::Extra`) never calls `protection_of` and skips the declarability test, so the two answers diverge for every resource key.

