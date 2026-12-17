# Shipping Shall: the half that is not code

Everything here is text you paste, in the order that works. It assumes the release is out and
the gates are green — this page is about being found, understood and tried, not about the
program.

Nothing here is social in the usual sense: no threads, no progress posts, no followers. One
release, one morning of posting, a few listings that keep working while you sleep.

## The sentence

Use this one, everywhere, until it is boring:

> Shall declares a machine in files — packages, services, settings, firewall rules, dotfiles —
> and syncs it to match, driving the tools already installed.

The second half is the wedge. Every other tool in this space either manages one kind of thing
(dotfiles, packages) or needs its own ecosystem (Nix). Shall's bet is that the machine you
already have can be declared in one place and converged by the managers already on it.

## 1. The repository page, five minutes, once

The description and topics are already there and already right. Two changes are worth making:

- **Shorten the description.** GitHub shows roughly the first ten words in search results and
  in every shared link preview. Today's description is a paragraph; the first ten words should
  be the sentence above. Keep the rest of it in the README.
- **Add two topics**: `package-manager` and `nixos`. The existing eleven are good; those two
  are what someone searching for the comparison will type.

Then, after the first public image or release (there is already a release, so this is done):

- Releases → the latest release should not be marked pre-release, or `/releases/latest` — which
  `scripts/install.sh` reads — will not name it.

## 2. What is already shipped

`v0.9.2` is published with seven builds and `SHA256SUMS`, and the two install scripts verify
`--version` on what they downloaded before trusting it. So the release step for this launch is
already done. Do not cut a new version to launch; launch the one that is there.

The tag is also the release trigger — pushing `v*` runs the release job in `ci.yml`, which is
why the tag push, not a button, is the release. That remains true for the next one.

Before posting, ask one person (or one machine) to run the two commands a stranger will run,
from a clean shell:

```bash
curl -fsSL https://raw.githubusercontent.com/SYKhayyat/Shall/HEAD/scripts/install.sh | sh
shall check
shall --dry-run sync
```

If the script falls back to building from source on that machine, that is the sentence to fix
before the launch, because the first comment will be about it.

## 3. The one morning

Three posts, one morning, Tuesday to Thursday, 9:00–11:00 US Eastern. Answer comments for a day
and then stop. Posting the same text five places on five days is how a launch becomes noise.

### Show HN

Title (80 characters is the limit):

```text
Show HN: Shall – one file for a machine's packages, files and services
```

Body — HN wants a first comment that says what is not obvious from the repository:

```text
Shall describes a machine in one hand-written file and makes the machine match it:

    apt:ripgrep
    cargo:bat
    service:nginx
    link:./dotfiles/vimrc
    firewall:22/tcp
    absent:snap:firefox

`shall --dry-run sync` prints the whole plan; `shall sync` does it, showing removals and asking
before them. Backends are data — a manager's install/remove/list commands plus a parser for its
listing — so the list spans the usual Linux and macOS managers, cargo/npm/go/uv/pipx and friends,
winget/scoop/choco on Windows, and a `nixos:` kind that writes the system configuration instead
of installing a package.

Three things I have not seen together elsewhere:

- The file stays yours. `add`, `install` and `apply` edit the line you would have typed rather
  than regenerating the file, so comments and ordering survive; an unrecognised line is an
  error naming the file and line, not a silently ignored typo.
- The whole machine is one plan: packages, files, services, firewall rules, desktop settings,
  schedules, and NixOS. One guard covers removals across all of them; `check health` says which
  backends this machine can actually act on, and `shall heal` repairs what a killed run left.
- `try` rehearses the config in a container, `export` renders it as native manifests or as a
  standalone bash script, and `sbom` plus `check security` answer what is installed and what of
  it has a known CVE.

The honest part, which the README states: a backend is "known how to drive", not "proven on a
machine". The README's ledger says which have done a real install → list → remove round trip on
CI and which are argv-tested only, with ratchets so the numbers cannot drift quietly.

Shall is written in Rust, MIT/Apache-2.0, and was built with heavy AI assistance — the repo says
how, and the review culture is part of what is being shown. I would be glad to be told where the
comparison page is unfair: docs/COMPARISON.md, linked from the README.
```

### r/linux

Title:

```text
Shall: declare the machine in one file, and let the managers you already have converge it
```

Body — less architecture, more what it looks like on a real box:

```text
I have been working on a tool that describes one machine in a plain file and makes the machine
match it, using the package managers and tools already installed rather than replacing them.

    apt:ripgrep
    cargo:bat
    service:nginx
    link:./dotfiles/vimrc
    absent:snap:firefox

`shall check` is read-only. `shall --dry-run sync` prints the plan. `shall sync` applies it,
shows what it is about to remove and asks first. Deleting the `cargo:bat` line and syncing
uninstalls it.

What makes it different from the configuration managers you have tried:

- One grammar for packages, files, services, firewall rules, desktop settings, scheduled tasks,
  and NixOS — one plan, one guard.
- Your file stays a hand-written file: commands like `shall add` edit the line instead of
  regenerating it, so comments and order survive.
- It is honest about coverage: `shall check health` says which backends this machine can act on,
  and the README lists which backends have actually been driven on real machines versus only
  command-line tested.
- `shall try` rehearses the config in a container before it touches this machine.
- `shall export` turns the declarations into a Brewfile, requirements.txt, package.json, or a
  standalone bash script for a machine without Shall.

Rust, MIT/Apache-2.0, Linux/macOS/Windows. Install with one command in the README. The
comparison with chezmoi, home-manager, NixOS, Ansible and metapac is in docs/COMPARISON.md,
including where Shall is worse.
```

### r/rust

Title:

```text
Shall: a declarative machine config tool in Rust, where a new package manager is data
```

Body — the Rust audience gets the design and the testing, not the install line:

```text
Shall converges a machine to the state declared in one file. The part that might interest this
subreddit is how a backend is expressed: a manager is a table row — binary, install/remove/list
argv, and a parser for its listing — not code. Users can add one in `adapters/backends.toml`
without touching the binary, and every adapter they add goes through the same approval ledger as
a hook, because it runs commands on their machine.

The registry is the single authority for what a backend is, with argv tests that fail the build
if a registrar has no row. `check` and `sync` share one difference engine — file against
machine, one direction — and no install or removal path bypasses the guard.

For people who care about verification more than features: the container harness round-trips
backends against real managers on twelve distro images, records how many completed, and fails
the run when a host class falls below a floor it has reached before. Sections that stop running
cannot fail silently — they print a count per section and are ratcheted too. The README's
"what has been driven, and what has only been argv-checked" is generated from those tables, not
from memory.

MIT/Apache-2.0. The architecture is in docs/ARCHITECTURE.md and the spec in docs/SPEC.md.
```

### Lobsters

Title: `Shall: a declarative file for the whole machine`
Tags: `linux` `rust` `devops`
Body: the Show HN body, cut to the first three bullets and the honest-coverage paragraph.

## 4. Listings, an hour, keep working

Each is a pull request against a list people read. Open them the same week, not the same hour.

- **awesome-rust** (https://github.com/rust-unofficial/awesome-rust) — under *Applications →
  System tools*, one line.
- **awesome-cli-apps** (https://github.com/agarrharr/awesome-cli-apps) — the system/package
  section.
- **awesome-configuration-management**
  (https://github.com/kahun/awesome-configuration-management) — beside Ansible and friends;
  this is the list someone reads *before* choosing.

The line to use:

```text
- [Shall](https://github.com/SYKhayyat/Shall) - Declares a machine in one file — packages across many managers, services, firewall rules, dotfiles — and converges it with the tools already installed.
```

## 5. The comments you will get, answered once

**"How is this different from Nix / home-manager?"**

```text
Nix gives you reproducibility, atomic activation and generations, and it earns them. Shall does
not have a store: it drives the managers the machine already has, so its reproducibility is
whatever the manager allows. What it gives instead is a machine you do not have to rebuild: on
Debian with apt, on macOS with brew, on Windows with winget, the same grammar. If reproducibility
and rollback are your priority, Nix is the better answer and docs/COMPARISON.md says so.
```

**"How is this different from Ansible?"**

```text
Ansible converges many machines over SSH. Shall converges the machine it runs on. `shall fleet`
compares machines over SSH and reports drift, but it does not converge them — that is a report,
not a competitor.
```

**"Sixty-four backends, but how many actually work?"**

```text
The README answers with a table rather than a number: which backends did a real install → list →
binary on PATH → remove round trip on CI, which are argv-tested only, and why for the ones that
are. The floors are ratcheted, so a host class that used to round-trip more backends fails the
run if it stops.
```

**"Is this AI-generated?"**

```text
Yes, heavily, and the repository says how rather than hiding it: agent role briefs, graded
reviews, a decision register, and gates that fail when prose and code disagree. The reason to
trust it is not that a human typed every line, it is that the claims about what has been driven
are asserted by the tests and ratcheted so they cannot drift. Read docs/GRADER.md and the newest
GRADE file if you want to judge the process.
```

## 6. What is left, and it is not code

- [ ] Shorten the repository description to the one sentence.
- [ ] Add the `package-manager` and `nixos` topics.
- [ ] Record thirty seconds: `shall check`, `shall --dry-run sync`, `shall sync` on a disposable
      machine, at a readable terminal size. Put a link near the top of the README.
- [ ] Screenshot `shall --dry-run sync` for the social preview, 1280×640.
- [ ] Have one other person run the install line.
- [ ] Post the three threads on one morning; answer for a day.
- [ ] Open the three awesome-list pull requests.
- [ ] Stop. The next post is when a real feature lands, not before.
