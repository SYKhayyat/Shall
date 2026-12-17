# Shall and the tools it gets compared with

The first question anyone asks about a declarative machine tool is *how is this different
from what I already use?* — and the answer is never "it is better". This page is the honest
version of the answer, including the places where Shall loses, because a comparison you cannot
lose is not a comparison.

Nothing here is measured on your machine. Where a number would help, it points at the place in
this repository where the number is asserted rather than typing a copy of it here.

## The short answer

| tool | what it declares | written as | takes things back out | rolls a machine back | scope |
|---|---|---|---|---|---|
| **Shall** | packages, files, links, services, firewall, settings, schedules, NixOS | one line grammar, edited in place | yes, with a guard and a confirmation | yes, snapshots and git history | one machine, many managers |
| **metapac** | packages | TOML groups | yes, `clean` removes what is not named | no | one machine, many managers |
| **chezmoi** | files in your home | Go templates | only the files it manages | git only | one machine, dotfiles |
| **home-manager** | a user's environment | Nix | yes, through the store | yes, generations | one user, Nix |
| **NixOS** | the whole system | Nix | yes, through the store | yes, generations | the whole machine, Nix |
| **Ansible** | many machines | YAML + modules | only with explicit tasks | no | a fleet, over SSH |
| **topgrade** | nothing: it runs upgrades | its own detection | — | no | the upgrades you already have |

## metapac: the nearest neighbour

metapac is the closest tool in ambition. It is also declarative, it also spans several package
managers, and its `clean` removes what the file does not name. If your problem is only packages,
it is a smaller tool for the same job, and smaller is an advantage.

The difference is where the declaration stops. metapac's world is packages; Shall's grammar also
covers `link:`, `dir:`, `service:`, `firewall:`, `setting:`, `schedule:`, `repo:`, `shim:`,
`invariant:`, `exec:` and `nixos:`, and they are converged by the same `sync` with the same plan,
guard and history. There is a cost to that: Shall carries a specification, adapters and a much
larger surface, and a package-only machine pays for none of it except in reading.

**Pick metapac** if you want the smallest tool that makes packages declarative. **Pick Shall**
when the machine is more than its packages and you want one plan for all of it.

## chezmoi: the mature half of what Shall also does

chezmoi is very good at dotfiles: a git repository of your home, Go templates, secrets out of
your password manager, `diff` and `apply`, one binary on every platform. It is the tool this
half of Shall is measured against.

Shall's `link:`, `dir:`, `dotfiles:` and `@template` cover the same ground, and a `link:` is
only one line among kinds that a `sync` treats identically. chezmoi is still ahead on the part
that is specifically dotfiles: templating is its whole language rather than an attribute on a
line, its secret support is broader, and its community is large enough that most problems have
been asked already.

**Pick chezmoi** if your home directory is the problem. **Pick Shall** if your home directory is
one chapter of the problem.

## home-manager and NixOS: the reproducibility comparison

home-manager and NixOS are the strongest version of the idea in this list. They declare the
environment (or the machine), build it from a store, activate it atomically and keep every
previous generation, so rollback is a verb rather than a recovery plan.

Shall does not have a store and does not build anything. It drives the managers a machine
already has, and its `locks/` records what each declaration resolved to, which is as reproducible
as the manager underneath allows: an `apt:foo` lock can be replayed, and the archive can be gone.
Its rollback is a git history of the file plus filesystem snapshots where one exists — real, but
recovery, not a generation switch.

The trade in the other direction is the machine. NixOS is the whole system or nothing; home-manager
wants Nix and a package set. Shall runs on the Debian box you already have, with the managers it
already has, and on macOS and Windows beside it.

**Pick home-manager or NixOS** if reproducibility and atomic rollback are the point. **Pick
Shall** if the point is a description of the machine you actually own, applied by the tools you
actually have.

## Ansible: the fleet

Ansible is for many machines: YAML plays, modules, inventory, SSH. For ten servers it is the
right answer and this page is not a competitor to it.

Shall's `fleet` compares machines over SSH against your manifests and reports drift — it does
not converge them. `watch` makes one machine reconcile itself continuously, which is the
one-machine version of the same instinct, and `schedule` hands that to systemd, launchd or Task
Scheduler. There is no inventory, no roles, no remote execution.

**Pick Ansible** for a fleet. **Pick Shall** for the machine in front of you, and let `fleet`
tell you when the others have drifted.

## decman: the same idea, one distribution narrower

decman is the Arch Linux member of this family: packages, units and dotfiles, declared once and
applied to one machine. It is narrower than Shall in every dimension — one distribution, one
init system, no adapters — and that narrowness is the point of it. If you are on Arch and want a
small declarative tool, it is the smaller tool.

## topgrade: not a competitor, the other half

topgrade runs everything's upgrade command and tells you what happened. It declares nothing and
converges nothing, which makes it the complement rather than the alternative: Shall's `upgrade`
does the same job for the packages Shall manages, within the plan and the locks.

## Where Shall is weaker

Written down rather than left to be discovered:

- **No store, no build graph, no atomic activation.** The lock files pin what the manager can
  pin; they cannot conjure an archive that is gone. See home-manager and NixOS above.
- **The declaration is a grammar, not a language.** There are no loops and no functions. A
  repeated line is written twice; a machine-specific decision is an `absent:`, a `when`, or a
  separate module and profile. Lisp it is not.
- **A backend count is a claim about knowledge, not evidence.** Shall knows how to drive
  managers that no gate has ever run, and says which in its own ledger — the README's
  [what has been driven, and what has only been argv-checked](../README.md#what-has-been-driven-and-what-has-only-been-argv-checked)
  section — with ratchets that keep the numbers from drifting.
- **A guard is not a sandbox.** `sync` runs managers as you, with the plan shown first and
  removals confirmed, and `purge-undeclared` is a deliberately wide hammer. An OS-essential
  package is protected; your data is not.
- **Windows and macOS are supported unevenly.** Some kinds are refused on some platforms by
  design — a per-user `service:` where the init system has no such domain, `dir: @mode` where
  there is no mode — and those refusals happen at run time, not at parse time.
- **One machine at a time.** `fleet` reports; nothing here converges someone else's machine.
- **A young project with long documentation.** chezmoi, Nix and Ansible have years of answers;
  Shall has a specification, a manual and an issue tracker. Reading the spec is the price of the
  parts that are unusual, and nothing forces you to read it to use the grammar.

## Choosing, in one line each

- **metapac** — packages only, several managers, the smallest tool that does it.
- **chezmoi** — dotfiles, templates, secrets, the largest community.
- **home-manager** — a user's environment on Nix, atomic, generations.
- **NixOS** — the whole machine on Nix, atomic, generations.
- **Ansible** — many machines over SSH.
- **decman** — Arch only, small.
- **topgrade** — upgrades everything, declares nothing.
- **Shall** — one hand-written file for the machine, many managers, the non-package kinds in the
  same plan, a guard on what gets removed, and a history to go back through.
