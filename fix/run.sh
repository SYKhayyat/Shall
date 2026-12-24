#!/bin/sh
# run.sh NAME... — one free-pi per task, in parallel
cd /home/shaul/shall-hunt
for n in "$@"; do python3 -u drive.py fix/tasks/$n.md fix/reports/$n.done fix/logs/$n.bin 150 > fix/logs/$n.drive 2>&1 & sleep 20; done
wait; echo all drivers finished; grep . fix/logs/*.drive; ls fix/reports
