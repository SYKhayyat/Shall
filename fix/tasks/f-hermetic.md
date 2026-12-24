# Make it impossible for shtar's tests to reach the host's package managers

Work only in /home/shaul/shall-hunt/fix/w-dshtar (branch dec/shtar, HEAD = origin/main 6750263).
Commit there. Do not push.

Background: a `sync --prune` in test/run.sh without `--backend-dir` loaded the shipped
backends (run.lisp sets SHTAR_SHIPPED) and, with the guard off, uninstalled every real
package on the CI runners, including sbcl. 6750263 added the flag to each call, but one
forgotten flag in a future test would do it again, on a developer's own machine too.

Fix the whole family with one mechanism: every test entry point (test/run.sh,
test/fences.sh and any other test script or target that runs shtar) must be unable to
reach a real package manager, whatever flags a test passes. The obvious way is failing
stubs on PATH for every command the shipped backends call to list, install or remove
(including sudo), set up once in shared code (test/lib.sh / test/stub.sh already stubs
for fences.sh), recording each call so the suite FAILS if a stub is ever hit
unexpectedly. Tests that need their own fake (e.g. a fake dpkg-query) must keep working.
Prove it: temporarily drop one --backend-dir, run the suite, show it fails and that only
stubs were called, then restore. Never run a test with an unstubbed PATH while a flag is
dropped. Keep it small. `make test` takes >900 s in one go: run targets one by one.
