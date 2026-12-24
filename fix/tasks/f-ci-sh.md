# shtar main is red in CI

Work only in /home/shaul/shall-hunt/fix/w-dshtar (branch dec/shtar, HEAD 155404f = origin/main). CI run 51509850355 of SYKhayyat/shtar failed on macOS, every distro container, and Gates (ubuntu-latest) hit the 45 min job limit. The failed-step log is /home/shaul/shall-hunt/fix/logs/ci-sh.log (more with `gh run view 51509850355 -R SYKhayyat/shtar`; the previous main run passed in 6 min).

Seen so far:
- The new `:run` without list test runs `sync --prune`, which asks every backend, so on a machine with brew/apt it plans to remove the machine's real packages. Tests must be hermetic: no test may list or remove anything of the host's. Check every new test for this, and whether the 45 min hang is the same thing.
- From "a sync with no removals succeeds" onwards: `exec: sbcl: not found` — probably a test that changes PATH or HOME and does not restore it. 

Confirm each cause before fixing. Reproduce in a container as CI does (docker is allowed; check `df -h` and remove images and containers you created afterwards, nothing else). Never run a `sync --prune` against this machine's real packages outside a sandbox. Do not weaken or skip tests. Never run pkill or killall, never push, never `git stash`. Commit by path.

Write /home/shaul/shall-hunt/fix/reports/f-ci-sh.md (causes, fixes, what ran where), then create the empty file /home/shaul/shall-hunt/fix/reports/f-ci-sh.done last.
