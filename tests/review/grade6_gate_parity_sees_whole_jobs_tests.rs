//! GRADER round 6, 2026-07-31 — RED. The gate-parity check sees **shell scripts**, and the claim
//! it guards is about **gates**. A CI job that runs no `scripts/*.sh` is invisible to it.
//!
//! Round 2 found that the parity predicate compared *basenames*, and it was fixed to compare the
//! script plus its target (`grader_gate_parity_tests.rs`). That fix inherited the original scope:
//! both `scripts/harness-logic-test.sh`'s predicate and its Rust successor scan `ci.yml` for
//! lines containing `scripts/…​.sh` and ignore every line that does not.
//!
//! **Proven by making it happen** (GRADER §0.1). Two brand-new hard gates appended to `ci.yml`,
//! neither of them a shell script, neither run by any local gate:
//!
//! ```yaml
//!   deny-unsafe:
//!     steps:
//!     - run: cargo build --release --config 'build.rustflags=["-Funsafe_code"]'
//!     - run: cargo install cargo-audit && cargo audit --deny warnings
//! ```
//!
//! ```text
//! $ bash scripts/harness-logic-test.sh
//! == every gate CI runs is also run by the local release scripts
//!   ok    both release scripts run all 3 gate script(s) CI runs, against the same harnesses
//! ```
//!
//! Three asymmetries are live behind that `ok` **right now**, with nothing appended:
//!
//! | CI does | the local gate does | why parity cannot see it |
//! |---|---|---|
//! | `cargo test --release --no-fail-fast` | `cargo test --release` | not a `scripts/*.sh` line |
//! | job `storage` — btrfs/lvm/zfs on loopback devices, **every push** | nothing | runs `docker run` directly |
//! | `containers` matrix includes `opensuse` + `void` | `DISTROS="ubuntu fedora arch alpine tools gentoo"` | matrix membership, not a script name |
//!
//! `--no-fail-fast` is not cosmetic: `ci.yml` carries a comment explaining that without it cargo
//! stops at the first failing test *target* and the rest of the suite goes unmeasured. The local
//! gate — the one a developer runs before pushing — has exactly the defect CI documented and
//! fixed.
//!
//! The B bar in `READINESS` §8.1 is "Local gates match CI exactly." This is the check that is
//! supposed to establish it.

use std::path::{Path, PathBuf};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(p: &Path) -> String {
    std::fs::read_to_string(p).unwrap_or_default()
}

fn local_gates() -> String {
    // `format!`, not `+` — see the note in `dry_run_every_verb_tests`: `smartstring`'s
    // `impl Add<SmartString<_>> for String` makes `String + &String` ambiguous.
    format!(
        "{}{}",
        read(&repo().join("scripts/release-check.sh")),
        read(&repo().join("scripts/release-check.ps1"))
    )
}

/// `cargo test` is the single most important gate in the repo. CI runs it one way and the local
/// gates run it another, and the difference decides how much of the suite is measured at all.
#[test]
fn the_local_gate_runs_cargo_test_the_way_ci_does() {
    let ci = read(&repo().join(".github/workflows/ci.yml"));
    let ci_runs_no_fail_fast = ci
        .lines()
        .any(|l| l.contains("cargo test") && l.contains("--no-fail-fast"));
    assert!(
        ci_runs_no_fail_fast,
        "this test's premise is gone: ci.yml no longer runs `cargo test --no-fail-fast`. \
         Re-derive the comparison rather than deleting the check."
    );

    let locals = [
        (
            "scripts/release-check.sh",
            read(&repo().join("scripts/release-check.sh")),
        ),
        (
            "scripts/release-check.ps1",
            read(&repo().join("scripts/release-check.ps1")),
        ),
    ];
    let weaker: Vec<&str> = locals
        .iter()
        .filter(|(_, body)| {
            body.lines()
                .filter(|l| l.contains("cargo test"))
                .all(|l| !l.contains("--no-fail-fast"))
        })
        .map(|(name, _)| *name)
        .collect();

    assert!(
        weaker.is_empty(),
        "CI runs `cargo test --release --no-fail-fast`; {} runs it without the flag.\n\n\
         ci.yml's own comment: \"cargo stops at the first test TARGET that fails, and this suite \
         has dozens. Run 30503630610 reported exactly one failing target per OS and never ran \
         the rest.\" A local gate that reports fewer failures than CI is a local GO that CI \
         turns into a NO-GO.",
        weaker.join(", ")
    );
}

/// Every distro CI drives on **every push** must be drivable by the local matrix, or a developer
/// cannot reproduce a red leg without pushing.
#[test]
fn the_local_matrix_covers_every_distro_ci_runs_on_every_push() {
    let ci = read(&repo().join(".github/workflows/ci.yml"));
    // The per-push `containers` matrix rows: `- { distro: NAME, …`.
    let mut ci_distros: Vec<String> = ci
        .lines()
        .filter_map(|l| l.trim().strip_prefix("- { distro:"))
        .filter_map(|t| t.split(',').next())
        .map(|d| d.trim().to_string())
        .collect();
    ci_distros.sort();
    ci_distros.dedup();
    assert!(
        ci_distros.len() >= 4,
        "found only {} distro(s) in ci.yml's matrix; this scan has stopped matching it: {:?}",
        ci_distros.len(),
        ci_distros
    );

    let sh = read(&repo().join("scripts/release-check.sh"));
    let default_distros = sh
        .lines()
        .find(|l| l.contains("DISTROS:-"))
        .unwrap_or_default()
        .to_string();

    // `tools` and `gentoo` are nightly-only in CI, so the local gate running them is *stronger*,
    // which is fine. The failure this asserts is the other direction.
    let nightly_only = ["tools", "gentoo"];
    let missing: Vec<&String> = ci_distros
        .iter()
        .filter(|d| !nightly_only.contains(&d.as_str()))
        .filter(|d| !default_distros.contains(d.as_str()))
        .collect();

    assert!(
        missing.is_empty(),
        "CI drives {:?} on every push; scripts/release-check.sh's default matrix is:\n  {}\n\
         missing: {:?}\n\n\
         Those legs exist because `zypper` and `xbps` were registered backends with no real \
         lifecycle anywhere. A developer running the repo's own ship gate still never drives them.",
        ci_distros,
        default_distros.trim(),
        missing
    );
}

/// The general form, and the one that keeps this from going stale: **every CI job must be
/// reachable from a local gate.** A job whose steps contain no `scripts/*.sh` is exactly the kind
/// the current parity predicate cannot see, and `storage` — the only job that touches real block
/// devices — is one.
#[test]
fn every_ci_job_has_something_local_that_runs_it() {
    let ci = read(&repo().join(".github/workflows/ci.yml"));
    let local = local_gates();

    // Top-level job ids: two-space-indented `name:` keys under `jobs:`.
    let jobs: Vec<String> = ci
        .lines()
        .skip_while(|l| l.trim() != "jobs:")
        .filter(|l| {
            l.starts_with("  ")
                && !l.starts_with("   ")
                && l.trim_end().ends_with(':')
                && !l.trim_start().starts_with('#')
        })
        .map(|l| l.trim().trim_end_matches(':').to_string())
        .collect();
    assert!(
        jobs.len() >= 5,
        "found only {} job(s) in ci.yml; this scan has stopped matching it: {jobs:?}",
        jobs.len()
    );

    // Reachability is judged by what a job actually *drives*, never by its name — otherwise this
    // check makes the same mistake it is about. Each entry says how a local gate reaches that job,
    // and every one below was verified by reading the local script:
    //
    //   build           cargo fmt/clippy/test/build + harness-logic-test.sh — both scripts
    //   release         publishes artifacts on a tag; drives nothing
    //   containers      docker/integration/run.sh, via release-check.sh's DISTROS
    //   slow-containers the same run.sh — `tools` and `gentoo` are in the default DISTROS
    //   macos-native    release-check.sh's Darwin branch: integration-windows.sh brew wget
    //   windows-native  release-check.ps1: integration-windows.sh $Backend $Package
    //   argv-drift      `cargo test` builds and runs tests/core/argv/argv_drift_tests.rs
    //   harness-mutation harness-mutation-test.sh — both scripts, both targets
    //   storage         release-check.sh's DISTROS names the image; run.sh gives it --privileged
    //
    // `storage` had no row when this was written, and that was the finding: the only job that
    // touches real block devices, on every push, driven by nothing a developer can run. Its
    // needle is the image name rather than `run.sh`, because `run.sh` appears in this file
    // twice already and would have made the row true without making the job reachable.
    let reached_by: &[(&str, &str)] = &[
        ("build", "cargo build"),
        ("containers", "docker/integration/run.sh"),
        ("slow-containers", "docker/integration/run.sh"),
        ("macos-native", "integration-windows.sh"),
        ("windows-native", "integration-windows.sh"),
        ("harness-mutation", "harness-mutation-test.sh"),
        ("argv-drift", "cargo test"),
        ("storage", "storage"),
        // Added with the job (`#220`): the one image with systemd as PID 1, because a schedule
        // cannot be placed by a `systemctl` that answers "not booted with systemd". The needle
        // is the host-side driver rather than `run.sh`, which appears here twice already and
        // would have made the row true without making the job reachable.
        ("schedules", "run-systemd.sh"),
        // Both added with the jobs themselves (`LX-9`), and both soft locally: `cargo-deny` and
        // a pinned toolchain are installs a contributor may not have, and a release script that
        // refuses to run without them stops being run. Soft is not absent — the developer sees
        // the line and can act on it, which is the whole of what this predicate asks.
        ("supply-chain", "cargo deny check"),
        ("msrv", "rust-version"),
        // Added with the job (`S61`), and soft locally for the third time and the same reason:
        // `shellcheck` is an install a contributor may not have. The two `# shellcheck disable=`
        // directives already in the tree are what made the absence of the job legible — a
        // suppression addressed to a linter nothing runs.
        ("shell", "shellcheck"),
        // Added with the job, and soft locally for the fourth time and the same reason:
        // `cargo-mutants` is an install a contributor may not have. It is also the only row
        // whose local gate deliberately covers **less** than the CI job — one file of the four,
        // because the nightly's full run is hours and a release script that takes an afternoon
        // stops being run. `exit.rs` is the file chosen precisely because `--lib` is the whole
        // of its coverage rather than a slice of it, so the local score means what it says.
        ("rust-mutation", "cargo mutants"),
        // Added with the jobs, and the only two rows whose needle is a script this repo
        // *ships to users* rather than one it tests with. Both were unreachable locally on the
        // day they were written: CI asked nightly whether a stranger following the README ends
        // up with a working program, and no developer could ask it at all.
        //
        // Two rows and not one, because the scripts are twins in shape and share none of their
        // evidence — `install.ps1` has a `--root` rule, a `SHALL_BIN_DIR`, and an
        // `$ErrorActionPreference` that the Unix half has no equivalent of.
        ("install-script", "scripts/install.sh"),
        ("install-script-windows", "scripts/install.ps1"),
        // Added with the job. Soft locally for the fifth time, and for a new reason that is worth
        // naming separately: `nix` is not just an install a contributor may not have, it is one
        // whose *presence* changes what the gate can say — a machine with nix boots a real VM and
        // a machine without it says so. That is why the row drives the script rather than the
        // build alone: the part worth having locally is the same part the nightly has.
        ("nixos-activation", "nixos-activation.sh"),
        // The switch the activation leg cannot reach (#225): soft locally for the same reason.
        ("nixos-switch", "nixos-switch-vm.sh"),
        // The other layout that switch can take (#299, C70): a flake-built machine, where the
        // rebuild is `--flake <dir>#<host>` and there is no `-I`. Soft locally for the same reason.
        ("nixos-flake-switch", "nixos-flake-vm.sh"),
        // Added with the job, and the row arrived as the test's own failure: `round-trip` was
        // reported as "driven by nothing in either release script" the first time it ran, which
        // is the finding this list exists to produce. The needle is the instrument rather than
        // `run.sh`, because the job is two container runs of one script and no matrix drives it.
        ("round-trip", "round-trip.sh"),
    ];
    // `release` publishes artifacts on a tag. `newest-rust` is the compiler-drift detector:
    // it is `continue-on-error` by design, it needs a toolchain the developer deliberately
    // does not have pinned, and a release script that printed a scary line about a job CI
    // itself is content to see fail would be teaching people to ignore its output. Neither is
    // a gate, so neither needs a local driver — which is a different claim from "unreachable",
    // and the reason this list is spelled out rather than inferred.
    let drives_nothing = ["release", "newest-rust"];

    let unreachable: Vec<String> = jobs
        .iter()
        .filter(|j| !drives_nothing.contains(&j.as_str()))
        .filter(|j| match reached_by.iter().find(|(job, _)| job == j) {
            // Claimed reachable — and the claim is checked, not trusted.
            Some((_, needle)) => !local.contains(needle),
            // No claim at all: nothing local drives this job.
            None => true,
        })
        .cloned()
        .collect();

    assert!(
        unreachable.is_empty(),
        "{} CI job(s) are driven by nothing in either release script: {:?}\n\nof jobs: {:?}\n\n\
         `storage` builds `docker/integration/Dockerfile.storage` and drives btrfs/lvm/zfs on \
         real loopback devices with --privileged, on every push. No local gate runs it, and the \
         parity predicate reports `ok` because that job's steps contain no `scripts/*.sh` — it \
         compares script names, and the claim it guards is about gates.",
        unreachable.len(),
        unreachable,
        jobs
    );
}

/// **A test binary that dies must be re-run serially, or the crash costs the diagnosis it
/// already paid for.**
///
/// `cargo test` reports a dying test binary as `process didn't exit successfully … 0xc0000005`
/// and a note to pass `--no-capture`, with no test named — because the process that would have
/// named it is the one that died. Run 36598780716 logged zero `panicked at` lines in 78KB and no
/// `failures:` section, and `PLAN.md` #101 has been undiagnosable from CI ever since. The fix is
/// one failure-only step, and the reason it needs a gate is the shape of this repository: the
/// `witness dir-dst` tag was deleted by accident and every leg went red reporting a *product*
/// defect (N-5, #96), so a step that exists only to produce evidence is exactly the kind that
/// gets deleted without anyone noticing it was the evidence.
///
/// **Both halves are asserted, and one of them is the reason the step is not simply "run the
/// suite again".** `--test-threads=1` is what makes the last line libtest printed be the test
/// that died, rather than whichever thread happened to get there last; `--nocapture` is what
/// puts back the output the harness had buffered. And the step must be gated on `failure()`:
/// the suite is twenty minutes in parallel and far longer serially, so a serial run on a green
/// job is a tax on every push to buy something nobody reads.
///
/// **The control is the main step itself**: if `Run tests` ever grows `--test-threads=1`, this
/// check would be satisfied by the very step it is supposed to be following, and would report a
/// re-run that does not exist. So the main step is required NOT to be serial, which is also the
/// honest state — a parallel suite is the fast one.
#[test]
fn every_build_row_can_name_its_own_crash() {
    let ci = read(&repo().join(".github/workflows/ci.yml"));
    let lines: Vec<&str> = ci.lines().collect();

    let main_step = lines
        .iter()
        .position(|l| l.trim_start().starts_with("- name: Run tests"))
        .unwrap_or_else(|| {
            panic!(
                "ci.yml has no `Run tests` step; re-derive this check rather than deleting it — \
                 it is the only step whose failure this one explains"
            )
        });

    // The main step, in full, up to the next step at the same indentation.
    let step_of = |from: usize| -> Vec<String> {
        let indent = lines[from].len() - lines[from].trim_start().len();
        let mut out = Vec::new();
        for l in &lines[from..] {
            if !out.is_empty() {
                let ind = l.len() - l.trim_start().len();
                if !l.trim().is_empty() && ind <= indent && l.trim_start().starts_with('-') {
                    break;
                }
            }
            if l.contains('\t') {
                panic!("ci.yml has a tab in indentation at `{}`", l.trim());
            }
            out.push(l.to_string());
        }
        out
    };
    let main = step_of(main_step);
    let main_run = main
        .iter()
        .find(|l| l.trim_start().starts_with("run:"))
        .unwrap();
    assert!(
        !main_run.contains("--test-threads=1"),
        "ci.yml's `Run tests` step is serial: `{main_run}`. The parallel suite is the fast one, \
         and a serial step there would satisfy the re-run check below with a step that does not \
         exist — which is the control this check is built on."
    );

    // The step after it, and the one after that: the re-run is a sibling, not a descendant.
    let next_step = lines
        .iter()
        .skip(main_step + 1)
        .position(|l| {
            let ind = l.len() - l.trim_start().len();
            ind == 4 && l.trim_start().starts_with("- name:")
        })
        .map(|p| main_step + 1 + p);

    let rerun = next_step.map(step_of).unwrap_or_default();
    let rerun_run = rerun
        .iter()
        .find(|l| l.trim_start().starts_with("run:"))
        .cloned()
        .unwrap_or_default();
    let rerun_if = rerun
        .iter()
        .find(|l| l.trim_start().starts_with("if:"))
        .cloned()
        .unwrap_or_default();

    assert!(
        rerun_run.contains("cargo test") && rerun_run.contains("--test-threads=1"),
        "the step after `Run tests` does not re-run the suite serially — it is \
         `{rerun_run}`. A test binary that dies (0xc0000005 on the MSVC row) then takes its own \
         evidence with it and the job log cannot say which test crashed, which is what #101 is."
    );
    assert!(
        rerun_run.contains("--nocapture"),
        "the serial re-run is `{rerun_run}`, without `--nocapture`. Serial is what names the \
         test; `--nocapture` is what returns the output it had buffered when it died, and \
         without it the re-run repeats the silence it was added to end."
    );
    assert!(
        rerun_if.contains("failure()"),
        "the serial re-run is gated on `{rerun_if}` rather than on `failure()`. The suite is \
         twenty minutes in parallel and far longer serially: a serial run on a green job is a \
         tax on every push to buy evidence nobody reads, and a gate that only costs when it is \
         already red is the only kind that gets run."
    );
    assert!(
        rerun_if.contains("matrix.native"),
        "the serial re-run is gated on `{rerun_if}` and not on `matrix.native` too. A cross row \
         that failed at BUILD has no test binary to re-run, and this step would then fail for a \
         reason that has nothing to do with the crash it exists to explain."
    );
}

/// **The local mutation gate must name the target the mutated file's tests actually live in.**
///
/// A mutation score is a statement about the test command it was given — the lesson this file's
/// siblings were written for — and `scripts/release-check.{sh,ps1}` asked for the wrong one.
/// `cargo mutants --file src/core/exit.rs -- --lib` compiles **zero** tests, because
/// `src/core/exit.rs` has had no `#[cfg(test)]` module since `b2e9466f` moved every test into the
/// folder that owns it. The gate did not go quietly green; it reported five survivors on a correct
/// tree, which is worse for a release gate: a check that reds for its own reason is one people
/// learn to read past.
///
/// Measured, not argued: `-- --lib` gives "5 mutants tested: 5 missed"; `-- --test suite core::exit`
/// gives "5 caught" in five minutes.
///
/// **The premise is read off the tree rather than asserted as a string**, so this test stays true
/// if `exit.rs` grows lib tests later: if the file has a test module, `--lib` is a legitimate
/// scope and the assertion below does not fire.
#[test]
fn the_local_mutation_gate_names_a_target_that_has_tests() {
    let mut offenders: Vec<String> = Vec::new();

    for name in ["scripts/release-check.sh", "scripts/release-check.ps1"] {
        let body = read(&repo().join(name));
        for line in body.lines() {
            if !line.contains("cargo mutants") || !line.contains("--file") {
                continue;
            }
            let Some(rest) = line.split("--file").nth(1) else {
                continue;
            };
            let mutated = rest.split_whitespace().next().unwrap_or("");
            let source = read(&repo().join(mutated));

            // `-- --lib` is the scope, and it is only ever right for a file with a test module.
            let scoped_to_lib = line
                .split(" -- ")
                .nth(1)
                .is_some_and(|a| a.contains("--lib"));
            let has_lib_tests = source.contains("#[cfg(test)]") || source.contains("mod tests");
            if scoped_to_lib && !has_lib_tests {
                offenders.push(format!(
                    "{name}: mutates {mutated} with `-- --lib`, and that file has no test module"
                ));
            }
        }
    }

    assert!(
        offenders.is_empty(),
        "a local mutation gate scoped to `--lib` over a file whose tests live in `tests/` \
         compiles zero tests and reports every mutant as a survivor:\n  {}\n\n\
         Point it at the target the tests are in (`-- --test suite <module path>`), and say in the \
         comment which mutants that filter can and cannot see.",
        offenders.join("\n  ")
    );
}
