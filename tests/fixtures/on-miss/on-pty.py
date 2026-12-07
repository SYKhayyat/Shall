#!/usr/bin/env python3
"""Run a command on a terminal and type at it: on-pty.py <keys> <command> [args...]

`apply` refuses to act without a terminal, so the path a shell's handler takes can only be
driven from one. Each key is sent once the screen has been quiet for a moment; what the
terminal showed goes to stdout and the command's exit status is this script's.
"""
import fcntl
import os
import pty
import select
import struct
import sys
import termios
import time

keys = sys.argv[1].encode()
pid, fd = pty.fork()
if pid == 0:
    time.sleep(0.3)
    os.execvp(sys.argv[2], sys.argv[2:])
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack("HHHH", 30, 110, 0, 0))

shown = b""
deadline = time.time() + 60
while time.time() < deadline:
    ready, _, _ = select.select([fd], [], [], 1.5)
    if ready:
        try:
            shown += os.read(fd, 65536)
        except OSError:
            pass
    elif keys:
        os.write(fd, keys[:1])
        keys = keys[1:]
    done, status = os.waitpid(pid, os.WNOHANG)
    if done:
        try:
            while True:
                more = os.read(fd, 65536)
                if not more:
                    break
                shown += more
        except OSError:
            pass
        sys.stdout.buffer.write(shown)
        sys.exit(os.waitstatus_to_exitcode(status))

os.kill(pid, 9)
sys.stdout.buffer.write(shown)
sys.stderr.write("on-pty.py: the command was still running after 60 seconds\n")
sys.exit(99)
