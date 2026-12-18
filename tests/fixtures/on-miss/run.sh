#!/bin/sh
# Drive `shall on-miss` and the shell handler against the one-package manager in `bin/`.
#   tests/fixtures/on-miss/run.sh target/debug/shall | diff - tests/fixtures/on-miss/expected.txt
#
# The four other parts of this fixture, named because a fixture nothing reads is a false signal
# of coverage: `on-miss/on-pty.py` holds the terminal the `on-miss` path refuses to act without,
# `on-miss/bin/luarocks` is the manager every case drives (it logs to `$ON_MISS_ROOT/argv` and
# installs three packages out of four), `on-miss/expected.txt` is the golden `scripts/smoke.sh`
# diffs against, and `on-miss/README.md` says what each case is for.
set -u
B=${1:?usage: run.sh <path to the shall binary>}
case "$B" in /*) ;; *) B="$PWD/$B" ;; esac
F=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT

mkdir -p "$T/home"
export HOME="$T/home" SHALL_CONFIG_DIR="$T/cfg" SHALL_DATA_DIR="$T/data" ON_MISS_ROOT="$T/rocks"
# **The stub first, the host's own PATH after it.** The two literals this used to carry
# (`/usr/bin:/bin`) are not where a NixOS or a Nix-profile machine keeps `grep`, so the whole
# fixture failed there with `grep: command not found` on every check — a missing basic tool
# reported as sixteen product defects. The stub still wins the lookup that matters (`$F/bin` is
# first, and it answers for every name the cases use), and keeping the host's PATH is what makes
# `diff`, `grep`, `bash` and `zsh` reachable at all.
export PATH="$F/bin:$T/rocks/bin:$PATH"
export SHALL_BIN="$B"
cd "$T" || exit 2
"$B" init -y >/dev/null 2>&1
printf 'luarocks\n' > cfg/priority

# **What this host can run, said first, because it decides which lines follow.** Three checks here
# need a tool the suite cannot assume: `python3` to hold a terminal open, `zsh` to drive zsh's
# handler, and a bash 4 or newer (3.2 never calls `command_not_found_handle`, so that one check is
# a `skip` rather than an `ok` on a Mac). A golden recorded on one host and compared on another
# failed on correct output for exactly that reason — so the environment is the first line of the
# output, and `scripts/smoke.sh` refuses to compare a run whose first line is not its golden's
# rather than reporting the difference as a defect.
have() { command -v "$1" >/dev/null 2>&1; }
bash_with_handler=""
for candidate in $(command -v bash 2>/dev/null) /opt/homebrew/bin/bash /usr/local/bin/bash; do
  if [ -z "${FORCE_NO_BASH4:-}" ] && [ -x "$candidate" ] \
     && "$candidate" -c '[ "${BASH_VERSINFO[0]}" -ge 4 ]' 2>/dev/null; then
    bash_with_handler=$candidate
    break
  fi
done
printf 'env   python3=%s zsh=%s bash4=%s fish=%s\n' \
  "$(have python3 && echo yes || echo no)" \
  "$(have zsh && echo yes || echo no)" \
  "$([ -n "$bash_with_handler" ] && echo yes || echo no)" \
  "$(have fish && echo yes || echo no)"

settings() { printf '[declare]\n%s\n' "$1" > cfg/preferences.toml; }
declared() { grep -rqx 'hello' cfg/modules 2>/dev/null; }
install_asked() { grep -q '^install .*hello' rocks/argv 2>/dev/null; }
untouched() { ! declared && ! install_asked && [ ! -e rocks/bin/hello ]; }
check() { if eval "$2"; then echo "ok    $1"; else echo "FAIL  $1"; fi; }
miss() { "$B" on-miss -- "$@" >out.txt 2>&1 </dev/null; }
line_for() { grep -rqx "$1" cfg/modules 2>/dev/null; }
recorded() { grep -q "\"name\":\"$1\"" data/registry.json 2>/dev/null; }
receipted() { grep -q "\"name\":\"$1\"" data/receipts.jsonl 2>/dev/null; }

miss hello
check "setting absent: the miss fails" "[ $? -ne 0 ]"
check "setting absent: the manager is never run" "[ ! -e rocks/argv ]"
check "setting absent: nothing declared, nothing installed" untouched
"$B" hooks shell-init zsh >out.txt 2>&1
check "setting absent: shell-init defines no command-not-found handler" "! grep -q command_not_found out.txt"

settings 'on_miss = true'
"$B" hooks shell-init zsh >out.txt 2>&1
check "on: shell-init zsh defines command_not_found_handler" "grep -q '^command_not_found_handler() {' out.txt"
"$B" hooks shell-init bash >out.txt 2>&1
check "on: shell-init bash defines command_not_found_handle" "grep -q '^command_not_found_handle() {' out.txt"
"$B" hooks shell-init fish >out.txt 2>&1
check "on: shell-init fish defines fish_command_not_found" "grep -q '^function fish_command_not_found$' out.txt"

miss nosuch
check "on: a name no manager has fails" "[ $? -ne 0 ]"
check "on: a name no manager has writes no line" "! grep -rqx 'nosuch' cfg/modules"
miss ls
check "on: a program already on PATH is not a miss" "[ $? -ne 0 ] && grep -q 'is on PATH at' out.txt"
check "on: a program already on PATH writes no line" "! grep -rqx 'ls' cfg/modules"
miss luarocks:hello
check "on: a word shaped like a declaration is refused" "[ $? -ne 0 ] && grep -q 'reads as a declaration' out.txt"
check "on: a word shaped like a declaration changes nothing" untouched

"$B" --dry-run on-miss -- hello >out.txt 2>&1 </dev/null
check "on, --dry-run: names what it would apply" "grep -q '+ luarocks:hello' out.txt"
check "on, --dry-run: changes nothing" untouched

miss hello
check "on, nobody to ask: the miss fails" "[ $? -ne 0 ]"
check "on, nobody to ask: the line it wrote is taken back" "grep -q 'taken back out' out.txt && untouched"
# **Three files changed and one line undone is not "nothing is left behind"** (#287). The write
# made the line, the module file and the `use` line in the profile; the withdrawal used to take
# back only the first, so a command that failed had permanently added an empty module to the
# machine. Measured, then fixed — these two are the measurement.
check "on, nobody to ask: the module the line was in is gone too" "[ ! -e cfg/modules/imperative.txt ]"
check "on, nobody to ask: no profile still names that module" "! grep -rq '^use imperative' cfg/profiles"
# **And the note in `locks/`.** `locks/bare.HOST.toml` records which manager an unpinned name
# resolved to so an unedited line cannot change meaning (II.6). A withdrawal un-asks that
# question; an entry left behind is a fact about a declaration that no longer exists, in a file
# that travels to every machine sharing this config.
check "on, nobody to ask: nothing remembers which manager the name resolved to" \
  "! grep -rqs 'hello' cfg/locks/bare.*.toml 2>/dev/null"

settings 'on_miss = true
install = "never"'
miss hello
check "on, install = never: the miss fails and names the setting" "[ $? -ne 0 ] && grep -q 'install = \"never\"' out.txt"
check "on, install = never: nothing declared, nothing installed" untouched
settings 'on_miss = true'

for line in hello luarocks:hello; do
  cp cfg/modules/starter.txt starter.keep
  printf '%s\n' "$line" >> cfg/modules/starter.txt
  miss hello
  check "on: \`$line\` already in a module is refused, and its line is left alone" \
    "[ $? -ne 0 ] && grep -q 'already declare' out.txt && grep -qx '$line' cfg/modules/starter.txt"
  check "on: \`$line\` already in a module gets no second line and no install" \
    "! grep -qx hello cfg/modules/imperative.txt 2>/dev/null && ! install_asked"
  mv starter.keep cfg/modules/starter.txt
done

if command -v python3 >/dev/null 2>&1; then
  # With `install` left at `ask`, a terminal is asked twice, as `shall apply hello` is: the
  # bare-declaration question (y/N), then the plan (y to carry it out, q to cancel).
  python3 "$F/on-pty.py" n "$B" on-miss -- hello >out.txt 2>&1
  check "on, at a terminal, answered no: the miss fails" "[ $? -ne 0 ]"
  check "on, at a terminal, answered no: the line it wrote is taken back" "grep -q 'taken back out' out.txt && untouched"
  python3 "$F/on-pty.py" yq "$B" on-miss -- hello >out.txt 2>&1
  check "on, at a terminal, plan cancelled: the miss fails" "[ $? -ne 0 ]"
  check "on, at a terminal, plan cancelled: the line it wrote is taken back" "grep -q 'taken back out' out.txt && untouched"

  # Found by the manager, confirmed by the person, and the install does not happen.
  python3 "$F/on-pty.py" yy "$B" on-miss -- broken >out.txt 2>&1
  check "install exits 1: the miss fails and shows the manager's own error" \
    "[ $? -ne 0 ] && grep -q 'no compiler on this machine' out.txt"
  check "install exits 1: no line, no registry row, no receipt" \
    "! line_for broken && ! recorded broken && ! receipted broken"
  python3 "$F/on-pty.py" yy "$B" on-miss -- ghost >out.txt 2>&1
  check "install exits 0 and leaves nothing, manager lists no packages: the miss fails and says the listing is silent" \
    "[ $? -ne 0 ] && grep -q 'lists nothing at all' out.txt"
  check "install exits 0 and leaves nothing, manager lists no packages: no line, no registry row" \
    "! line_for ghost && ! recorded ghost"

  if command -v zsh >/dev/null 2>&1; then
    python3 "$F/on-pty.py" yy zsh -fc 'eval "$("$SHALL_BIN" hooks shell-init zsh)"; broken now' >out.txt 2>&1
    check "zsh handler, install exits 1: exits 127" "[ $? -eq 127 ]"
    zsh -fc 'eval "$("$SHALL_BIN" hooks shell-init zsh)"; nosuch' >out.txt 2>&1 </dev/null
    check "zsh handler: a name no manager has still exits 127" "[ $? -eq 127 ]"
    python3 "$F/on-pty.py" n zsh -fc 'eval "$("$SHALL_BIN" hooks shell-init zsh)"; hello world' >out.txt 2>&1
    check "zsh handler, answered no: exits 127 and changes nothing" "[ $? -eq 127 ] && untouched"
    python3 "$F/on-pty.py" yy zsh -fc 'eval "$("$SHALL_BIN" hooks shell-init zsh)"; hello world' >out.txt 2>&1
    check "zsh handler, answered yes: the command then runs with its arguments" \
      "[ $? -eq 0 ] && grep -q 'hello from the rock: world' out.txt"
    check "zsh handler, answered yes: the manager was asked to install it" install_asked
    check "zsh handler, answered yes: the line is in the file" "grep -qx 'hello' cfg/modules/imperative.txt"
    zsh -fc 'eval "$("$SHALL_BIN" hooks shell-init zsh)"; hello again' >out.txt 2>&1 </dev/null
    check "zsh handler: once installed the shell finds it and Shall is not asked" \
      "[ $? -eq 0 ] && grep -q 'hello from the rock: again' out.txt && [ \"\$(grep -c '^install .*hello' rocks/argv)\" = 1 ]"
  else
    echo "skip  zsh handler: no zsh on this machine"
    python3 "$F/on-pty.py" yy "$B" on-miss -- hello >out.txt 2>&1
  fi

  # The same two, now that the manager has a package to list.
  python3 "$F/on-pty.py" yy "$B" on-miss -- ghost >out.txt 2>&1
  check "install exits 0 and leaves nothing, manager lists others: the miss fails and says it is not listed" \
    "[ $? -ne 0 ] && grep -q 'does not list it' out.txt"
  check "install exits 0 and leaves nothing, manager lists others: no line, no registry row" \
    "! line_for ghost && ! recorded ghost"
  python3 "$F/on-pty.py" yy "$B" on-miss -- mute >out.txt 2>&1
  check "install exits 0 and the listing then fails: the miss fails and says the listing is silent" \
    "[ $? -ne 0 ] && grep -q 'lists nothing at all' out.txt"
  check "install exits 0 and the listing then fails: no line, no registry row" \
    "! line_for mute && ! recorded mute"
  rm -f rocks/mute
  check "what was really installed keeps its line and its registry row through all of it" \
    "line_for hello && recorded hello && [ -x rocks/bin/hello ]"
else
  echo "skip  everything at a terminal: no python3 to hold one open"
fi

if [ -n "$bash_with_handler" ]; then
  "$bash_with_handler" --norc -c 'eval "$("$SHALL_BIN" hooks shell-init bash)"; nosuch' >out.txt 2>&1 </dev/null
  check "bash handler: a name no manager has still exits 127" "[ $? -eq 127 ]"
else
  echo "skip  bash handler: no bash 4 or newer here, and older ones never call command_not_found_handle"
fi

if have fish; then
  fish --no-config -c '"$SHALL_BIN" hooks shell-init fish | source; nosuch' >out.txt 2>&1 </dev/null
  check "fish handler: a name no manager has still exits 127" "[ $? -eq 127 ]"
else
  echo "skip  fish handler: no fish on this machine"
fi
