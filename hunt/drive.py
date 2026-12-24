#!/usr/bin/env python3
"""drive.py TASKFILE DONEFILE LOG [minutes] — run free-pi-cli in a pty on one task."""
import os, pty, sys, time, select, signal, struct, fcntl, termios
task, done, log = sys.argv[1:4]
limit = time.time() + 60 * float(sys.argv[4] if len(sys.argv) > 4 else 90)
pid, fd = pty.fork()
if pid == 0:
    os.execvp('/home/shaul/shall-hunt/crew', ['/home/shaul/shall-hunt/crew', 'free-pi-cli', '--new', '--model', 'deepseek-v4.1-flash'])
fcntl.ioctl(fd, termios.TIOCSWINSZ, struct.pack('HHHH', 50, 160, 0, 0))
out = open(log, 'wb')
seen, picked, updated = b'', False, False
def pump(secs):
    end, last = time.time() + secs, time.time()
    while time.time() < end:
        if select.select([fd], [], [], 1)[0]:
            try: b = os.read(fd, 65536)
            except OSError: return None
            if not b: return None
            out.write(b); out.flush(); last = time.time()
            if b'\x1b[6n' in b: os.write(fd, b'\x1b[1;1R')
            global seen, picked, updated
            seen = (seen + b)[-6000:]
            # The update prompt eats pasted text; Enter takes its default, "Keep working".
            if not updated and b'Keep working on' in seen:
                time.sleep(1); os.write(fd, b'\r'); updated = True
                print('update prompt: kept the current version', flush=True)
            if not picked and b'Continue without pausing this session' in seen:
                time.sleep(1); os.write(fd, b'\x1b[B'); time.sleep(0.5); os.write(fd, b'\r')
                picked = True; print('pause dialog: chose "Continue without pausing this session"', flush=True)
    return time.time() - last
pump(25)
msg = f'Read the file {task} and carry out the task it describes completely. Do not ask questions.'
def send():
    os.write(fd, b'\x1b[200~' + msg.encode() + b'\x1b[201~'); pump(2); os.write(fd, b'\r')
# A free-pi that was not ready swallows the prompt and then sits silent: check it started, else resend.
for attempt in range(4):
    before = out.tell(); send(); pump(60)
    if out.tell() - before > 30000: break
    print('prompt did not start a run (try %d)' % (attempt + 1), flush=True)
else:
    os.kill(pid, signal.SIGTERM); sys.exit('NEVER STARTED')
quiet_since, size = time.time(), out.tell()
while time.time() < limit and not os.path.exists(done):
    if pump(10) is None: break
    if out.tell() != size: quiet_since, size = time.time(), out.tell()
    elif time.time() - quiet_since > 1500: print('silent for 25 minutes, stopping', flush=True); break
pump(5)
try: os.kill(pid, signal.SIGTERM)
except ProcessLookupError: pass
print('done' if os.path.exists(done) else 'NOT DONE')
