# shtar: one macOS-only CI failure — a test assumes the native arch is amd64

Work only in /home/shaul/shall-hunt/fix/w-arch (branch dec/shtar-arch, HEAD = origin/main 6750263).
Commit there. Do not push.

CI "Gates (macos-latest)" (arm64) fails: `FAIL a batch answer matches a declared name with its
architecture` in test/run.sh (~line 548): the fixture declares zlib1g:amd64 and the backend
lists bare zlib1g, which correctly matches only the native architecture
(src/text/argument.lisp native-architecture). The code is right, the test is not portable.
Make every test in the suite that depends on the native architecture (grep for amd64, arm64,
i386 across test/) work on amd64 and arm64 hosts, and foreign-arch cases must stay foreign on
both. Do not weaken or skip any test. Change tests only. To prove it on this x86-64 machine,
also run the affected section with the native name simulated as arm64 if you can do that
without editing src in the commit.
Every `sync --prune` / `adopt` you run or write must pass --backend-dir "$cfg/backends":
without it the tests uninstall the host's real packages.
