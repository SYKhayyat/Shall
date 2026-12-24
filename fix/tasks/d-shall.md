# Three changes to Shall, ruled by the owner

Work only in /home/shaul/shall-hunt/fix/w-dshall (a git worktree, branch dec/shall). Edit nothing outside it except your report.

## 1. Windows firewall default policy
src/backends/firewall_adapters.toml, row windows-defender: default_in passes allow/deny to `netsh advfirewall set allprofiles firewallpolicy`, which wants a pair like blockinbound,allowoutbound, and default_out is empty.
Use PowerShell, which sets one direction at a time: `Set-NetFirewallProfile -All -DefaultInboundAction Block|Allow` and `-DefaultOutboundAction`, with policy_words allow=Allow, deny=Block, and reset_in/reset_out restoring inbound Block, outbound Allow. See how the repo already invokes powershell and match it. Check every other shipped row for the same class of bug.

## 2. A user row may replace a shipped one, only by saying so
Today src/core/adapter.rs `merge` lets the first name win, so a user's row can never shadow a shipped one (also the custom_backends.toml rule). New rule: a user row with `replaces_shipped = true` takes the shipped row's place (same position in detection order). Without the flag it is ignored as now, and the warning names the flag. Every run that uses a replaced row says so, once per run. The existing approval of definition files stays required.
Apply it to EVERY table where shipped rows win: all adapter tables, custom backends, and any table that does not go through merge (find them all). The flag on a row whose name ships nothing is harmless but should warn. `shall adapters` must report a replacement as in force and as replacing a shipped one. Keep safety guards as they are: this changes which command a row runs, nothing about the removal guard.
Update the docs that state the old rule (docs/SPEC.md, the toml header comments, README if it says so) and record the ruling in docs/spec/decisions.md as decided by the owner. Never edit docs/spec/target-state.md; if it states the old rule, say so in your report.

## 3. Tighten the disable fence
tests/e2e/a_host_placement_names_its_declaration_and_no_blanket_selector_tests.rs: `disable --now` was dropped from BLANKET. Add a precise check: a call containing `disable --now` fails unless it is followed by a named unit and no argument contains `*`.

## Rules
- Read CLAUDE.md first and follow it (comments only state constraints, NO LEGACY, fix the whole family).
- WRITE ONLY. Do not run cargo, rustc or any build or test: another step builds afterwards. Read signatures carefully; it must type-check on Linux, macOS and Windows. Clippy runs with -D warnings, and the repo has a panic-site ceiling (no new expect/unwrap in src).
- A new file under tests/ must be listed as a `mod` in tests/main.rs. Tests must pass on macOS and Windows too: no Linux-only manager names unless gated, print paths with display().
- Add regression tests for 1 and 2 that fail without the change.
- Never run pkill or killall. Never push. Never use `git stash`. One commit per change, committed by path.

## Report
Write /home/shaul/shall-hunt/fix/reports/d-shall.md: per change the commit, sibling sites checked, anything you are unsure compiles. Then create the empty file /home/shaul/shall-hunt/fix/reports/d-shall.done as your very last action.
