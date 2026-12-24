# Hunt regressions introduced by the last fix round

Read the code in /home/shaul/shall-hunt/fix/w-review-sh (read-only: edit nothing there). The fix round is `git diff e48ac5c..9ec3a51`. Your area: all of shtar (you may run `timeout 900 make test` and try repros under a throwaway HOME).

For every behaviour change in your area, find what worked before and no longer does, or now does the wrong thing: a fix that overreaches, a new refusal that blocks a legitimate setup (fresh machine, first sync, another OS, another architecture or account), a sibling path left behind, state written that a later run misreads. Also list any new restriction a power user has no way to override (the owner's rule: safe by default, but a power user who really wants to, can).

Known already, do not report: apt name:arch counted as installed for another arch; link: source provided by a package in the same run refused; link: over home/repo having no override; firewall line deletion having no keep-open option; shtar bare listing satisfying name:arch.

Report only what you verified by reading both the old and new code, with file:line, a concrete input, and what happens before and after. No style notes. An empty report is a fine answer.
Do not run cargo, rustc or nix. Never run pkill or killall. Never push or stash.
Write /home/shaul/shall-hunt/fix/reports/rv-sh.md, then create the empty file /home/shaul/shall-hunt/fix/reports/rv-sh.done as your very last action.
