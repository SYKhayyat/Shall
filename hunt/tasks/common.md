# Bug hunt: Shall and shtar. Read this fully first.

Both tools declare a machine in a file and sync it. Sources: /home/shaul/shall-hunt/Shall (Rust) and
/home/shaul/shall-hunt/shtar (Common Lisp). You are hunting REAL BUGS. You fix nothing and edit no source.

## Running the tools — ONLY through the sandbox
NEVER run shall or shtar directly. Always:  /home/shaul/shall-hunt/box NAME CMD...
NAME is your task name (add suffixes for separate machines). Inside: no network, system read-only,
HOME=/home/u (stored on disk at /home/shaul/shall-hunt/run/NAME/home, so you can prepare files there).
Release binaries inside the box:
  SHALL=/hunt/bin/shall/shall-x86_64-unknown-linux-musl   (v0.10.0-rc1 = current main)
  SHTAR=/hunt/bin/shtar/shtar-linux-x86_64/bin/shtar      (v0.3.0)
Fake package managers: shtar/test/stub.sh imitates apt, brew, npm, systemctl etc. Copy it into
run/NAME/home/stubs/ under each program name (chmod +x); that folder is first on PATH. It logs to
~/.stub/log. You may extend your copy when a tool calls something it lacks — but a failure caused by
the stub being unlike the real manager is NOT a bug.
Do not compile anything (no cargo, no make of Shall). Put a `timeout 60` on commands that may hang.
Do not use pkill/killall.

## What counts
A bug is something you REPRODUCED in the box (or, if it truly cannot be driven, traced line by line
with file:line, marked UNREPRODUCED). Before reporting, check docs, comments and tests for whether it
is intended. No style points, no refactoring ideas. Finding nothing is an acceptable answer; inventing is not.

## Report
Write to /home/shaul/shall-hunt/reports/NAME.md as you go (append after each finding, not at the end):
### <severity: data-loss | wrong-result | crash | misleading | docs> — one-line title
- Repro: exact commands and files, copy-pasteable
- Observed: verbatim output
- Expected, and why (cite doc or code file:line)
- Cause: file:line if you found it
End the report with a short "Checked and fine" list. Then create the empty file
/home/shaul/shall-hunt/reports/NAME.done as your very last action.
