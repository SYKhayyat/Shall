First read /home/shaul/shall-hunt/tasks/common.md. Your NAME is removal.

## Your area
Read and drive everything in Shall that removes or overwrites: sync removals, src/app/sync/guard.rs, purge-undeclared, remove-orphans, reset, unmanage, protected, link/file targets that already exist. The question: can anything be deleted or overwritten that the user did not ask for or was not shown?

## Rules for this run (an earlier run ran out of time and left nothing)
- Create reports/removal.md first. Append each finding to it as soon as you have it, not at the end.
- Start every command with `timeout 60`. Give it </dev/null so nothing waits for input.
- You have 75 minutes. After 60, stop looking and finish the report, then create reports/removal.done.
- Each finding is its own `### ` section.
