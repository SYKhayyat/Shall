First read /home/shaul/shall-hunt/tasks/common.md. Your NAME is realapt. Exception to its sandbox rule: you work in a
throwaway Debian 13 VM with REAL apt, systemd and sudo. Run everything there with
  /home/shaul/shall-hunt/vm/run 2222 'COMMAND'
(never run either tool outside it). Binaries in the VM: ~/shall and ~/shtar-linux-x86_64/bin/shtar. The stub rules do not apply.
You may apt-get install things in the VM. Do not remove ssh, sudo, cloud-init or networking: that ends the VM.

## Your area
Both tools against the real machine: apt install/remove/upgrade/pin, purge-undeclared and --prune (ALWAYS dry-run or
answer no first, and report if the preview would remove something essential), auto vs manual marks, virtual and
multi-arch packages, held packages, a locked dpkg, services with systemd, pipx/npm/cargo if installable, gsettings absent.
