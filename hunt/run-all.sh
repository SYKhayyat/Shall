#!/bin/sh
cd /home/shaul/shall-hunt; mkdir -p logs
for n in "$@"; do python3 -u drive.py tasks/$n.md reports/$n.done logs/$n.bin 90 > logs/$n.drive 2>&1 & sleep 20; done
wait; echo all drivers finished; grep . logs/*.drive; ls -l reports
