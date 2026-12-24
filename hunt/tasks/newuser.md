First read /home/shaul/shall-hunt/tasks/common.md. Your NAME is newuser.

## Your area
Drive the Shall release as a new user: follow README.md, SHALL-WALKTHROUGH.org, docs/ and examples/ literally (init, add, sync, check, delete a line, sync). Every documented command that fails, lies or behaves differently is a finding. Cover packages (stubs) and link/file statements.

## Rules for this run (an earlier run ran out of time and left nothing)
- Create reports/newuser.md first. Append each finding to it as soon as you have it, not at the end.
- Start every command with `timeout 60`. Give it </dev/null so nothing waits for input.
- You have 75 minutes. After 60, stop looking and finish the report, then create reports/newuser.done.
- Each finding is its own `### ` section.
