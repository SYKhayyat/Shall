# Changelog

All notable changes to Shall are documented here.

## [Unreleased]

### Fixed

- `adopt` no longer holds back a name the grammar can spell with `$$`: a service or package
  whose name carries `$` (`MSSQL$SQLEXPRESS`) is declared, and the package-name validator agrees
  with the grammar's escape instead of contradicting it (#504).
- `shall diff` and the history commit view read the `groups` file and `adapters/` too, so a
  commit that changes only what a package line resolves to is no longer reported as no manifest
  change (#506).
- `export --from-scan` carries every package the machine has, including ones a previous `adopt`
  or another module already declared, and names the channels a previous adopt wrote as holes
  rather than dropping them (#507).
- A data-lock owner stamp is written and checked before the generation moves, so a reader never
  sees a moved count with no active writer, and a stamp that cannot be written refuses the lock
  instead of leaving the writer invisible (#508).
- A writer killed (or out of disk) before its destructor ran no longer leaves the reader
  generation unmoved: the count moves when the data lock is taken, before any state can be
  written, and a generation that cannot be recorded refuses the writer instead of being
  ignored. A reader that straddles a killed writer now re-reads rather than accepting a view
  that never existed at one moment.

## [0.10.0-rc1] — 2026-12-22 — the rehearsal candidate: previews, teardown and exports tell the truth, and the audit and four-distro rehearsal findings are fixed

The 0.10.0 release candidate. Final `0.10.0` follows the real-laptop install and two weeks of daily
use; this candidate is the build those are installed from.

### Both doors out of a declaration leave the machine the same way (#309, #310, #312)

- `exec:@undo=` runs relative paths from the config repo, and `apply --delete 'exec:…'` runs the
  same recorded undo `sync` does. A successful undo is named at `warn!`.
- A failed `git clone` fails the run and is not recorded; teardown reads the stored origin so a URL
  rewrite cannot block removal (#305).
- A `setting:` with no adapter is declined by preview, run and ledger alike (#304).
- A `dotfiles:` dry run counts pending files through the same in-effect probe as `link:` (#306).
- The extras ledger key (`link:<destination>`) is the one subject in previews, the run summary and
  the ledger (#307); `sync` names each placed resource and only says `already up to date` when
  nothing was placed (#303).

### Exports converge and explain themselves (#300, #301, #167)

- Package install/remove steps in exported bash carry the manager's own installed-listing guard, so
  a second run and a half-done machine do no extra work.
- Every exported step carries its `file:line` declaration origin as a comment.
- Export renders Ansible playbooks and Nix activation-script exports from the same guarded steps.

### NixOS switches roll back, and both layouts are measured on VMs (#291, #72, #299)

- A failed `nixos-rebuild switch` rolls the system profile generation back with the files.
- NixOS activation and the flake VM leg run in CI and prove the classic and flake rebuild paths on
  real machines.

### Independent audit findings fixed (#320–#328)

- `link:` refuses an existing outside-home target unless Shall owns it or `--yes` is given (#320).
- `export --dry-run` writes nothing (#321); `hooks` keep foreign files and fail loudly (#322);
  read-only commands no longer create `~/.local/bin` (#323).
- Module fetches require HTTPS and the shared timeout policy (#324); `repo add`/`remove` change
  the machine only through declarations (#325).
- `restore --dry-run` writes nothing (#326); `clean-cache`/`remove-orphans` fail on manager errors
  (#327); `link:` teardown is idempotent after a crash (#328).

### Four-distro rehearsal fixes (#329–#335)

- An adopted schedule stays where it was found and runs once; a schedule's command must be a Shall
  command (`run = run -- …`) (#329).
- A second `adopt` no longer re-offers lines already in `adopted.txt`, so `check unmanaged` comes
  clean (#330).
- A line a phase could not place is no longer counted or recorded under `Placed N resource(s)`
  (#331).
- A package command that keeps printing outlives the 300 s wall clock; the timeout is now a quiet
  budget, bounded by the one-hour total timeout (#332).
- apt's lock question asks the kernel whether dpkg's permanent lock is held instead of mistaking
  idle daemons for a lock holder (#333).
- An interrupted dpkg run is recognised and reported, and `shall heal` finishes it with
  `dpkg --configure -a` (#334).
- Exported bash guards ask the manager for exact installed package names, so `git-man` no longer
  hides a missing `git` (#335).

### Grammar, locks, heal and first-run declarations

- The option vocabulary covers every option-carrying kind, and every statement has one canonical
  writer (#308, #311, #313, #314).
- `exec:` and extras ledgers are named for their machine (#318), and `apply 'schedule:…'` refuses
  before writing where no reader accepts the line (#319).
- `heal` refreshes only degraded managers, with a bounded command timeout (#316).
- The `[declare] on_miss` fish handler (#124) and the checked `recoll` search workflow composition
  (#73) are included.
- README records that both installers run `shall check health`.

## [0.9.2] — 2026-12-10 — a config carried to a machine with different managers is skipped, not failed

Six changes, all found by rehearsing a release on real machines rather than by reading the code — the
last three by using Shall on the machine it was written on.

### A manager this machine does not have is a skip, and the run exits 0

Rehearsing `0.9.1` across distributions put a config adopted on **NixOS** onto a fresh **Fedora**
machine. It named all twelve `cargo:`/`npm:`/`bun:` lines with their reasons, printed the schedule
skip — and then exited 1: *"12 declaration(s) could not be acted on and were not installed; this
machine has not converged"* (`#297`).

That was `Q-C` (2026-08-13), written for a different machine: one where `cargo` **was** installed and
`sudo`'s `secure_path` hid it, so `sync` exited 0 over three packages it never installed while
`check` said drift about the same machine a moment later. The two facts are not the same and no
longer share a verdict:

- **a manager this machine does not have at all** — `cargo:` on Fedora, `apt:` on a Mac — is a skip
  with a reason (`SkipKind::ManagerAbsent`), the run continues and exits 0, and `check` keeps
  reporting the line. A declaration is a thing that travels; the machine it lands on having
  different managers is what travelling means;
- **a manager that is here and did not install** — failed, refused, or could not be asked — still
  fails the run, because that is a machine that did not converge.

`shall check` remains the command that answers convergence, and both kinds are printed under
`[sync] skipped` / `--skipped` as before, each with its own heading and advice.

### `nixos:` works on a flake, because you name the layout and it does not guess

A flake-only NixOS had no way in. `nixos:` wrote its module, then looked for `configuration.nix` to
put the import in, found nothing — on this machine `/etc/nixos/configuration.nix` is a dangling
symlink and the system is a flake at `/home/shaul/config` — and refused **before** it printed the
line that would have made it work. And the rebuild always passed `-I nixos-config=`, an argument
that at a flake names a configuration the flake does not build.

Two settings, both explicit, nothing detected:

```toml
[nixos]
import_into = "modules/shall.nix"   # the file the import line goes into; default configuration.nix
flake       = "desktop"             # rebuild with --flake <config_dir>#<host>, and no -I
```

- A missing import file now prints **both** forms of the line — the classic
  `imports = [ ./shall-packages.nix ];` and the flake `modules = [ … ];` entry — plus the path of
  the module it wrote, and the three keys that change its mind. A refusal you can act on.
- A `flake` value that is not a host name is refused at load, by name: it reaches an argv as part
  of an installable reference, so `desktop#other` is a different system, not a misspelling.
- **No Nix is parsed to find an `imports` list.** That is the one hack in this area, and it is
  the one that was not taken.

The `--flake` branch is now judged on a real machine, not by a mock's argv:
`scripts/nixos-flake-vm.sh` boots a NixOS VM whose flake entry point and classic `configuration.nix`
disagree about one hostname, so the store path it comes back running says which one rebuilt it —
and the flake VM is where the setting's first real defect was found (`S102`). `apply nixos:<name>`
drives the backend `backends/nixos.rs::register` builds, and that one had never been given the
layout: it rebuilt `nixosConfigurations."nixos"` with `-I nixos-config=`, the classic switch these
two keys exist to stop. The same `laid_out` now runs on both cores a config builds, and the VM
comes back on `…-nixos-system-shall-flake-…`, the import in `flake-module.nix`, `hello` on the
PATH, and `--delete` takes it off again.

### A copy of the binary is not a shim, whatever it is called

The published asset is `shall-x86_64-unknown-linux-musl`, and that is how most people first hold
the file. Run it under that name and `0.9.2` answered

```text
$ ./shall-x86_64-unknown-linux-musl --version
Error: Configuration error: <argument>: no package manager this line accepts has
`shall-x86_64-unknown-linux-musl`. tried nix, appimage, cargo, emacs, github, go, lvm, nixos,
web in order.
```

That is the shim mechanism doing what it is built to do — the binary reads its own filename, and a
name that is not `shall` is a request to run the package of that name — applied to a case it was
never meant for: a downloaded asset, or `cp shall shall-0.9.2` to keep two versions. **A name
beginning `shall` is this binary now**; everything else is still a shim (`jq`, `node`, `python3`),
and that is what the tests pin.

### `adopt` and `check unmanaged` both ask whether your files already say it

Using `0.9.2` on a NixOS machine found what no rehearsal had: `adopt` wrote twelve lines into
`modules/adopted.txt`, and the very next `shall check` said

```text
-> unmanaged   12 package(s) `shall adopt` would take
                   run `shall adopt`
```

— and `adopt` again answered *"Adopted 12 declaration(s)"* about the lines it had written an hour
earlier. Following the advice adopts for ever, and the row can never go green.

The manifest is a **snapshot**: `adopt` rewrites it whole, so a line already in it has to be
written again or it disappears and the next `sync` uninstalls the package. What was wrong is the
**count**, not the write. `Discovery` now separates *taken* from *kept*: a line the manifest
already carries is written back unchanged, reported as kept (`2 package(s) were already in the
manifest and are written again unchanged.`), and excluded from what `check unmanaged` counts.

**No package is named in the first sentence a new user reads.** `shall init` used to end with
``shall apply apt:jq``, on a machine that may have no `apt` — the same "a manager this machine does
not have" defect `C69` fixed everywhere else, printed at the one moment nobody knows which managers
are here. It says ``shall apply <manager>:<package>`` now, and so does the message `apply` prints
when it is given no declaration.

**And the `[nixos]` settings are documented where a NixOS user looks**: `config_dir` is the answer
for a flake-only machine, whose `/etc/nixos/configuration.nix` may not exist at all.

### A `repo:` line for a manager this machine does not have is skipped, not fatal

The four-image rehearsal put machine A's config — adopted on **Debian**, so it carries a PPA as a
`repo:apt:` line — onto a fresh **Fedora 42**, and `shall sync` died on that line before the other
137 declarations were attempted:

```text
Error: `add-apt-repository` failed (exit 1): sudo: add-apt-repository: command not found
```

The same defect `C69` fixed for packages, one channel over: `Repositories::apply` asked the registry
whether an `apt` **backend exists** (it does; it is a registered manager) rather than whether `apt`
**runs here**. It asks `runs_here` now — the predicate the planner already uses before it plans a
package — so the line is a skip with a reason and the rest of the run happens.

### One unreadable schedule skips its own line instead of ending the phase

`shall sync` on a machine whose scheduler holds a registration Shall cannot read — a `cron.d` job
`adopt` wrote from a Debian image, typically — used to end the whole `schedules` phase at that line,
so a machine declaring six schedules placed none of them. That became a skip in `0.9.1`; what it did
not become was **one line's** skip, because the phase returned a single result for the whole file.

Now the rows are handed back individually: the unreadable registration is a `Skipped` row with its
reason, and the loop moves on to the next declaration. `shall apply schedule:<name>` for one line
prints the row and succeeds — for a one-line command the skip *is* the answer.

## [0.9.1] — 2026-12-09 — a fresh image installs, `unmanaged` says what `adopt` would take, and a manager is declared the way you said

### A line this machine cannot express is skipped, named, and the run carries on

`adopt` on a machine whose init is installed but not running — a container, mostly — writes the
`service:` and `schedule:` lines it finds, because that is what is true there and the file is for
the machines it travels to. On a fresh container, `sync` then answered
`shall-failure-class: unknown` and `systemctl`'s complaint about a bus nobody listens on, and ended
the run (`#295`).

The audit behind that fix found the real defect: one question with three answers. For a package
manager this machine does not have, Shall has always said *"the config is portable, not broken"* and
skipped. For `setting:` and `firewall:` it said the file was invalid. For `service:` it reported
success having placed nothing. Now every channel gives the first answer:

**A line this machine cannot express is a skipped line with a reason. The run continues and exits
0.** `service:` with no init running, `setting:` with no store, `firewall:` with no perimeter,
`schedule:` with no systemd — each is a `Skipped` row with its own heading, its own reason and its
own advice, and `shall check` keeps the line unplaceable rather than calling it converged.

Skipped rows are printed on every run, and how many is yours to choose:

```toml
[sync]
skipped = "count"   # default: heading, count, first ten rows, "… and N more"
                    # "all"  every row with its reason
                    # "none" the headings and their counts only
```

`--skipped` shows every row for one run and `--no-skipped` shows only the counts; both win over the
key. A `[sync] continue_past` list may no longer name `unplaceable` — a skip is not a failure, so
there is nothing to carry past, and the name is refused at load rather than ignored.

### `check unmanaged` reports everything `adopt` would write, not just packages and links

`shall check unmanaged` is defined as *what `adopt` would adopt*, and it answered from packages
and links alone. So a machine whose only finding was a repository, a changed setting, a firewall
rule or a schedule was told *"Nothing to adopt"* and exited 0 — while `shall adopt` wrote the
line (`#292`, `C65`). The empty sentence names all six kinds, each kind with something in it
gets its own heading and table in a fixed order, the summary row names the kinds it found, and
`check --json` carries `unmanaged` as the total plus one key per kind.

### A fresh image's empty package index no longer costs you the line you just wrote

Every Debian and Ubuntu cloud image boots with `/var/lib/apt/lists` empty, and apt answers a name
in that state with the same words it uses for a package that does not exist:
`E: Unable to locate package hello`. Shall read that as an absent name, classed it permanent, and
`shall apply apt:hello -y` took the line back out of your file and told you a retry would fail the
same way. One `apt update` would have installed it.

An absent verdict from a manager whose installs come out of a local index — apt, dnf, pacman,
apk — now earns that manager one index refresh per run and one second attempt, and only a refusal
after the refresh withdraws the line (`#293`, `C64`). A refresh that cannot run — an offline
machine, a mirror that is down — proves nothing about the name, so the line is kept and the
failure says it is worth retrying. The refresh is run as the same user as the install, is not
counted against `retries`, and is not repeated for the second package that hits it.

### A shell framework is declared the way you said, and a checkout says which commit it is

`adopt` found ten frameworks and version managers by their directory and then had one answer for
all of them: a `clone:` line when the checkout was clean and from a forge a line could name, and a
sentence otherwise. `rustup`, `sdkman` and `fnm` are not checkouts at all, so nothing could declare
them; and a `clone:` that tracks a branch reproduces the same *shape* a year later rather than the
same code (`#215`, `C66`).

`[adopt]` now decides, per manager if you like: `checkout` (a `clone:` line, the default),
`package:<backend>` (`cargo:rustup`), `script:<path>` (an `exec:` line naming a script your config
repo carries) or `report`. A `clone:` line carries `@rev=<sha>` — the commit that was there, which
`sync` fetches and checks out — or an explicit `@rev=latest` when the branch is the intent. And
when a checkout cannot be honoured, `[adopt] dirty_checkout` (or `@on-dirty=` on the line) says
what to do: report it, declare it anyway, or run a script **you** supply in that directory and
then declare it. A checkout with work in it is never moved and never removed, whatever the line
says.

## [0.9.1-rc1] — 2026-12-08 — the candidate the rehearsal installed

The release candidate this version was cut from; what it changed is under `[0.9.1]` above. It keeps
a dated entry because a tag exists for it, and II.18 does not allow a tag without one.

## [0.9.0] — 2026-12-08 — adopt the machine you have, export it as a script, and a promise `check` keeps

**`0.8.0` made Shall installable. It could still only converge a file somebody had written by
hand, and there were two ways to produce that file: write it, or nothing.** That is the one gap
standing between this project and its point — take the laptop you are sitting at, and get the
laptop you want — and `0.9.0` closes it from both ends. `adopt` reads the machine and offers a
declaration; `export` writes a declaration back out as a standalone script, so a machine can be
reproduced by something that has never heard of Shall.

Between the two, more than 460 commits. What follows is what a user notices, then the fixes grouped by what
they protect.

### `adopt` finds the dotfiles you already keep in a repository

A machine configured by `stow`, chezmoi or a shell script for years no longer has to be re-declared
from memory. The evidence is deliberately one thing: **a symlink whose target is inside a git
working tree**. `.git` is looked for by walking up from the canonical target — a directory in a
plain clone, a file in a worktree or a submodule — and the roots scanned are `$HOME` one level
deep, then `~/.config`, `~/.local/share` and `~/.ssh` two levels deep, never descending into a
link.

Everything else in a home directory is not evidence. A plain file is an application's output, not a
decision, and so are its age, its size and its being edited recently. A link whose target is inside
`$HOME` is a rearrangement (`~/.config/x -> ~/.local/state/x` points at nothing a second machine
could reproduce), and a broken link declares nothing at all. `~/.cache`, `~/.local/share/Trash`
and a plugin manager's own tree are state, not declarations, and are skipped by name.

The line it writes is a `link:` with a `~` target and an absolute source, spelled by the grammar's
own round trip rather than by a second `format!`, and it lands in the manifest's own *files you
link into a repository* section. `check unmanaged` reports the same set without adopting it, so
"what would you take?" is a question you can ask before `sync` acts on the answer. **II.95.**

### `export` writes a script that reproduces a machine, from the machine or from the files

Two sources and one artifact. `--from-scan` reads what this machine actually has; `--from-declaration`
reads what the config files say; both write a bash script a machine can run with no Shall on it.

The interesting half is the refusal. **Formats are not equally expressive** — a shell script cannot
express a version pinned by a manager, and a NixOS module cannot write a `gsettings` key — so
`export` refuses by default, names every line the format cannot carry with the file and line it came
from, and exits **2**. A script that silently covers 80% of a machine reads as "this reproduces my
machine" while it does not. Three rules make a partial artifact possible without making a lie
possible:

- **`@export=no` on a line is the opt-out**, in the file, where the line lives — not a flag. An
  opted-out line is still a live declaration: `sync` applies it, `check` reports on it, only the
  export does not have to be able to say it. This is what makes a Nix export possible on a machine
  whose one unsayable key is marked once instead of worked around in the exporter.
- **`--best-effort` is the only road to a partial script**, and it says so twice: a warning on
  stderr *and* a comment in the script where the omission sits. The file is written and the exit is
  still **2**.
- **A declared removal reaches the script as a removal.** `absent:` lines are not silently dropped
  — and a backend this host's registry does not hold is a **named hole**, not a silence, because an
  artifact that describes a different machine than the one in front of you is the worst possible
  export. **II.94, II.97.**

### `invariant:` — the promise no `sync` can converge, and `check` measures anyway

Some facts about a machine are expensive and unrecoverable and are not packages: a library, a photo
archive, a keyring backup. Nothing in Shall could declare "this path must be mirrored off-box", so
the day the disk died `check` had nothing to say.

`invariant:NAME @path=…,backed-by=ADAPTER:TARGET,max-age=N` is that declaration, and it is
deliberately outside everything else in the grammar: no phase, no placement, no ledger row, nothing
to undo. `check durability` answers it, and **the answer comes from the backup tool's own listing,
never from a receipt Shall wrote** — a receipt reports the copy it made just as confidently on the
machine whose repository password expired three weeks ago. Three failures are never merged: a copy
older than `@max-age`, no copy at all, and **nothing on this machine could answer**. The last is
reported with its reason and is never a pass; a promise nothing checked is the only outcome this
section must never print green.

`restic` is the only shipped adapter, and that is the point rather than a shortcoming: a row must be
able to say *which paths a copy covers*, and `borg`'s listing names archives and times and never
paths, while `timeshift` excludes `/home` unless it was configured otherwise. A row for either
would turn "a copy exists" into a guess about a repository nobody looked inside. **II.93.**

### A bare tool name is installed only as far as `[declare] install` allows

`rg` with no `backend:` prefix is a declaration of a tool the machine may not have. `ask` (the
default), `always` and `never` are the three answers, and the shape is three-way because a flag can
only say one of them: `--yes` answers "do it without asking", and nothing a command line carries
means "and do not even do it". A machine mirroring another machine's intent and a CI image that
installs whatever it names are both ordinary and need opposite answers to the same prompt.

**`never` outranks `--yes`**, and the refusal names the setting that declined and how to change it —
a fact a person wrote months ago and will not remember. A decline leaves the declaration in the file
and the package owed, and **a decline by policy is a warning and exit 0; a decline by a person is
exit 1**. The distinction is the source of the answer, not the size of the shortfall. And every
reconcile reads the policy, including `watch`, which is the run that most needs the answer its owner
wrote down because it cannot put the question to anybody. **II.91, II.92.**

### Content modes: a `link:` that writes instead of pointing

`link:` lines now carry at most one content mode, in precedence order: inline `@content=`, a
`@template=true` source rendered with the machine's facts (`OS`, `ARCH`, `USER`, `HOSTNAME`,
`HOME`, `FAMILY`), a `@decrypt=` source, or a plain symlink. A line naming two is refused by the
grammar. `check` reads a rendered template back *rendered* — a destination holding the raw source is
drift, not `unverifiable` — and only the plain mode places a symlink, because the managed modes
compare bytes.

Secrets compose into that: a template can carry a decrypted value, so a generated config is not the
one thing that has to be copied by hand. **And a secret never gets a backup**, because `backup_once`
exists so a user is not silently robbed of a file they hand-wrote, and a plaintext copy under the
ordinary umask beside a `0600` file is a worse robbery.

### Session protection runs on every platform now

A package a live shell is holding must not be planned for removal. That worked on Linux and nowhere
else: without `/proc`, `pid_alive` answered "dead", and **`procfs` said "not alive" rather than "I
cannot tell"** — the difference between a wrong answer and no answer. It is now answered per
platform, and a **pid no platform can hold is not a process**: on macOS `kill(-1, 0)` is *every*
process, so a negative or above-`i32::MAX` pid used to keep a killed session's packages protected
for ever.

Two more of the same family: a stale session stops protecting and reaps nothing, and a closed stdout
is an exit rather than a silent success — the broken-pipe hook used to report success and skip every
destructor, so a `sync` interrupted by a closed pipe left the transaction unrolled-back.

### What it no longer touches

- **A download no longer truncates a live `PATH` binary before the bytes arrive** (`#75`). The
  file was opened for writing where it stood, so an interrupted download left a working tool
  emptied.
- **The secret-in-repo guard resolves symlinks in the path before it answers** (`#76`), so a link
  parent no longer walks around it.
- **A zip's unpacked-size sum cannot wrap past the bomb bound** (`#86`), and **a JSON
  external-vars file with a BOM or a banner is still read** (`#83`).
- **`--config` naming a file that does not exist is a mistake, not a preference-free run**
  (`#154`). A one-character typo used to apply no preferences at all, silently.
- **A schedule's `run` may not name the program**, so the unit Shall provisions is one that can
  actually work, and a schedule the files stopped declaring is taken off the machine (`#158`).
  `schedule.log` rotation runs under its own lock, so a concurrent run can no longer delete the log
  the other one just rotated (`#149`). And a removal that is refused now names the cure — elevation
  — instead of failing every `sync` on the machine with an `Io` error about a task the running
  config never declared (`#173`).

### What it says

- **Refusal and rollback messages print an em dash, not its cp1252 round trip** (`#144`). What a
  reader used to get is worth quoting, because it is what the gate now refuses:

  > mojibake-citation: â€”

  An em dash whose bytes were re-read as cp1252 and saved back — a refusal showing punctuation nobody
  typed. The class is gated rather than the strings, so the next message that gets saved through
  the wrong encoding is caught wherever it lands, not the five that were known.
- **Every `preferences.toml` error stops saying "the key no longer exists, delete the line"**
  (`#146`) — that is the right sentence for a key that is gone and the wrong one for a type error or
  a duplicate key. The parser is asked what went wrong instead of being spoken for.
- **A non-UTF-8 argument no longer panics**, and a shim can forward one to its target (`#147`).
- **A checkout with CRLF line endings still passes the review gates** (`#156`), and the gates run
  where they are checked (`#155`, `#159`) — bare `bash` on Windows resolves to WSL's System32
  launcher, which has no distro and emits UTF-16.

### The suite, and the gates that say it is green

This is the largest single body of work in the release, and it is invisible to a user on purpose.

- **Every `src/` file has a home in `tests/`** (`#120`), one target, module for module.
- **141 tests asserted from an empty string they never wrote** (`#162`). A fixture that cannot
  reach the product sees the fall-through value, and the assertion passes on nothing. Every one of
  them now states what its machine holds.
- **`grep_ok` scored a crashed command as a PASS when its last line matched** (`#157`), across 105
  call sites; the integration harness had roughly half its checks unable to see the product absent
  (`#39`), and two oracles that could not fail (`#40`). A check that names an effect is now followed
  by a look for that effect (`#85`).
- **The mutation gate can no longer report a mutant caught when nothing caught it** (`#116`), and
  the guards around the sync engine's safety checks, the data lock's contention detection, and the
  removal guard's undo door are pinned (`#117`, `#118`, `#115`, `#122`).
- **Budgets measure cost rather than the machine's mood**: the startup budget is a ratio of the
  host's own pace (`#143`), the registry budget is not load-sensitive (`#123`), and a mutant's
  timeout is derived from a contended baseline (`#141`).
- **A crash in CI names itself** (`#102`), a harness section that stops running is visible (`#99`),
  and an upstream 5xx is no longer scored as a product defect and then as lost coverage (`#139`).

### Windows and macOS stop being second-class in the checks

The suite compiles for Windows (`#168`), and the tests that were silently asserting the *Linux*
program — a snapshot stub, a service stub, a hand-written `powershell`-or-`sh` switch — now ask the
product which program it would run (`#174`, `#175`, `#177`). That is the difference between a test
that proves a behaviour and a test that proves a string: `MockExecutor` fails on a stub nobody
matched, and every one of those fixtures was registering a response for a program the platform would
never invoke.

Thirty-four Windows tests and twenty-one macOS tests were fixed this way, in five families, and each
family is named in `PLAN.md` rather than absorbed into one line. The last four on macOS were the
opposite defect in the same place: an `absent:` line for a backend the host's registry does not hold
used to drop silently, so the export wrote an artifact describing a different machine than the one in
front of it.

### `clone:` — a checkout is a declaration

A shell framework or a version manager is a git checkout in `$HOME` (oh-my-zsh, zinit, nvm,
pyenv), and until now no line could say so: `adopt` found them and a rebuilt machine did not have
them (`#215`).

    clone:github:ohmyzsh/ohmyzsh @dir=.oh-my-zsh

**The destination is part of the key**, because the same repository cloned twice is two
resources. Shall removes only a checkout it cloned, and **a teardown keeps what is yours**: a
checkout holding untracked files, local commits or stashes is refused rather than deleted.

### `adopt`, after the audit

- **A second `adopt` writes the manifest the first one wrote.** The first run's ledger rows were
  counted as "already managed", so a second run that found anything new dropped the earlier
  packages from `modules/adopted.txt` and the next `sync` removed them.
- **It leaves out the services the operating system starts for itself**: the Windows services that
  start on demand (`#267`), and on macOS every `com.apple.*` job, by prefix rather than by a list of
  six names a newer macOS outgrew (`#216`). `--all-services` still takes them.
- **macOS offers its settings from the domains the ruling names** (`#213`).
- **`--user-added` works**: it subtracts the repositories the distribution ships, from a table keyed
  by family, and refuses by name where no table can be right (`#214`).

### Repositories are one field, read the way each manager prints them

The seven repository kinds became one `repo:` field (`#252`). A `repo:` line can carry the address
its manager prints, not just a name; apt and dnf report the repositories they keep in files; gem,
apk and zypper listings are read as those tools really print them; a line is added once and
removed whole (`#235`). `plan` and `check` ask the same listing `sync` asks, so the three no longer
disagree about what is configured.

### Smaller things a user sees

- **A withdrawal takes back everything it wrote**: the line, the emptied `imperative` module and
  its `use` line, and the bare-name lock entry (`#287`). A command that *failed* used to leave an
  empty module wired into the profile.
- **`heal` leaves a record in `shall history`** (`#188`, `#189`), so a package it reinstalled
  overnight is on the timeline.
- **`apply` counts what `plan` would change** (`#234`), not every declaration it was not asked
  about, and a written plan names the verb that runs it: `execute` (`#232`).
- **A schedule is refused before anything is written** when there is no systemd user manager to
  run it (an OpenRC host, an SSH session with no user bus), and the refusal names the schedule.
  It used to leave unit files nothing would fire, behind "Failed to spawn systemctl".
- **An install either commits once or removes its staging tree**, and links and modes survive it
  (`#230`, `#236`, `#237`); `@download_only` commits at all.
- **When `retry` gives up it says whether it was the mirror or the build**, a signal exits
  `128+signal` on macOS too, and every grammar refusal carries one "Configuration error" label and
  keeps its lines (`#250`, `#251`).
- **The release publishes `SHA256SUMS`**, and both installers look their row up by asset name, so
  the checksum check they always claimed now runs (`#281`).

### Install it

```text
curl -fsSL https://raw.githubusercontent.com/SYKhayyat/Shall/HEAD/scripts/install.sh | sh
# Windows, in PowerShell:
irm https://raw.githubusercontent.com/SYKhayyat/Shall/HEAD/scripts/install.ps1 | iex
```

## [0.8.0] — 2026-08-18 — published binaries, NixOS as a system, and schedules that report

**The first release anyone can install without a Rust toolchain.** `0.7.0` named the rewrite in
this file and was never tagged, so no binary was ever published and `install.sh` compiled 448
crates on every machine that ran it. `0.8.0` was written up the same way a day earlier and was
about to repeat it — and the reason was not the missing tag. `ci.yml` listened for
`push: branches: [main]` and nothing else, so the release job's `if: refs/tags/v*` was gated on a
ref its own workflow could never be running under. A tag would have done nothing.

This is the one that ships: `shall-<target>` binaries for Linux on both architectures and both
libcs, both Apple architectures and x86_64 Windows — seven in all — and installers that download
them, run them, and fall back to a source build when what they downloaded will not start.

*What follows is a day's work on top of that write-up — the 2026-08-11 assessment's order, and
five things the assessment did not know about. All of them are in this release, which is why the
entry it was written for now carries them rather than sitting above an untagged number.*

### The Linux binary now runs on NixOS and Alpine, and the installers check that it does

`shall-x86_64-unknown-linux-gnu` is dynamically linked and needs a loader Alpine does not have
and NixOS replaces with a stub that refuses. Alpine is in the integration matrix, so a supported
platform's published binary could never have started — and both installers reported success
regardless, because neither ran what it downloaded.

- **`x86_64-unknown-linux-musl` is published, and x86_64 Linux installs take it.** Statically
  linked, so there is no interpreter to miss: the same artifact starts on Ubuntu, Alpine and
  NixOS. No source change was needed to build it.
- **`install.sh` and `install.ps1` run `--version` on what they downloaded** and fall back to a
  source build if it will not start. Slow and working beats fast and broken, and it covers hosts
  nobody has thought of rather than only these two.
- **`aarch64-unknown-linux-musl` is published too, so arm64 Linux stops building from
  source.** A Pi, a Graviton instance or an arm64 container used to compile 448 crates
  under fat LTO on hardware chosen for its power draw. Ubuntu has no aarch64 musl C
  cross-compiler and `mlua`/`xz2`/`zstd`/`zip` all vendor C, so the release builds this
  target through `cargo-zigbuild`. Seven published binaries now, not five.

### A `schedule:` is read back, and it carries four more options

Editing when a job runs, or what it runs, used to be reported as *nothing to do* by the very
`sync` that rewrote it. Provisioning was always idempotent, so the machine converged — it just
never said so, because `cron` and `run` are not part of a schedule's identity in the applied
ledger and the edited line looked like the line already recorded.

Shall now asks the scheduler. systemd and launchd keep files, so the whole unit Shall would write
is compared against the whole unit on disk; Windows Task Scheduler keeps none, so both sides are
reduced to a canonical form built from its own trigger XML. **A shape Shall did not write —
a trigger it does not recognise, a second trigger somebody added by hand, a query that could not
be answered — is reported as *cannot read back*, never as drift.** Calling it drift would rewrite
the task on every sync for ever and keep `check` red on something nobody can see.

Four new options, for machines that need them:

```text
schedule:nightly {
  cron       = 0 2 * * *
  run        = sync
  enabled    = true    # false provisions it and leaves it silent
  persistent = true    # run a firing the machine was switched off for
  jitter     = 30m     # spread a fleet out around the scheduled moment
  elevated   = false   # run at the highest privilege the account holds
}
```

No scheduler has all four, and Shall does not pretend otherwise: a `--user` systemd timer cannot
raise its own privilege, launchd has no randomised delay, and `schtasks` can set neither
`RandomDelay` nor `StartWhenAvailable`. **Each provisioner expresses what it can and refuses the
rest by name, before it writes anything.** An option you do not write is never refused and never
changes what the schedule does.

Two defects fell out of rendering the systemd unit in one place instead of two: an `@reboot` job
was written by overwriting the file the ordinary shape had just written, so it had no
`StandardOutput=` and its output went nowhere; and the check that a removal really removed the
schedule only asked about the timer, so it was vacuous for exactly the boot jobs that would
otherwise run again on the next boot.

### `nixos:` writes the system configuration

On NixOS, `nix profile install` sits outside the system generation, so Shall's declarations and
NixOS's own would be two descriptions of one machine. `nixos:ripgrep` puts the package where
NixOS reads it, and installing becomes a generation `nixos-rebuild --rollback` knows about.

```sh
nix:jq        # nix profile — the same on a Mac, on Ubuntu, on NixOS
nixos:jq      # environment.systemPackages, via a generated module and a rebuild
```

Shall renders `shall-packages.nix` from your modules and owns it outright, adds one `imports`
entry to `configuration.nix`, and runs `nixos-rebuild switch` once per sync. If the rebuild
fails, both files are put back. `[nixos] config_dir` and `manage_imports` configure it, and an
absent import is refused rather than warned about — without it nothing declared would take
effect and the rebuild would report success over an unchanged machine.

`shall export --format nix` emits the same module for `nix:` and `nixos:` packages together.

### On NixOS, `service:` and `firewall:` are system configuration too

Packages were the half that shipped first. `service:nginx` used to reach `systemctl enable`,
which writes into a tree the next `nixos-rebuild switch` regenerates — including the rebuild
Shall runs one line later when a `nixos:` package changes. And there is no `ufw` on a NixOS box
at all, so a machine declaring `firewall:22/tcp` failed its whole sync looking for one.

Both go into the same generated module now, and one rebuild applies them beside the packages:

```
service:nginx                   ->  services.nginx.enable = true;
service:telnet @status=stopped  ->  services.telnet.enable = false;
firewall:22/tcp                 ->  networking.firewall.allowedTCPPorts = [ 22 ];
firewall:53/udp                 ->  networking.firewall.allowedUDPPorts = [ 53 ];
firewall:default/incoming       ->  networking.firewall.enable = true;
```

**State is declared; a transition is performed.** `@enabled=` and `@status=running|stopped` are
the enable attribute. `@status=restarted` is not a state any attribute can express, so it still
goes to the init — with the enablement trimmed off, because two owners of one enablement is the
problem this fixes.

A line NixOS cannot express is refused by name rather than approximated: `@enabled=false` with
`@status=running`, one service declared both ways across two modules, `firewall:default/outgoing`
(`networking.firewall` filters incoming traffic), and a default policy that is neither `deny` nor
`allow`. The SSH lockout check, the removal guard and the change ceiling all run on this path —
a port dropped from `allowedTCPPorts` closes on rebuild exactly as `ufw delete` closes it. And a
rebuild is skipped entirely when the generated file would be unchanged.

### `lock` and `unlock` take a list of nine kinds, not one of three axes

`shall lock` froze three things and there was no way to ask for less than one of them. The
vocabulary is now nine kinds in three groups, and the same words work on the command line, in
`--except`, and in `preferences.toml`.

```sh
shall lock exec,hooks                          # a list of kinds
shall lock everything --except versions:cargo  # everything, minus one manager's pins
shall lock versions:apt curl                   # apt's curl, and not cargo's
shall lock hooks:after_install                 # one hook, across every package
shall unlock --list                            # every entry, under its own kind
```

- The groups are `everything`, `packages` (`versions`, `backends`) and `scripts` (`hooks`,
  `events`, `adapters`, `exec`, `generate`, `health`, `vars`). Approving all seven script kinds
  to approve one was never a limitation of the ledger — each already had its own identity in
  `locks/hooks.toml`. It was a limitation of the word.
- `kind:qualifier` narrows below the kind. Four kinds divide (`versions`, `backends`, `hooks`,
  `events`); the other five are flat sets whose granularity is the item's own name, and asking
  for a sub-category there is refused with what to type instead, rather than silently matching
  everything.
- **`--backend` is gone from these two verbs.** The manager belongs in the word because an
  exclusion is a *list*, and "everything except cargo's pins" has no spelling as a flag. It
  cannot be a bare word either: `apt:apt` is a real package on every Debian machine, so
  `lock versions apt` has to keep meaning the package.
- `[lock] freeze` and `[lock] except` narrow what a bare `lock` freezes, in exactly those words;
  `[lock] versions` names which managers get pins; `[lock] replay` says whether an ordinary
  `sync` installs the recorded versions — which was hardcoded, so the only way to decline it was
  `--upgrade` on every invocation for ever. A `[lock]` block that will not parse freezes
  everything and says so, and `shall check config` now reads the same parser so the mistake is
  findable before the run that trips over it.
- Fixed on the way: `unlock backends:cargo` would have cleared **every** manager's recorded
  resolution, an undo wider than the thing it undid.
- **A manager pin that a sync cannot satisfy now explains itself.** When an install fails on a
  version that `locks/versions.json` recorded, the failure names the file, says Shall wrote the
  number, and gives the four ways out. Derived from disk at the moment of failure rather than
  from a provenance bit on the spec, and withheld when the manager's complaint does not quote
  the pin — so a dead mirror is never blamed on a lockfile.

### `upgrade` no longer runs every step, and a step can wait for a big enough run

- **`shall upgrade curl` used to fire every `@on=upgrade` step**, firmware included. A narrowed
  upgrade — named packages, `--backend`, `--security`, `--canary`, or a profile/module scope —
  now runs no steps unless asked. `--steps` and `--no-steps` reach both answers explicitly.
- **`@after=N` on an `exec:` line** runs the step only on a run that actually moved at least N
  packages: `exec:./firmware.sh @on=upgrade @after=5`. `@after=0` is refused rather than read as
  "always" — a threshold of nothing means the author meant something else.
- The native whole-system path (`apt upgrade` and friends) reports no per-package count, so it
  answers **unknown**, not zero, and unknown runs the step. Skipping a firmware step after the
  run that moves the most would be the wrong direction to be wrong in.

### A `setting:` is read back, so a sync that changes one says so

`check` and `plan` called every `setting:` line *unverifiable*, and unverifiable places — so a
converged machine reported work it would not do, a settled key was written on every sync for
ever, and a sync that genuinely changed a registry value printed `already up to date`. The
reason given was that the store has no "current value" command; every row in
`setting_stores.toml` carries `read`, a row whose `read` is empty is refused at load, and the
installer had been calling exactly that pair all along.

The probe and the installer now ask one function. A read only counts if it **exits clean**: a
schema the store does not know, a hive this account cannot open, or a `@scope=system` line
against a store with no machine-wide commands stays unverifiable and is never reported as drift.

### A bare name resolves on a manager whose names are qualified

`Searchable::lookup` compared the name a user typed against the name a manager's search printed.
That is right for every manager but Portage, whose names are `category/name`: `emerge --search
jq` prints `app-misc/jq`, `dev-python/jq` and `app-emacs/jq-mode`, so the comparison could never
be true and **no bare name resolved on that manager at all** — `shall install jq` on Gentoo
answered *"no package manager this line accepts has `jq`"* while `emerge` was printing three
packages called jq (`J8`).

- **A backend declares that its names are qualified.** `emerge` is the only one that does; the
  default is the exact-name rule every other manager wants, and an exact name still wins wherever
  it exists.
- **One matching atom resolves, and the plan names the atom** — so the declaration, what comes
  back from `qlist -I` and the argv that reaches Portage are one string.
- **More than one is refused, listing them all.** Portage refuses the same bare `emerge jq`
  itself; picking the first would choose out of a list the manager declined to choose from, and
  the wrong one would install and report success.
- **The lock freezes the manager, never the atom.** `locks/bare.HOST.toml` records which manager
  answered, because that is a choice between managers; the atom is not a choice and is re-read
  each run from the backend that owns it, so a second sync cannot plan `emerge:jq` off a lock the
  first one wrote.

Stripping the category the way `pacman`'s parser does was rejected, and for a reason specific to
this manager: the stripped name resolves and then fails at Portage, and it never matches `qlist
-I`, so every sync would plan an install over a package that is already there.

### An AUR package is named under a manager that can put it back

`pacman`, `yay` and `paru` are three clients of one database, and the row that survives the
collapse used to be pacman's always. That is right for removal and wrong for a manifest: pacman
removes an AUR package and cannot reinstall it, so `pacman:<aur package>` is a line you cannot
delete and add back. The owner now speaks for the packages its repositories supply and the
helper speaks for the rest, told apart by `pacman -Qmq` — asked once per run, and only on a
machine that has both. `adopt`, `list`, the undeclared crawl and `uninstall --absent` all read
the same answer.

### Two commands now return an exit code they did not

- **`shall plan` exits `2` when the plan it wrote is not empty.** It answers the question `check`
  answers *and* writes the artifact a script consumes, so a pipeline that branches on drift
  reaches for it — and it returned `0` every time, including while printing `1 install(s), 0
  removal(s)` on the line above. The condition is `check`'s condition, over the same quantities,
  because two readings of one machine that disagree is the defect this repository keeps paying
  for. `shall list --outdated` is deliberately unchanged: a listing's subject is inventory rather
  than a verdict.
- **`shall sync` exits `1` when a declaration could not be acted on**, counted per declaration so
  a partial skip is caught. It warned and returned `Exit::Converged`, which matters most where
  nobody reads warnings: `sudo` ships `secure_path` without `~/.cargo/bin`, `~/.bun/bin` or
  `~/.local/bin`, so an unattended sync could install none of what it was asked for and report
  success — while `shall check`, on the same state one line later, reported drift and exited 2.
  A *removal* the guard declines is not this: that is the guard working, and it is the ordinary
  state of every adopted machine. The two used to share one list and are now distinct in the type.

### `@sandbox` says so when it cannot confine

- **It ran the command unconfined and mentioned it at `debug`.** On a Linux host without `bwrap`,
  `shall run -p pkg@sandbox -- cmd` executed with an unmodified environment; the one
  user-visible warning was on a branch that could not be reached, because the predicate in front
  of it (`bwrap_available() || fallback_allowed`) had already folded the condition in and was a
  constant `true` under the default. The fallback logged *"Falling back to PATH isolation"* over
  a bare command that isolated nothing.
- **The permission stays; the silence goes.** `sandbox.fallback_allowed` still defaults to `true`
  — a user who asked for confinement on a host that cannot provide it is owed the fact, not a
  program that decides on their behalf that they may not proceed. Every unconfined run is now
  announced at `warn!` before the command starts, and one function (`Sandbox::decide`) answers
  the question for `run`, `shell` and `wrap` so they cannot disagree.
- **`sandbox.require_bwrap` now does what its documentation always said.** It was declared,
  defaulted, serialised and **read by nothing**, while its Windows twin was wired — so an
  administrator who wrote it got byte-for-byte the same unconfined run. It is read, and it
  outranks `fallback_allowed`.

### An option written straight after a value is no longer swallowed

- **`cargo:ripgrep@version=1.0.0@hold` parsed as one package at version `1.0.0@hold`, with no
  hold, and said nothing.** The refusal for this existed and required a space before the `@`, so
  the same text was accepted or refused by how it was typed. All ten bare flags went the same
  way — including `@sandbox`, which decides whether a command is confined, and `@system`, which
  decides whether a package is written into the environment the OS owns.
- Values that legitimately carry an `@` stay legal: `@requires=@angular/cli`,
  `@source=github:owner/repo@v2` and semver build metadata like `@version=1.2.3+build@7`.

### `check` no longer loses one kind of drift by finding another

- **One skipped declaration erased every other kind.** The skip arm was matched before the counts
  arm, so a machine with one skip and any amount of real pending work reported the skip and
  nothing else — and a declared `link:` missing from disk vanished from the JSON as well as the
  prose, because `place`/`undo` had no key in `counts` and existed only inside the summary
  sentence that arm replaced. The row is built by appending what is true, and every quantity the
  prose can mention has a key beside it.

### `sync --dry-run` asks the guard the question `sync` asks

- **The rehearsal reported `install 0  remove 13`, exit 0, nothing protected; the same command
  without the flag exited 3 and named ten protected packages.** `plan` had it right over
  identical state the whole time, which is what made this a defect rather than a missing feature.
  The dry run now calls the same `preview_refusals` `plan` calls.

### A backend says whether it has ever met its manager

- **`check health` marks a backend no harness has ever driven** as `(unproven — no harness has
  run it)`. 62 backends ship and a substantial minority have never completed a real install →
  list → binary-on-PATH → remove anywhere; a user could not tell those from the ones with a
  lifecycle behind them, because they were listed side by side in the same words. The reasons
  live in `src/backends/proving.rs` and the coverage gate reads that table rather than its own
  copy of it.

### The project is called Shall

- **It was LiNix.** Everything that carried the old name moved with it: the binary and the crate
  are `shall`, the config directory is `~/.config/shall`, the machine file is
  `/etc/shall/machine.toml`, every environment variable took the `SHALL_` prefix, the release
  assets are `shall-<target>`, and the hook files dropped into `/etc/pacman.d/`, the zypp plugin
  directory and `/etc/sudoers.d/` are named `shall`.
- **Nothing was ever published under the old name.** No tag, no release, no crates.io entry — so
  there is no installed binary anywhere that needs replacing, and this entry is a rename rather
  than a migration.
- **The old paths are not read.** A config directory left at `~/.config/linix` is not found and
  not fallen back to; move it. P2 applies to a name exactly as it applies to a file format, and a
  dual lookup added here would only need deleting later.

### `watch` no longer disables the rest of the CLI

- **A command whose duration is a person's or a loop's takes the data lock at the write, not for
  its run.** `Commands` now answers `LockScope::Reader`, `Writer` or `Deferred`, exhaustively, so
  the next unbounded verb does not compile until it says which it is. `watch` was a whole-run
  writer and never returns — so for as long as the documented GitOps daemon was up, every writing
  Shall command on that machine waited 120 seconds and then failed, including `shall install` and
  the `hook-reconcile` a hand-typed `apt install` fires. `shell` (an interactive `$SHELL`) and
  `run` (a command Shall does not own) were the same shape. This bug had already been found and
  fixed three times, for `edit`, `fleet` and `history`, each time for one verb.

### `@hold=true` in a manifest now holds

- **It was read by nothing.** The option is in `PACKAGE_OPTION_KEYS`, the grammar refuses it
  beside `@version` as a contradiction, and II.2 documents it — and the only writer of the held
  set was the imperative `shall hold`, so a declaration carrying it parsed, validated, and did
  nothing at all. Found by making `tests/grade6_option_edit_reaches_the_machine_tests.rs`
  table-driven over `PACKAGE_OPTION_KEYS` itself: every one of the 24 keys now declares where its
  value ends up, and the six that are read only while installing are a confession under a ceiling.
- **There were four readers of the hold set, not two, and a file-level check saw two.**
  `upgrade --security` copied the ledger into a closure of its own, so it matched no grep for the
  ledger's readers and silently remediated a package the manifest had frozen — a change to a
  declared package, against the declaration. The "holds are not enforced by a native whole-system
  upgrade" note counted the ledger, so somebody whose holds were all declared was told nothing.
  And `shall hold` with no arguments — the command whose entire job is *tell me what is held* —
  answered `No packages are held.` over a manifest holding three. `app::holds::Holds` is the
  union now, no other module may reach the ledger at all, and the listing says which command
  releases each hold, because the two are released differently.

### Hooks, and the answers Shall gives about a machine

- **All three hook subcommands stand down when Shall started the manager.** The guard matched
  `hook-reconcile` alone — what apt, dnf, zypper, apk, xbps, portage and eopkg invoke. It did not
  match `hook-record`, which is what Shall installs as pacman's `PostTransaction` hook, so every
  pacman transaction inside a sync waited the full 120-second lock timeout in silence and lost
  the record anyway. It is a property of the command now, not a third match arm.
- **A resolve that failed is no longer reported as a machine that lacks the package.** `info
  cargo:ripgrep` on a host whose `priority` does not list cargo printed *"is not installed on
  this machine"* at exit 0 — a claim about the user's computer, arrived at by discarding an
  error. Same class fixed one call further on in `list --outdated`, which printed *"Everything is
  up to date"* over a manager whose registry was down.
- **A sudo refusal is remembered.** The success was cached and the failure was not, so a verb
  that continues past a failing backend re-spent the 120-second password bound per manager — the
  two 900-second wedges the `tools` nightly reported every night.

### Argv, output and the gates

- **Four terminator rows replaced inferences with measurements** (`winget`, `choco`, `launchctl`
  now terminate; `stack` does not). The differential probe disagreed with all four; `stack` was
  the unsafe direction, where Shall was passing a `--` the tool reads as a package name.
- **Nothing writes ANSI escapes into a pipe.** The tracing subscriber never asked whether stderr
  was a terminal, and `TERM=dumb` was honoured by nothing.
- **CI has a concurrency group**, and — the half nobody had looked at — **it listens for tag
  pushes**. Without `tags: [ 'v*' ]` the release job was gated on a ref its workflow could never
  be running under, so the two releases this file has named could not have been published even
  with a tag.
- **`unzip` is in five container images.** bun's installer needs it and `|| true` hid that.
- **The fan-out commands have a budget at last.** `list`, `search`, `check` and `adopt` carry no
  ceiling in seconds and correctly so, but `--timings` has computed the overlap ratio and the
  wave count since it was written and nothing read either. A change that serialises the fan-out
  now fails a test instead of staying inside a budget of `None` for ever.

### Guard

- **A removal ceiling per kind, and one over every change** (`N8`). `max_port_closures`
  (default 20) splits ports out of `max_extra_removals`; `max_total_changes` (default 0, off)
  counts everything one command does — installs and upgrades, removals of every kind, resources
  written, ports opened and closed. A refusal now names every ceiling it hit rather than the
  first, and `shall protected` prints all five instead of `max_removals` alone.

- **A mass-change message names the flag the run actually passed** (`J9`). `max_total_changes`
  counts every change a command makes, so either mass flag answers it — but both places that
  talked about it were written as though only `--allow-mass-removal` existed. A run of `sync
  --allow-mass-install` was told *"the removal count for 'sync' was allowed by
  `--allow-mass-removal`"*: a ceiling it had not cleared, a flag it had not passed, and a removal
  on a run that removed nothing. The line is read off the run now, and the total's refusal offers
  both flags rather than telling a run made of installs to authorize mass deletion. The per-kind
  refusals still offer the removal flag alone, because `max_removals`, `max_extra_removals` and
  `max_port_closures` answer to that one and no other.

### Other package managers, and the processes Shall starts

*Both found by the arch integration leg, which kills Shall mid-sync on purpose and then asks the
machine to converge. It could not, twice, for two different reasons — and neither was about the
crash.*

- **Shall waits for another package manager instead of failing at it** (`Q51`). An `apt upgrade`
  in your other terminal, an unattended-upgrade timer, a GUI updater: `shall sync` used to retry
  four times over about three and a half seconds and then say *"this is not the transient failure
  its output looks like"* — which was false in exactly that case. It now asks the machine which
  of three states the lock is in and does the matching thing: **wait** for a live holder,
  announcing who it is; **fail at once and name `shall heal`** for a lock left behind by a killed
  run, because waiting on that never ends; **back off as before** if the holder let go in
  between. Bounded by `manager_lock_wait_secs` (default 300, `0` to opt out), as one budget
  across the whole retry loop. Nothing is scanned unless the manager already said the word, so a
  successful install costs nothing.
- **`heal` waits for a manager that is still finishing before deciding its lock is stale.** It
  surveyed once at the top, correctly left a lock alone because a manager was alive, and then
  watched that manager — an orphan of the run it was called to recover — exit during the
  recovery. The lock went stale after the only step that could clear it had run, so `heal` ended
  by advising you to run `heal`.
- **`pacman` and `yay` no longer fight each other.** Backends that drive the same manager took
  their own exclusive locks — an ordinary Arch config with repos from one and the AUR from the
  other ran them concurrently and let `db.lck` arbitrate, which it does by failing whichever
  lost. Same for `apt`/`apt-get` and `dnf`/`yum`/`microdnf`.
- **A package manager is asked to stop before it is killed** (`Q52`). `kill_on_drop` and the idle
  timeout were SIGKILL, which cannot be caught — so a manager Shall stopped never rolled its
  transaction back or unlinked its lock, and Shall was manufacturing the wedged machine `heal`
  exists to repair. Worse, Shall's child is usually `sudo`: SIGKILL killed `sudo` and left the
  real manager running as root with its parent gone. Now SIGTERM, a grace period, then SIGKILL
  only for a child that will not go.
- **Seventeen places that started a process now own it.** Dropping a future that awaits a command
  does not kill it — the process is detached — so a `generate:` command outlived the sync that
  asked for it, a hook outlived the node that fired it, and a secret decrypt outlived its own
  timeout under a comment promising it would not. None of them was bounded either. Everything now
  goes through one of three doors, and a test fails the build on a new one that does not. Ten of
  the seventeen were found by that test on its first run, not by reading.
- **Blocking waits no longer park a runtime worker.** A confirmation prompt, the history and
  preview TUIs, `git` after every sync, a `--help` probe, an external `vars` provider, and the
  data-directory lock's two-minute poll each held a thread for their whole duration.

### A `dnf` failure that read as success

- **`dnf` reported success over a transaction that never happened** (`S83`). `dnf check-update`
  exits 100 when it *finds* updates, so Shall rightly forgives that code — but with no failure
  phrasing able to contradict it, every dnf run ending on 100 read as a success, including one
  that did nothing. It is the same defect that once let choco's 3010 stand over an install that
  installed no package. Fixed by giving dnf its own words, measured in the Fedora image rather
  than guessed: `Failed to resolve the transaction`.
- **The gate that should have caught it was only ever pointed at Windows.** It walked the
  backends that register on the machine running the test, so it audited choco, winget and scoop —
  and never apt, dnf or pacman. It now walks the policy table, so all eighteen managers are
  audited on every platform.

### Supply chain

- **Every dependency is at its current release, majors included.** Ten Dependabot proposals in
  one pass: the sixteen-crate minor group (tokio 1.53, clap 4.6.6, regex 1.13, serde 1.0.229 and
  the rest), four crate majors — `thiserror` 1→2, `mlua` 0.9→0.12, `zstd` 0.11→0.13, `cron`
  0.12→0.17 — and five GitHub Actions: `checkout` v4→v7, `cache` v4→v6, `upload-artifact` v4→v7,
  `download-artifact` v4→v8, `action-gh-release` v2→v3. No source change was needed for any of
  the four majors, which is worth writing down rather than assuming: the surface Shall uses of
  each is small, and `mlua` 0.9→0.12 across three minor versions of a vendored-C binding was the
  one that could have cost a day.

- **`zip` 0.6→8 and `bzip2` 0.4→0.6 came with them, and neither was proposed.** Taking `zstd`
  0.13 alone would have left the tree compiling that C library **twice**, because `zip` 0.6 pins
  0.11 — a duplicate `cargo deny` reports as a warning and nobody would have read. Bumping `zip`
  collapsed it and introduced the same problem one crate over (`bzip2` 0.6 beside our 0.4), so
  that moved too. One `zstd`, one `bzip2`, and a `zip` that is no longer three years old. No
  source change for either: Shall's whole use of `zip` is `ZipArchive::new` and `extract`.

- **`bzip2-1.0.6` joins the allowed licences, and it grants nothing new.** `bzip2` 0.6 uses
  `libbz2-rs-sys` — pure-Rust libbzip2 — which *declares* bzip2's own BSD-style licence where the
  old C wrapper declared only its own `MIT OR Apache-2.0` and vendored the same upstream code
  under the same terms. Shall has shipped that code since it could open a `.tar.bz2`. The row
  names an obligation that was already being met and was previously invisible.

- **One advisory is silenced, and it says so.** `RUSTSEC-2026-0249` — `smartstring` is
  unmaintained, its repository archived on 2026-05-03. It is not a vulnerability and there is no
  upgrade: it is a non-optional dependency of `rhai`, which is one of the three hook dialects and
  what `vars.shall` runs on, and the newest rhai still carries it. The entry in `deny.toml` names
  the advisory, why no fix exists, and the one-line check that ends it. A test now audits that
  ignore list the way every other exemption table here is audited — a supply-chain gate with a
  quietly growing list of exceptions is not a gate.

### Looking

- **`shall check adapters`**, the ninth section: extension files that are written and not in
  use. A malformed `adapters/*.toml` still warns and is skipped mid-sync — a typo in an optional
  file must not stop you installing a package — so this is where it is a non-zero exit instead.

### Shipping

- **CI ran for the first time in ten commits.** A step ending in `pty_tests::` made the workflow
  file unparseable, which fails the run rather than a job: zero seconds, no log, nothing to open.
  A `cargo test` gate now reads every workflow for the class of scalar YAML re-reads as a key.
- **Release assets are named for their target.** All four builds produce a file called `shall`,
  so the release job as written would have published one binary and let three platforms download
  the wrong architecture.
- **Every registered backend has now been driven against its real manager in an automated gate,
  `zfs` last of all.** The coverage rule is that a backend nothing has installed, listed and
  removed for real does not ship (`Q4`), and `zfs` was the one name left: it needs a kernel
  module that is out of tree, and the machine this project is developed on has none. The storage
  leg builds its pool on a loop device now and matches its tools to the module the host loaded,
  so a `zfs:` declaration is a thing that has been created and destroyed on a real pool rather
  than a code path with a test beside it.

### Performance

*The whole of `docs/INEFFICIENCIES.md`, which audited every place in the tree slower than it has
to be. Shall spends its entire runtime waiting on other people's processes and other people's
networks, so all of this is one of four shapes: don't ask twice, don't ask one at a time, don't
ask at all, ask in one breath.*

- **`list --outdated` asks each manager once instead of each package** (`Q44`). It walked the
  installed set calling `lookup(name)` — and `lookup` defaults to a whole *search* for that one
  name, so a 280-package machine ran 280 registry searches. Measured **771.4 s, against 2.9 s for
  the `list` that fed it**; after, **25.6 s**. Thirteen managers now answer in one call, and every
  parser but brew's is written against output captured from the real tool (apt, dnf, pacman, apk
  and zypper from containers). A manager with no such verb is still asked per package, but
  concurrently — `cargo` has no outdated check at all, and that is stated rather than hidden.
- **Five backends stopped running one command per package** (`Q45`) — brew, nix, mise, vscode and
  snap's removal. `brew install a b c` resolves the dependency graph once; one at a time was N
  resolutions and, under `run_exclusive`, N serialised lock acquisitions. Verified by running the
  real tool in containers for nix (`removed 2 packages, kept 17`), mise and brew; vscode and snap
  are argv-tested only and the register says so. `snap install` still cannot batch — it chooses
  per package between `install` and `refresh --channel=`.
- **pixi, dotnet and scoop are read from JSON where the tool offers it** (`Q43`), instead of a
  box-drawing tree and two fixed-width tables. **Asked for, never assumed:** the flags are
  version-dependent, so a manager that refuses is read from its text listing, once per run.

- **Packages going to the same manager in the same wave now share one command line** (`Y1`).
  Measured before: six declared packages produced **six separate `apt` processes** and
  12,465 ms, against **3,161 ms** for `apt install` of eight packages as one command — and one
  at a time the cost was superlinear (8 packages took 31,901 ms). A dependency edge still splits
  the wave, an install and a removal are still two commands, rollback is still per package, and
  the line is bounded so it fits. **The batching code was already written and had never been
  handed more than one package.**
- **A manager is asked what it has installed once per run** (`Y1`). Eighteen backends answered
  `info(name)` by listing the whole machine and finding one entry, and the callers asked once per
  *declared* package: measured as exactly `declared + 1` `dpkg-query` calls for a read-only
  `check drift` on Ubuntu, and **~247 ms per additional declaration** on Windows, where
  `winget list` takes over a second.
- **The post-install listing is gone.** Every install ran a full `info()` — on a generic backend,
  a whole `choco list` of the machine — to read a `download_size` property **no backend in this
  tree has ever produced**. The docs record an `install choco:bat` as a 399s transaction of which
  18.75s was the install.
- **`network_parallel`** (default 16), separate from `max_parallel` (`Y2`). Sockets are not
  bounded by core count; a four-core laptop ran `search`'s ~22 registry queries in six
  sequential waves.
- **`search` gives up on a backend that will not answer** — twice the configured network
  timeout, floor 30s — and names it (`Y3`). Its latency was the maximum over every registry
  rather than the median; it measured anywhere from 15s to 160s.
- **The pre-sync restore point runs alongside the pre-flight instead of in front of it, and says
  it is happening** (`Y4`). On Windows it is a measured 50.8s, and nothing in the output
  mentioned it, so the pause read as a hang.
- **`upgrade` overlaps the managers that contend with nothing** — `cargo`, `npm`, `pipx`, `uv`,
  `yarn`, `pnpm`, `vscode`, `emacs`, `krew`, `go`. The ones that share a system package database
  still run one at a time (`Y2`).
- **Variables resolve once per invocation**, which Part IX has always required. Measured: one
  `shall check` ran the user's `vars.sh` **three times**, so its side effects happened three
  times and any `http()` variable was fetched three times.
- **One HTTP connection pool** instead of a fresh `reqwest::Client` per request in eight places.
  Every OSV advisory GET, every registry query and every asset download paid a full TCP and TLS
  handshake to a host the previous request had just finished talking to.
- **Serial fan-outs that had no reason to be serial now overlap**: the priority chain across
  every bare name, `adopt`'s two crawls, `check health`'s ~55 backend probes (which ran twice —
  once for the rollup, once for the detail view), the removal guard's per-backend essential
  queries, OSV advisory fetches, dependency expansion, `fleet`'s hosts, `generate:` scripts, the
  post-sync health checks, orphan listing, cache cleaning and the reachability probe.
- **PATH lookups are memoised.** `is_available()` is a `which` call on ~45 backends and
  `registry.available()` is called at 20+ sites; on Windows a *miss* walks every PATH entry ×
  every `PATHEXT` extension, and a miss is the common case.
- **The write-ahead journal is append-only** (`data/journal.jsonl`, one JSON value per line). It
  re-serialised the entire map, pretty printed, through a temp file and a rename, on **every**
  state change — O(n²) bytes — while holding the one mutex every concurrent worker takes.
- **Removing a resolver defect that cost 2–3× the network work.** `remote_has` and `remote_info`
  both defaulted to a full search and neither was ever overridden, so the resolver could not tell
  an honest "no" from an unimplemented one and re-ran *the identical search with the identical
  argument*. One `lookup` answers presence and version together.
- Smaller: the exit policy builds its haystack once per command instead of three times;
  regexes from configuration are compiled once instead of per use; startup's four independent
  I/O operations overlap; the state registry is compact JSON and is serialised under the lock
  rather than deep-cloned across a thread boundary; `--dry-run heal` no longer moves a damaged
  WAL aside.

### Changed

- **`[backend_settings.flatpak]` takes `scope = "user" | "system"`, not `user = "true"`**
  (`Y22`). **Breaking: there is no fallback.** A row in the data-driven backend table substitutes
  a settings *value* into argv (`--{setting.scope|system}`), and a boolean cannot be written into
  a flag name without the placeholder growing a conditional — which is where a data path stops
  being data. The old key is refused **by name**, with a message saying what to write, because a
  `user = "true"` that silently stopped meaning anything would install for every account under
  a line asking for the opposite. Scope is parsed once, at registration, through the same
  `Scope` type as `@scope=` on `setting:`/`link:`/`shim:`; a value that is neither word is
  refused rather than defaulted.

- **`purge-unmanaged` is now `purge-undeclared`** (`Q31`). **Breaking: there is no alias.** The
  word `unmanaged` named two different sets on two screens of the same program — *what `adopt`
  would take* (1 package on the measured host) and *every installed package nothing declares*
  (34) — and the command that deletes was named after the one it does not act on. `unmanaged`
  keeps the first meaning; `undeclared` is the second, and it is now the word on `check drift`,
  in `plan --json`, in the readme and in the verb. Scripts that call the old name get clap's
  unknown-subcommand error, which is the right outcome for a command that deletes: a
  compatibility spelling that silently still works is worse than a failure.
- **`adopt` declares OS-essential packages instead of commenting them out** (`Q47`). They were
  written into a commented-out section on the grounds that a live line's deletion means
  uninstall — but the guard already refuses to remove anything a backend reports as essential,
  so the comment defended against something that could not happen, while leaving the 33 packages
  the machine cannot boot without outside the model entirely: no drift detection, nothing to
  heal, nothing to put back. They are now ordinary declarations, the guard is unchanged, and the
  manifest header names the exception rather than promising a deletion the guard will refuse.
  `adopt` also stops running one `essential` subprocess per backend it no longer consults.
- **`check unmanaged`'s skip line stopped blaming every skip on OS-essential.** It printed
  `found.skipped.len()` — the total across every reason — under a sentence naming one of them.
  It now prints the same per-reason breakdown `adopt` does.
- **`data/journal.json` is now `data/journal.jsonl`.** There is no old-format reader (NO
  LEGACY). A journal only records in-flight actions, and a wholly unreadable one is still moved
  aside and named rather than swallowed.
- **The `Parallel Task Breakdown` lines say when several packages shared one command.** Six
  identical durations under that heading used to be the signature of a fully serialised run.

### Removed

- **2.5 MB of specification, cut to 1.1 MB** (`Y21`, owner ruling): `docs/archive/` (twelve
  grade rounds and readiness reviews), `docs/spec/proposals/` (six designs, all ruled and folded
  into Part II), `docs/spec/history.md` (8,390 lines organised by *session*) and
  `docs/INEFFICIENCIES.md` (an audit with every finding dispositioned). 17,900 lines. The rules,
  their reasons and the rulings stay at full fidelity; what those files were *for* is thirty-one
  lines in `docs/attic/lessons.md`, which opens by telling agents not to read it. All of it is in
  git.
- `Config::validate()` — a validation function with no callers anywhere, whose one rule
  (`max_parallel > 0`) every one of its eleven consumers already enforces with `.max(1)`.

- `AppCore`/`AppServices` — a dead thirteen-field duplicate of `App` with no references.
- `PackageCache`/`SmartCache` — a TTL'd cache whose every accessor had zero callers. Replaced by
  a once-per-run listing memo, not resurrected.
- `utils::command` — a spawn-per-probe `which` with no callers, twenty lines from the in-process
  implementation that replaced it.
- The `rayon` and `nonzero_ext` dependencies (zero uses), reqwest's `blocking` feature, and
  tokio's `features = ["full"]` narrowed to what is used.


### Fixed
- **A `#!` hook runs on Windows** (`Y17`). It never had: Windows has no shebang mechanism, so a
  script file reached `CreateProcess` and came back *"not a valid application for this OS
  platform"* — a message blaming a script that was fine. Shall now reads that first line itself
  and names the interpreter on the command line, on every platform. `#!/usr/bin/env python3` is
  looked up as `python3`, then **`python`, then `py`**, because that is what a Windows install is
  usually called; an absolute interpreter that exists is used as written, so Unix launches exactly
  the binary the kernel would have; and an interpreter the machine lacks is refused **by name**,
  listing every spelling tried. The `#!` line itself needs no stripping — every language a shebang
  names treats it as a comment.
  - **`exec:` scripts and event hooks read it too.** They were the other two callers of the same
    file and ignored the first line on *both* platforms, since `sh <script>` does not consult a
    shebang either — so a `#!/usr/bin/env python3` event hook was already broken on Linux.
  - **A PATH candidate with bytes in it beats one without.** `which python3` on Windows returns a
    zero-length `WindowsApps` reparse point; configured it runs Python, unconfigured it opens the
    Microsoft Store — and **the two are identical to inspect**, so the dead one is out-preferred
    rather than detected. `winget`, which has no other form, keeps its alias.
  - **A `vars.py` provider finds whatever this machine calls Python.** It named literally
    `python` on Windows and literally `python3` elsewhere, so a machine with only the other
    spelling had a provider it could not run. Providers still choose by extension, not by
    shebang (IX.6) — only the name lookup is shared.
  - **The hook's temporary file dropped from 0755 to 0600.** The execute bit was there for the
    kernel; an interpreter named on the command line only reads it.
- **A read that fails no longer becomes an empty answer** (`Q40`). `run_output` ignored exit
  status by design — "no such package" is an ordinary non-zero reply — but it ignored the *silent*
  failures too. Measured without Shall present: 3 of 16 concurrent cold-start `winget list` exit
  `0x8A150001` having written zero bytes anywhere. Through Shall that became `Ok("")` → no
  packages → **`shall list --backend winget` printing nothing and exiting 0 on a machine with 280
  packages**, and `info` reporting an installed package as absent. Now a non-zero exit that said
  nothing on either stream is a failure; one that printed keeps what it printed. Fixed at the
  primitive and at the three callers that turned it into a claim.
- **Retryability is read from the exit code as well as the output** (`Q41`), and a read
  classified transient is retried (`read_retry_attempts`, default 3). Every marker list was text,
  and the failure above writes none — so the one signal present was read by nothing but
  `is_benign`. Reads only: a read is idempotent, a mutation retried on a guess installs twice.
- **`adopt` declares only what a manager can put back** (`Q36`). `winget list` reports 186 of 280
  rows as `ARP\…`/`MSIX\…` identifiers it synthesises from the registry; `winget uninstall` takes
  them and **`winget install` refuses every one**. `adopt` now reads `winget export` — 78
  declarations that all work — and names what it left out and why.
- **`gem` no longer reports `default: 4.0.10` as a version.** RubyGems marks the gems shipped with
  Ruby, and the marker is not part of the version — no `@version=` could ever match it.


- **A command that stops talking no longer stops Shall forever.** An uninstall sat 76 minutes on
  a Windows restore point that had already been written; nothing in Shall bounded a child
  process, because the only timeout in the tree covers the transaction DAG and snapshots, state
  reads, the guard and `plan` all run outside it. Two earlier hangs had been killed by hand and
  never diagnosed. A child that produces nothing on either stream and does not exit is now
  killed, and the error names the argv.
- **Ten spawns outside the executor were leaving stdin inherited while capturing both output
  streams** — `git` on every invocation, the `--version` and `--help` probes, `generate:`
  scripts, vars providers, the `sh()` builtin, download commands, the Windows sandbox probe. A
  child that prompted there asked into a pipe nobody displays and then waited on a terminal it
  was never handed. All ten close stdin now; the deliberately interactive ones (`shall run`, the
  shell, `$EDITOR`, the history TUI, the bisect oracle) are unchanged.

### Added
- **`query_idle_timeout_secs`** (default 120) — a read's own bound on silence (`Q42`).
  `command_idle_timeout_secs` is sized for `Checkpoint-Computer`, a mutation legitimately silent
  for minutes, and every read inherited it, so a wedged 1.5 s listing cost fifteen minutes.
- **`read_retry_attempts`** (default 3) — how many times a transient read is asked again.
- **`outdated_args` and `machine_list_args` in `adapters/backends.toml`** — a custom backend can
  declare the same two capabilities the built-ins gained. Absent means *cannot be asked*, never
  *nothing to report*.


- **`command_idle_timeout_secs`** (default `900`, `0` disables). Bounds **silence, not
  duration** — a build that prints for an hour is never touched, a manager that has stopped
  talking and stopped exiting is. Raise it if you drive something legitimately silent for
  longer.

### The harness's survival proofs now need something to have survived

No product behaviour changes here. This is the verification instrument, and the finding is that
a large part of it could not tell a working Shall from an absent one.

- **A claim that something is *still* there is now anchored to the run's own record of having put
  it there.** The integration harness already refused to score an absence for a subject nothing
  had ever been seen leaving behind; the mirror image had no such rule, so `jq is still
  installed after unmanage`, `clean-cache … without removing a package` and `jq is reinstalled,
  not left removed` were assertions that a `shall` which installed nothing, removed nothing and
  rebuilt nothing satisfied — because the machine already had a `jq`. What made it a defect
  rather than a weak check is that **the verdict moved with the host**: the same check read `PASS`
  on a machine that had the package and `FAIL` on one that did not.
- **`python3 still installed after adopt` reports itself unmeasured** when adopt took no row of
  that manager, which is the same "a bound over an empty set is not an assertion" rule the two
  adoption bounds beside it already used.
- **`check absent` and `protected` assert what Shall prints.** Their names claim a list and an
  absence; an exit code of zero is the same observation as no output at all.
- **The harness owns the manifest file it appends declarations to**, instead of assuming `shall
  init` had created it. Where it had not, two whole sections ran with no declaration in the file
  and the only evidence was a dozen `No such file or directory` lines between checks that still
  reported `PASS`.
- **Measured, not asserted** (container harness, host, `apt jq`): against a `shall` that does
  nothing and succeeds, 106 of 187 checks passed anyway before and **101 of 187** after; against
  one that fails everything, 11 survivors became **8**. Against the real binary, the run is
  unchanged — the two extra unmeasured reports are proofs that correctly declined to run.

### Two instruments that reported without asserting now assert

No user-visible behaviour changes. Both of these are measuring instruments, and the finding is
that each one could not tell a working Shall from an absent one.

- **Shall now says when a latency budget declined to measure, rather than saying nothing.** Four
  of the reporting paths in the latency layer were bare `return`s: a command class with no
  wall-clock budget (two of four), one with no fan-out shape (three of four), a run that never
  enabled `--timings`, and a fan-out too small to have an overlap ratio. Each printed nothing, so
  "I looked and it was fine" and "nobody looked" were the same silence. They now carry one
  greppable token, `shall-latency-unmeasured:`, with the reason after the colon. **It is emitted
  below the default log level on purpose** — it fires on most commands, and a person who typed a
  package name should not be shown a line about a budget that does not exist. What enforces it is
  a check that drives each path and fails if the marker is absent; the grep is the convenience,
  the check is the guarantee. A run that was measured and passed says nothing at all, because that
  is the one answer that is not a skip.
- **The test suite's record of unanswered questions is read now.** The mock executor kept a
  ledger of every command that ran with no registered response — the test double's own version of
  the defect above — and nothing had ever asked for it, for its whole life. It has a reader, and
  a per-test switch that turns a fall-through into a failure. The switch is per-test because the
  measurement says so: **172 of the suite's 699 tests leave a command unanswered**, but 106 of
  those only leave *existence probes* unanswered, which is a deliberate "assume yes" default and
  not a defect. The **66** that leave Shall's own installed-set query unanswered are the real
  half, and they are now reachable one test at a time. The two switches are independent: allowing
  a deliberately-dead stub does not also allow an unanswered question.

### A control reported in the vocabulary of a product bug, on eight legs at once

The container integration matrix was red on every distro with `the dir is gone from disk (nothing in this run was ever seen as 'dir-dst', so its absence proves nothing)` — and in the same run, `the declared dir is on disk` and `the declared dir has its mode` both **passed**. Shall was never broken.

- **The harness's `dir:` teardown check named a witness tag that nothing had ever recorded.** The check refuses to score a teardown green over a creation it was never shown, which is the control working; the missing half was one line of harness. Its `link:` twin has had the witness since the pair was introduced, which is how one of a pair went missing without anything noticing.
- **A new check reads both harnesses and fails on any `gone_ok` tag that nothing witnesses.** A control's own absence is a failure too, and it is indistinguishable from a defect in the product unless something says so — this is the same shape as "a gate is not a gate until it has been watched to fail", one level down.

### The Windows build compiles again — and can now be checked without a Windows machine

`Build for x86_64-pc-windows-msvc` has been red since `#71` landed the per-user home layer. **Fourteen compile errors across three files**, none of which any local step could see, because the local chain ran only on the platform the developer was on.

- **`OPEN_EXISTING` was imported from the wrong module** (`um::winbase` rather than `um::fileapi`), which is a resolution error — and a resolution error stops `rustc` before it type-checks, so it was hiding nine more behind it.
- **A SID pointer was built from a shared slice.** `winapi` types `PSID` as `*mut c_void`; `slice::as_ptr()` gives a `*const`, and `.cast()` keeps the constness. Five sites.
- **Two Win32 calls were passed the wrong number of arguments.** `LookupAccountNameW` takes seven and both calls supplied six; `SetNamedSecurityInfoW` takes seven and the `Dacl` argument was missing — a null DACL alongside owner-only flags is how Win32 is told to leave the DACL alone, which is what the arguments above it already asked for.
- **Two bindings were used only inside a `#[cfg(unix)]` block**, so on Windows they were bound and never read. A warning, which this project's gate rates fatal. The `#[cfg]` moves onto the binding, which says the same thing and compiles: a POSIX mode is a Unix question, and a Windows `dir:` has no answer to it.
- **Two `let … else` arms were unreachable**, because `Identity` carries exactly one variant per platform. They also ran backwards — the arm that never fired was the one returning a default answer, so a third variant added later would have been answered wrongly rather than refused to compile.

**And the reason nobody found this is now fixed rather than explained.** `cargo check --target x86_64-pc-windows-gnu` type-checks the Windows half from a Linux host and needs no linker; only the `rust-std` component and a mingw C compiler are required, and both are one `nix build` and one `curl` away. `CLAUDE.md` carries the commands. **The point is not that fourteen errors were fixed — it is that the gap that let them sit is closed**, and the same gap had already cost 26 commits on the Unix side.

### A TLS advisory in Shall's own dependency chain is fixed rather than silenced

`Advisories and licences` — the `cargo deny` gate — had been red on `main` and on every commit
since, which makes an advisory gate decoration: the one job whose entire claim is that it is not.

- **`RUSTSEC-2026-0285`, `rustls` 0.23.43 → 0.23.45.** rustls accepted TLS 1.3 handshake messages
  sent at the wrong encryption level when they followed a key-changing message in the same
  record, so a peer could send plaintext `EncryptedExtensions` inside the `ServerHello`'s record
  without rustls rejecting the connection. The handshake transcript is still authenticated, so a
  network-position attacker cannot use it to alter or complete a handshake — but "the attacker
  cannot complete the handshake" is not the same claim as "there is no bug", and the fix exists.
  It is the same bug as Go's GO-2026-4340 (CVE-2025-61730).
- **`rustls` is three hops down and no line of Shall's names it**: `shall → reqwest 0.12.28 →
  hyper-rustls 0.27.9 → rustls`, and `tokio-rustls` beside it. So this is a dependency of the
  thing Shall uses to *fetch a package's build instructions and binaries* — the one place in the
  program where a bad TLS decision is not a bad page of text.
- **The bump is a patch release inside the range `reqwest` already asks for**, so nothing in the
  graph moved: one package, one version, one checksum. `rustls` 0.23.45 declares
  `rust-version = "1.71"`, the same as the version it replaces and well under Shall's declared
  1.89, so the MSRV promise is untouched.
- **No `deny.toml` entry was added**, which is the point. The file says an entry is "a build that
  was made green by a decision rather than by a fix", and this one had a fix.

### A CI crash now names itself

`cargo test` reports a test binary that dies as `process didn't exit successfully … 0xc0000005`
and a note to pass `--no-capture`, **with no test named** — because the process that would have
named it is the one that died. Run 36598780716 logged zero `panicked at` lines in 78KB, and
`#101` has been undiagnosable from CI ever since. The step that runs the suite is the same on
every row of the build matrix, so this was never an MSVC problem: it was a workflow problem.

- **Every row that runs the suite now re-runs it serially when something failed**, with
  `--test-threads=1` (a segfaulting test leaves its name as the last line libtest printed, and
  serially that line is the one that died) and `--nocapture` (the output it had buffered).
- **It costs nothing on a green job**, because it is gated on `failure()` — and it is gated on
  `matrix.native` too, because a cross row that failed at *build* has no test binary to re-run.
- **A re-run that passes cannot turn the job green.** The step above already failed; this one can
  only add evidence.

Nothing about how Shall behaves changes. What changes is that a crash in CI is a sentence rather
than an exit code, which is the difference between a bug that can be found and one that can only
be re-run and hoped at.

## [0.7.0] — 2026-07-31 — v7, the declarative rewrite

> **The version is `0.7.0` and the design is "v7"**, which are two different numbers and were
> confusing each other. `Cargo.toml` said `0.1.0` while every document called the rewrite v7, so
> a user reading `shall --version` had no way to tell which tree they had. The crate version now
> tracks the design generation; the leading `0.` says what is true — this has never been
> installed from an artifact by anyone.
>
> **What "released" means here:** the tag is not pushed by this commit. `ci.yml`'s release job
> fires on a tag and publishes; that is an outward act and it belongs to the owner:
>
>     git tag -a v0.7.0 -m "v0.7.0" && git push origin v0.7.0


v7 is a rewrite, not an upgrade. The model changed: **one file says what should be installed,
and `sync` makes the machine match it.** Everything that used to be a separate mechanism for
getting there is gone, because editing the file and syncing already did it.

There is no migration path and no compatibility shim. Nothing reads a v6 config.

### The model

- **One grammar, one parser.** `backend:name` is parsed in exactly one place. Options take a
  short form (`@version=1.6`) or a block form for anything containing a comma; an unrecognised
  line is an error naming the file, the line, and what was expected, rather than being read as
  a package name.
- **`when` gates lines everywhere it appears** — packages in a module, imports in a profile,
  backends in `priority`, profile names in `active`. One rule, no per-file exceptions.
- **The repo layout is `modules/`, `profiles/`, `active`, `priority`, `schedules`, `locks/`.**
  A module is a list; it does nothing until an active profile `use`s it.
- **History is git.** `shall git init` makes the config directory a repo, every sync commits,
  and `shall rollback <commit>` restores those manifests and converges the machine. There is no
  second generation store.
- **`activate` sets, `activate -a` adds, `deactivate` removes.** Several profiles can be active
  at once; their package sets are unioned, and deactivating one removes only what nothing else
  still needs.
- **You choose which file a release installs.** `formats` is an ordered preference over a closed
  vocabulary (`deb rpm appimage tarball zip exe msi pkg dmg binary`), defaulting to something
  sensible for your OS and distribution so most repos never write it. `@asset=` narrows by
  filename or glob when a release ships two files that both fit; `@bin=` names the executable
  inside an archive when the guess would be wrong. Assets your machine cannot run are filtered
  out before any of this, so there is no architecture option to get wrong.
  - This replaces a scoring heuristic that had **no tie-break**, so the same declaration could
    install a different file on two machines depending on the order the GitHub API returned
    assets in. It also picked a "best" asset even when every candidate was for another
    platform. Selection is now reported and recorded, so a pinned declaration cannot quietly
    resolve to a different file later.
  - Nothing matching your `formats` is an error listing what the release actually offered and
    why each asset was skipped — not a fallback to whatever came first.
  - **`@asset=all` installs every file it matches.** One file is deployed under the repo's name
    as always; several each keep the name of the program inside them, and two that would land
    on the same name is an error naming both files rather than one overwriting the other.
    Everything is downloaded, checked and unpacked before anything reaches your `PATH`.
- **Storage is declarable.** `btrfs:/mnt/fs/srv@quota=20G,mount=/srv`, `zfs:tank/media@quota=500G`
  and `lvm:vg0/data@size=100G` are declarations like any other — they have a size and a
  mountpoint rather than a version, which is the only thing that makes them different. A declared
  mount is written to `/etc/fstab` so it survives a reboot, and taken out again *before* the
  volume is destroyed. Deleting one of these lines erases a filesystem, and it goes through the
  ordinary removal guard: protectable, counted against `max_removals`, previewed first.
- **An option is legal exactly where something reads it.** `@classic` on a snap, `@size` on a
  logical volume, `@quota` and `@mount` on a storage object — each is refused *by name* on any
  backend that could not act on it, rather than being accepted and ignored. The grammar's list
  and the keys backends read are one list with a test across the join, which is what stops a key
  being read by code no line can reach.
- **`shall path` and `shall edit` find your files for you**, so neither you nor your scripts
  have to hard-code `~/.config/shall`. `shall path --set DIR` records the repo location in
  Shall's own settings file — the one file that lives outside the repo, because a key inside
  the repo saying where the repo is cannot be read before you know where the repo is. That
  file holds exactly one key and the parser refuses any other, naming `preferences.toml` as
  where behaviour settings belong. `--config-dir` overrides it for one run; the order is
  `--config-dir`, `$SHALL_CONFIG_DIR`, the settings file, the default, and
  `shall path --explain` says which one won.
- **Behaviour lives in `preferences.toml`, inside your repo.** `config.toml` is gone — it was
  never in the spec's file list, and it held the key that said where the repo was, which could
  only ever be read from the directory it was moving away from. An unknown key is now an error
  naming the key rather than a silent shrug, which it had been while eight documented settings
  no longer existed. `shall config path` and `config edit` are gone too; `shall path` and
  `shall edit` answer those questions, and `shall edit preferences.toml` re-checks that the
  file still parses when you save it.
- **You can name your own conditions.** A `vars` file holds `role = desktop` lines with `when`
  blocks that override them, and `when $role == travel` gates packages anywhere `when` is
  legal. The `$` keeps your names and Shall's detected facts in separate namespaces, so new
  facts can be added forever without changing what an existing file means. A variable needs a
  default at the top level — a `when` block may override one but never introduce it, so every
  variable is defined on every machine and a typo is always an error rather than a block that
  quietly never fires. Values may be built from other variables (`tier = ${role}-heavy`),
  resolved in dependency order with loops reported by name.
- **`shall rebuild` repairs what `sync` cannot see.** `sync` applies the difference between
  your files and the machine, so a package that is declared and installed but broken produces
  no difference and `sync` reports success over it forever. `rebuild` asserts the declared set
  from scratch instead — one backend at a time, all of its packages down and then all of them
  back up, which is what actually lets a shared dependency orphan and be collected. Backends
  that need root go first (a crate can need a system compiler; no system package needs a
  crate). There is no default scope, it never touches undeclared software, it names and skips
  protected packages rather than removing them, and it cannot be put in `schedules`.

### Safety

- **One guard, every removal path.** Removal count ceilings, the protected list, and the OS's
  own essential flags are enforced in a single function that every deleting command calls.
  `--allow-mass-removal` answers the count and nothing else; protection is a refusal, not a
  confirmation, so nothing overrides it.
- **`remove-orphans` previews, guards, then asks.** It lists what each manager considers
  orphaned, puts the whole set through the guard, and removes exactly what it showed.
- **`export` never silently overwrites.** A taken filename is written beside the real file
  (`package.shall.json`); `--force` overwrites deliberately.
- **File-backed backends no longer report a removal that failed.** If the binary could not be
  deleted, the package stays recorded rather than becoming drift nothing can see.
- **A crash aged out of the write-ahead log is still healable**, so an interrupted run left
  unattended for hours is still repaired rather than dropped.
- **`sync`, `rollback` and `remove-orphans` refuse to apply unconfirmed** in a non-interactive
  shell without `--yes`.
- **Commits are made as you, and signatures are shown.** Shall no longer authors its commits as
  `shall <shall@localhost>` — your git identity and your `commit.gpgsign` decide. `git log` and
  `history` show each commit's signature and signer, and a signature git will not vouch for is
  never displayed as a good one. `require_signed_history` (off by default) refuses a rollback to
  a commit git cannot verify.
- **A `link:` line that writes outside your home directory asks first.** `@target` can still
  point anywhere — that is what the link backend is for — but a destination like `/etc/cron.d/x`
  is listed and confirmed before the first install places it. Dotfiles under `~` are unaffected.
- **Secrets in a public config repo.** `link:` takes `@decrypt=age` or `@decrypt=sops`: the
  encrypted file is what git holds, the plaintext is written at `@target` (owner-only on Unix)
  and removed when the line goes. `--dry-run` never decrypts. Documented in the readme — the
  capability shipped earlier and went unmentioned until 2026-07-23.

### Removed

Each of these was a second way to do something the model already does. Deleted, not deprecated.
Where a name survives, it is because the command was rebuilt as "edit the line, then sync" —
the old engine underneath it is gone.

- **`teleport`'s implementation** — it built its own transaction graph and executed it
  **without calling the guard**, so it could remove a protected package every other path
  refused to touch. The command survives with none of that: `teleport ripgrep apt` rewrites
  wherever `ripgrep` is declared and syncs, so the move goes through the plan and the guard
  like any other change.
- **`shim`** — shims are declarative (`@shim=true` on a line). The imperative command was a
  second path that the next sync undid, and its required `--source` flag was never read.
- **`clean`** — split into `remove-orphans` and `clean-cache`. The old command ran
  `apt autoremove -y` / `pacman -Rs --noconfirm` across every backend with no preview and
  outside the guard, and on four backends it was cleaning *caches* while reporting orphan
  removal.
- **`generation` and `lease`** — history is git; leases are `@expires` on the line.
- **`managed` modes and the keep-list file** — the manifest says what is managed.
- **`prune`, `clone`, `migrate`, and the `-g` flag** — drift removal is what `sync` does,
  `adopt` takes over a machine, and `fleet` compares machines.
- **`cockpit`** — renamed `history` (alias `tui` kept), because it browses your manifest
  history and the old name did not say so.
- **Marketing language, emoji, and the theatrical house voice.** 149 log lines lost a
  `Component:` prefix, status lines were demoted to debug, and a normal run is now quiet the
  way `apt` and `dnf` are.

### Fixed

- **`shall --help` panicked on every debug build.** `status` carried an alias `diff` that
  collided with the real `diff` command; clap's debug assertions aborted before `main`. The
  test suite stayed green throughout, because nothing in it ran the binary.
- **A manager reporting "No packages found." was parsed as a package named `No`** — a phantom
  entry that `adopt` would write into a manifest and `purge-unmanaged` would try to delete.
- **`rollback` overwrote your manifests before the confirmation gate**, so a non-interactive
  run without `--yes` rolled the files back and then refused to converge the machine.
- **Failed snapshot deletions were counted as pruned.** `prune` now reports only what it
  actually removed and names what it could not.
- **A rollback that could not reinstall a just-removed package said nothing.** It now reports
  every compensating failure by name and returns an error.
- **A failed state write during auto-remediation was discarded**, leaving a package installed,
  in memory, and unrecorded — so the next sync read it as drift.
- **`unmanage` always printed "0 lines removed"** — the writer and the reader used different
  JSON keys.
- **`network_timeout_secs` was ignored below 10**, and `max_parallel` did not detect the core
  count.
- **A rebuild reported its removals as removals.** `shall rebuild` prints its own plan, but the
  two transactions underneath it ran through the ordinary sync path, whose summary said
  "Removals: N" on a run where all N come straight back. It now reads "Reinstalled" and
  "Removed to reinstall"; plain "Removals" means removals that stay removed.
- **`shall plan` did not say when a variable caused a removal.** `sync` named the variables that
  had moved since the last sync and `plan` — the command you read first — did not.
- **`shall status` reported packages only.** A deleted `service:` / `link:` / `repo:` / `shim:` /
  `setting:` / `schedule:` line is drift that `sync` undoes, and status called it nothing to do.
- **`shall init` did not create the `vars` file** it documents. It now writes a commented one,
  with no variable invented for you.
- **The Linux build did not compile.** `registry.rs` used `OrphanDryRun` in the apt block
  without importing it — invisible on Windows, where that block is `cfg`-ed out, so the whole
  container matrix failed to build until a run on Linux said so.
- **A refused `install` wedged the config.** `install` writes the line and syncs after it
  (S15), and the write happened before anything checked whether the backend was one Shall
  uses — so `shall install dnf:jq` on a machine without dnf left `dnf:jq` in
  `modules/imperative.txt`, and from that moment `status`, `plan`, `check`, `why`, `upgrade`,
  `conflicts`, `activate` and every later install were a hard parse error until someone edited
  the file by hand. `App::declare` now refuses such a line before writing it, which covers
  every landing (imperative, hooks, adopted) and `absent:`/`repo:` lines with it. A name
  nothing can resolve is still written and then withdrawn — that one is a failed install, not
  an unusable line.
- **`teleport` had the same fault one file over.** Moving a package to a manager `priority`
  does not list rewrote the line in place — leaving a backend nothing can parse, with the
  original already gone. Refused before the rewrite now.
- **`gem` could not install anything.** It was listed as a manager that ends its options at
  `--`, but RubyGems' `--` introduces the **build arguments** for a C extension — so
  `gem install -- colorize` named no gem at all and failed with "Please specify at least one
  gem name". Every `gem` install and removal through Shall had been broken since the option
  terminator was introduced.
- **`krew` reported READY on a machine without krew.** Its probe asked for `kubectl`; krew is
  a *plugin*, so `kubectl krew …` works only when krew has installed `kubectl-krew`. Every
  krew command failed with `unknown command "krew"` — and took `shall update` down with it.
- **One backend could cancel every backend after it.** `update` and `upgrade` swept the
  registry and gave up on the first failure, so a single manager that could not refresh
  silently skipped the rest. Each failure is named now and the sweep finishes.
- **scoop's `list` counted a failed install as installed.** scoop keeps such a row forever
  with an empty Version and Source and `Install failed` in Info; splitting on whitespace read
  that as a package named `jq` at version `2026-07-21`, so `sync` thought there was nothing to
  do and no `jq` was ever on PATH. `scoop list` and `scoop search` are sliced by header
  offsets now, sharing one table reader with the winget parser.
- **`cargo test` wrote into the repository on Linux.** Three test helpers fell back to the
  current directory when neither `TMP` nor `TMPDIR` was set — which is every plain Linux
  shell — leaving `shall-embedded-*.shall`, `shall-marker-*` and `shall-vars-test-*/` in the
  working tree. All three use the platform temp directory now.

## [6.0.0] — 2026-07-02

Class-defining cross-ecosystem features that are only possible because Shall sits above
every package manager at once, plus safety and honesty fixes.

### Added (features)
- **`audit`** — one security scan across every ecosystem. Queries OSV.dev for all managed
  packages (apt, npm, pip, cargo, gem, go…) and reports known vulnerabilities with fixed
  versions. `--json` supported.
- **`sbom`** — emit a single CycloneDX 1.5 software bill of materials spanning all backends.
- **`why <pkg>`** — provenance (which manifest/module/imperative action introduced it) plus
  cross-package reverse dependencies.
- **`upgrade --canary --test <cmd>`** — snapshot → upgrade → run health check → automatic
  rollback to the snapshot on failure.
- **`bisect --test <cmd>`** — binary-search system snapshots to find the change that
  introduced a regression (pure algorithm unit-tested).
- **`clone <user@host>`** — replicate another machine's installed packages over SSH,
  translating each to a backend available locally.
- **`fleet [hosts…] [--sync]`** — compare machines over SSH against their manifests, report
  drift, and optionally reconcile.
- **Policy gate (`policy.toml`)** + `policy` command — `deny_packages`, `allow_backends`,
  `pinned_only`, `require_snapshot`, `deny_vulnerable`, enforced before `sync`/`upgrade`.
- **`init`** — scaffold the directory layout and a starter manifest on a fresh machine.
- **Flight plan** — concise pre-flight summary (counts, backends, root, service restarts)
  before applying a sync/upgrade.

### Added (safety / config)
- **`prune_scope`** (`managed` default vs `system`) — optionally reconcile the *entire*
  system to your manifests, sparing protected packages.
- **`protect_imperative`** (default true) — imperatively-installed packages are shielded
  from drift pruning even when absent from manifests.
- **Lease enforcement** — expired temporary installs are swept on every state-changing run.
- **`fleet_hosts`** config for default `fleet` destinations.

### Fixed
- **Honest `clean_orphans`** — backends with no orphan concept now return `Unsupported`
  (reported as a benign skip) instead of silently succeeding; apt gains real `autoremove`.
- **Centralized sudo policy** — write sites route through `sudo_for_write()`; reads never
  escalate.

### Chore
- Version bumped to 6.0.0; repository is now `rustfmt`-clean; `clippy -D warnings` passes.

## [5.0.0] — 2026-06-26

This release closes the capability gaps across backends, fixes a data-loss-class bug in
scoped upgrades, makes parallelism configurable, and adds first-class application config.

### Fixed (correctness)
- **Scoped `upgrade` is now non-destructive.** `shall upgrade --module X` / `--group X` /
  `--profile X` previously scheduled removal of *every managed package outside the scope*
  (scope filtering ran before global drift-removal). Removal planning is now skipped
  entirely when a scope is set; a targeted upgrade only installs/upgrades within scope.
  Guarded by a regression test.
- **Scope matching is exact-segment, not substring.** `--module dev` no longer also matches
  `module:dev-tools`, while composite sources like `config:group:editors` still match
  `group:editors`.
- **`nix` multi-package removal** no longer removes the wrong packages. `nix profile`
  renumbers elements after each removal; removals now run highest-index-first (with a
  name-based fallback).
- **`is_protected` uses exact (case-insensitive) matching.** Protecting `libc`/`apt`/`kernel`
  no longer shields `libc-bin`/`aptitude`/`kernelshark` from removal.
- **`cargo list_installed`** skips indented binary lines (no more empty-named packages).
- **`yarn`** scoped-package parsing (`@scope/pkg@1.0.0`) no longer drops the name.
- **`flatpak update`** passes `-y --noninteractive` (won't hang on a prompt in automation).
- **`vscode` health check** no longer always reports OK; a missing `code` binary is detected.
- **`lease list`** no longer panics on a corrupt/out-of-range expiry timestamp.
- **`Config::from_file`** reads directly (no TOCTOU existence pre-check); a missing file
  cleanly falls back to defaults.
- **`winget` list/search parsing** is now column-position based. The old whitespace split
  corrupted multi-word names (`7-Zip 25.01 (x64)`) and ARP IDs, and failed to strip
  winget's bare-`\r` progress-spinner header — so `list`/`unmanaged`/`search` emitted
  garbage rows. (The previous unit test passed only because its fixture wasn't
  column-aligned; replaced with realistic fixtures.)
- **`repo list`** no longer prints the table header (`Name`/`Argument`) as a repository row.

### Added (capabilities)
- **`Searchable`** for `brew`, `cargo`, `npm`, `pnpm`, `yarn`, `mise`, `snap`, `flatpak`,
  `nix`, `emacs`, and `pip`. (npm/pnpm/yarn share an npm-registry HTTP search; pip uses an
  exact-name PyPI JSON lookup, since PyPI has no public search API.)
- **`RepoManager`** for `dnf` (`config-manager`), `pacman` (drop-in files under
  `/etc/pacman.d/` + a single `Include` in `pacman.conf`), and `winget` (`source` commands).
- **`Upgradable`** for `vscode` (per-extension `--install-extension --force`) and `emacs`
  (`package-refresh-contents` + `package-upgrade-all`).

### Added (safety & reproducibility)
- **`sync` no longer removes drift by default.** Drift removal is now opt-in: `sync` only
  installs/upgrades unless `prune_on_sync = true`. Removal is an explicit, separate step.
- **`shall prune`** — remove packages installed but no longer in your manifests (with a
  confirmation prompt; honors `confirm_destructive`/`--yes`).
- **`shall status`** (alias **`diff`**) — read-only report of what `sync` would install,
  what drift `prune` would remove, and what's installed-but-unmanaged. `--json` supported.
- **Per-backend version pinning for reproducible/locked installs.** Each backend now honors
  `options["version"]` in its native syntax: `apt`/`apk`/`zypper` `name=ver`, `dnf`
  `name-ver`, `pip`/`pipx` `name==ver`, `npm`/`pnpm`/`yarn`/`bun`/`mise` `name@ver`,
  `cargo`/`gem`/`winget`/`choco` via flags, `vscode` `ext@ver`. `brew` is best-effort
  (versioned formulae); `pacman`/`snap`/`flatpak`/`nix`/`mas` don't support fixed-version
  pins (rolling/channel/flake/store models) and install latest.
- **`shall lock`** — record the installed version of every managed package to
  `locks.json`, so `sync --locked` reproduces those exact versions on another machine
  ("reproducible inputs"; see README for the honest limits vs. Nix).

### Added (CLI)
- Previously-silent subcommands now work: **`teleport`**, **`unmanaged`**, **`update`**,
  **`shim`**. `orphans` now *lists* drift non-destructively (distinct from `clean`).
- **`shall config init | path | show`** to scaffold/inspect the application config.
- **`shall completions <shell>`** to emit a shell completion script (the generator
  existed but was never wired to a command).
- `install`/`remove` honor `--json` (with `--dry-run`) and emit a machine-readable plan.
- **Richer output:** `info` now shows version, description, install path, properties, and
  dependencies (previously only name+backend — the data was collected but discarded);
  `search`/`list` show versions inline; `search --json` added.

### Added (config)
- **`max_parallel`** now drives the install/remove transaction engine, not just search.
- New options: **`network_timeout_secs`** (HTTP search timeout), **`nix_gc_age`** (replaces
  the hardcoded 30d in nix GC), **`confirm_destructive`** (extra guard before removals).

### Changed / hardening
- Repo `name`/`url` and emacs package names are validated/escaped before being interpolated
  into shell commands or eval'd elisp.
- Cross-platform path handling for `npm`/`cargo`/`mise` install paths (Windows `.exe`,
  `node_modules` layout, `PathBuf`).
- Cleared all clippy warnings on the active target; added a GitHub Actions CI matrix
  (Linux/Windows/macOS) running build + `clippy -D warnings` + tests.
- Removed committed source-dump artifacts; `.idea/` is gitignored.
- **Registry refactored** from one ~590-line `create_default_registry` into per-backend
  `register()` functions (each specialized backend module owns its registration; generic
  CLI-config backends use small `register_*` helpers). Adding a backend is now a localized
  change. Backend count and behavior unchanged (verified live on Windows).
- **Resolver no longer drops duplicate sources.** A package listed in multiple sources
  (e.g. a manifest *and* a module) now accumulates all origins in its `__source` tag, so it
  stays visible to every scoped `upgrade --module/--group/--profile` it belongs to.
- `teleport`'s not-found error is no longer double-wrapped.

### Notes
- `pnpm`/`yarn` search returns npm-registry results (not the manager's own index).
- `pip` search is exact-name resolution only (PyPI has no public search API).

### A `link:` writes declared content with per-user substitution, and `check` reads it back

- **Config content with the home directory in it no longer needs a `vars` entry per
  machine.** `$home` and `$user` in a `link:` target or `@content=` resolve to the
  detected facts (a variable of the same name still wins), and a `@template=true`
  source file renders `{{ HOME }}`, `{{ USER }}` and `{{ FAMILY }}` through the same
  context the installer uses. `when` learns `home` and `user` as fact keys beside the
  rest. An undetectable fact is a loud error naming it, never an empty string in a path.
- **`check` compares a rendered template rather than calling it unverifiable.** A
  destination holding the raw source bytes is drift; a template that will not render is
  unverifiable (and a loud error at apply time). The symlink shortcut answers the plain
  mode only — a managed file is compared byte for byte.
- **A `link:` names one content mode.** Inline `@content=`, a `@template=true` source,
  a `@decrypt=` source, or a plain symlink; a line naming two is refused where it is
  written, and `@template=` is `true` or `false`.

### A declaration can act for a named account, and `dir:` is a statement

- **`use user:NAME { ... }` scopes a block to an account, and `@user=NAME` does it for one
  line.** The block covers exactly `link:`, `dir:`, `shim:`, `setting:`, `service:` and
  `schedule:`; any other statement inside it is an error on its own line, and a `@user=` on a
  line inside the block wins over the block's. `~` in a destination is that account's home and a
  template renders `USER`/`HOME` as that account, while a `link:` source is still read from your
  repo. Accounts are resolved by the machine — `getpwnam_r`, or the account's SID and profile on
  Windows — never by parsing a helper's output.
- **What a `setting:` or a per-user `service:` is needs the account, not just its name.** The
  store command runs *as* the account with that account's session environment (and is addressed
  `HKEY_USERS\<SID>` on Windows, because `HKCU` cannot name another account), a `shim:` lands in
  that account's `~/.local/bin`, a systemd user unit or a LaunchAgent is written into their unit
  directory, and the read-back is asked of the same domain.
- **What a platform cannot do is refused by name, at run time rather than at parse.** OpenRC,
  SysV and Windows `sc` have no per-user service domain, a named-account `schedule:` is refused
  on Windows because `schtasks` needs that account's password, and `dir: @mode` is refused there
  while ownership is supported. One shared Linux manifest still parses on macOS and Windows; it
  reports what it could not do rather than refusing to be read.
- **`dir:PATH` is new**: created idempotently, with mode and owner as things the next run
  converges on rather than install-time trivia. Undeclaring removes a directory **Shall
  created**, and only while it is empty — one you have started using is left alone and named,
  with its row kept so the next sync tries again. A directory that was already there is never
  removed.
- **`locks/extras.toml` is schema 2 with typed rows.** One name in two accounts is two rows for a
  `shim:`, `setting:`, `service:` or `schedule:`, and a `link:`/`dir:` row is keyed by the path
  it resolved to, which already says whose home it is in. A `dir:` row records whether Shall made
  the directory. **A schema-1 file is refused by name, not migrated** — delete it and run
  `shall sync -y` once to start a fresh one; nothing on the machine is removed by doing so.
- **Ownership applies to what the line deployed.** A plain `link:` is a symlink, and the symlink
  is what Shall placed, so that is what it owns — the file inside your config repo is never
  chowned. Parent directories Shall creates for a `@user=` target belong to that account.

### A converged `sync` runs the same phases a changing one does

- **`sync` on a machine with nothing to do now runs the phase list rather than its own copy of
  it.** The "nothing to do" branch used to reconcile the extras ledger and run `exec:` teardowns
  itself, and reached nothing else — so `dependents:`, `dotfiles:`, `firewall:` and `schedule:`
  did not run there, and a converged `sync --dry-run` previewed the same partial list. A statement
  kind added to the phase order is now reached on that path without anyone remembering to add it
  twice.
- **A teardown is still counted.** Deleting the last `exec:` line on an otherwise settled machine
  still runs its `@undo=` and still reports the change, because the phase that runs it returns
  its count.

### A backend is proven by what was driven and what was seen

- **`check health` marks a backend unproven unless a harness has driven it *and* its listing
  output was captured from the manager itself.** `is_proven` used to be "not on the exemption
  list", so every backend nobody had written a paragraph about read *proven* — including
  `spack`, `krew`, `asdf` and `slackpkg`, which the matrix canaries while their own rows say
  `UNVERIFIED:`, i.e. that the bytes their parsing is written against were never seen from the
  tool. The list is now positive: a new backend lands unproven, on the answer that says less.
- **The roster says which reason applies.** `(unproven — no harness has run it)` and
  `(unproven — its listing bytes were never captured)` are different doubts, and calling a
  manager the Slackware image drives every night "never run" is the kind of sentence that teaches
  people to stop reading the line.
- **Capturing the bytes is the fix**, and there is a ratchet for it that may only fall. Two new
  gates hold the two ledgers to each other and to the harness scripts, in both directions.

### A failed download no longer deletes the binary that was working

- **A download is staged beside the artifact and committed with a rename.** Bytes go to
  `<name>.shall-part`, the length and the checksum are checked there, and only then is the file
  moved into place — atomically, and on the same filesystem, which is why the stage is a sibling
  and not a tempdir path. A dropped connection, a body that stops early, a full disk, a failed
  flush or a checksum that does not match all leave **the artifact that was already installed
  exactly as it was**. Before this, a re-download that died part-way through removed the working
  binary and left nothing behind, on a machine whose `PATH` entry still pointed at the path it
  had just emptied.
- **The failure says so**: a transfer that fails over a working artifact names the survivor,
  because "your tool is not installed" and "your tool is still installed and the new one did not
  arrive" are different machines and only one of them is silent.
- **`appimage:`'s hand-rolled `.shall-part` is gone.** It staged by hand; `core::download` now
  owns that, so `web:`, `github:` and `appimage:` cannot drift apart. The scan that is supposed to
  catch a hand-rolled atomic write had never seen that shape — it knew `fs::write` and
  `NamedTempFile`, and a streamed download is neither — so it now does, with the missed code
  planted in its own test.
- **A staged file left by a `SIGKILL` is removed** when the next attempt at that artifact starts,
  so a killed run cannot leave litter beside the artifact forever.

### A secret cannot be decrypted into the repo through a symlinked parent

- **`link:@decrypt=` destinations are refused for where they land, not for where they are
  written.** The guard canonicalized the destination only when the file already existed — and a
  first install is the only time a new line runs, so the one case that needed resolving compared
  strings. `link:./token@target=/tmp/shortcut/token` with `/tmp/shortcut` a symlink into the
  config repo passed, and the plaintext landed in a tree `sync` commits: a secret in git history
  is a rotated secret.
- **The outside-home confirmation resolves the same way**, and that one failed the other
  direction: a destination written as `/tmp/shortcut/.vimrc` with the parent pointing into the
  home reported *outside*, so the question was never asked before Shall wrote into your own
  dotfiles.
- **Both now resolve the deepest existing ancestor and keep the rest**, which is the resolution
  `core::validator` already used for forbidden system paths — so it is one implementation, and it
  lives next to the Windows verbatim-prefix fix that makes a prefix match work there at all. A
  guard that cannot resolve either side **refuses** rather than answering "not inside".

### `watch` sees the whole config repo, and says what it reacted to

- **`watch --on-change` was watching one folder.** It fingerprinted `modules/*.txt` by size and
  mtime, so switching a profile on, moving a manager up `priority`, editing `vars/`, adding an
  adapter row, changing `preferences.toml` or a hook all changed what Shall does and woke
  nothing. A watcher that misses the edit is indistinguishable from a watcher working, which is
  the one thing a watcher cannot be.
- **It now fingerprints the whole repo, by content.** A hash of the bytes rather than size and
  mtime, so an edit that preserves the length is still a change — and a `git pull` that brought
  nothing new is still *not* one. `.git/` is excluded (a pull rewrites it constantly) and so is
  `locks/`, because that folder is written by the sync the daemon is running: counting it would
  make every tick see the previous tick's writes and reconcile for ever.
- **You can say what should not wake it.** A `.shall-watchignore` in the repo: one glob per line,
  `#` for a comment, a trailing `/` for a directory, `**` across directories, and a leading or
  interior `/` to anchor to the repo root — the same language as `.gitignore`, minus negation,
  which is a rule with precedence and this file has none. A line it cannot read is reported rather
  than quietly ignored.
- **It tells you what it reacted to**: `watch: active, profiles/Work changed — reconciling.`, up
  to five names and then `and 12 more`, because a pull that brings forty files is one event.

### One manager having a bad moment no longer fails the whole sync

- **`shall sync`, `plan`, `check`, `status`, `upgrade`, `apply` and `watch` all keep going when a
  manager cannot say whether a package is installed.** They did not: the planner's fan-out ended
  on the first failed read, so one manager having a bad moment meant nothing on the machine was
  planned, the transaction had no work, and the command exited 1 reporting a failed sync. The
  rule that says otherwise — "a manager that could not answer has not said no" — was written for
  the resolver and never applied here.
- **A read that failed is now its own answer**, and its own line in the report: nothing is
  scheduled for that declaration, and it is named. It deliberately is *not* treated as "not
  installed": that would schedule an install for every package the manager holds, and each of
  those is a no-op success in the transaction's history, so one unrelated failure rolls the whole
  set back. It is not treated as "installed" either — that would report `already up to date` over
  a declaration nobody looked at.
- **Removals are unchanged on purpose.** A manager that cannot be listed is still read as
  *present*, so its removals stay scheduled. The other guess would leave software installed that
  nothing can account for.
- **`[query] retries` is a new setting, default `0`** — the number of extra times to ask a manager
  that could not answer, for the planner's reads. Zero means one ask in total, which is what
  Shall has always done. Raise it if your manager fails only sometimes; leave it if it is
  structurally silent, because `brew`, `snap` and `nixos` are asked per package, so a retry is a
  real command per declaration.

### Nothing outside the guard can now mint a removal token

- **The removal guard's proof token carries the guard's answer, and there is no way to make one
  without asking.** The type's own comment said the private field was load-bearing and that
  "the token cannot be minted by a caller who would rather not ask" — and the module below it
  handed `Reaped::for_reason(scope, "…")` to anyone, throwing the reason away. 44 call sites used
  it, and the constructor's doc sold a review procedure ("grep for it: that is the list of places
  that do not ask") that had already caught one of those sites naming a function which did not
  exist. The constructor is gone, so that procedure has nothing to review.
- **A token now says how many removals the guard cleared**, and `authorises(n)` is what a removal
  asks before it acts. A token that cleared nothing authorises nothing.
- **A rollback asks the guard too.** It undoes what Shall installed seconds ago, but that is still
  a removal, so it gets a real answer from a named ask (`enforce_own_work`) instead of a token it
  made itself. That ask checks `protected_packages` and the OS-essential list and **does not**
  charge your removal limits — undoing Shall's own work is not removing your software, and a
  rollback that could be refused for exceeding `max_removals` would leave the machine
  half-changed. If a package in the set is protected, the whole unwind is refused, nothing is
  removed, and the transaction says which package it could not undo.
- **Tests ask as well.** Unit tests use a `#[cfg(test)]` constructor that is not compiled into a
  build you receive; the integration suite asks the guard for real. A new gate asserts that no file
  outside the guard can build a token at all.
