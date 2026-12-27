//! **The per-push ubuntu container job compiles `shall` and `suite` once, on the runner.**
//!
//! `#520`: the job was over its 12-minute budget and its largest remaining cost was two cold
//! builds of the same tree — `cargo build --release` inside the image (`COPY . /src` changes on
//! every push, so the layer never hit the gha cache; 3m00s–4m12s) and the probe's in-container
//! build of the test binary (1m59s–2m43s) because the push leg got no prebuilt `suite`. The
//! nightly job already builds the pair once (`it-prebuilt`); this job now does the same thing
//! on the runner, under `Swatinem/rust-cache` so the 448 crate dependencies survive between
//! pushes, and drops the binaries into `docker/integration/prebuilt/` — the path every
//! integration image already takes a prebuilt pair from.
//!
//! These checks pin the parts of that arrangement that are invisible when they break: an image
//! build that runs before the pair is written would compile the tree in the image again, a
//! probe that sets the dev-profile flag has gone back to compiling in the container, and a
//! probe that does not mount the checkout at the path the `suite` was compiled with would fail
//! to read `scripts/terminator-floor.txt`.

use std::path::PathBuf;

fn ci() -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".github/workflows/ci.yml");
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("cannot read {}: {e}", p.display()))
}

/// One job's block, from its two-space-indented header to the next sibling job.
fn job(ci: &str, name: &str) -> String {
    let header = format!("\n  {name}:\n");
    let start = ci
        .find(&header)
        .map(|o| o + 1)
        .unwrap_or_else(|| panic!("ci.yml has no `{name}` job; re-derive this check"));
    let mut out = String::new();
    for (i, line) in ci[start..].lines().enumerate() {
        if i > 0
            && line.starts_with("  ")
            && !line.starts_with("   ")
            && !line.trim_start().starts_with('#')
            && line.trim_end().ends_with(':')
        {
            break;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

#[test]
fn the_per_push_ubuntu_job_builds_shall_and_suite_on_the_runner_before_the_image() {
    let ci = ci();
    let job = job(&ci, "containers-ubuntu");

    assert!(
        job.contains("Swatinem/rust-cache@v2"),
        "the runner build of `shall`/`suite` must restore the cargo target cache; without it \
         every push pays the 448-crate dependency build again:\n{job}"
    );
    assert!(
        job.contains("cargo build --release --locked --target x86_64-unknown-linux-musl"),
        "the job must build `shall` for the static musl target the images take a prebuilt \
         binary for:\n{job}"
    );
    assert!(
        job.contains("cargo test --release --locked --no-run --test suite"),
        "the job must build the `suite` test binary on the runner so the probe does not \
         compile it in the container:\n{job}"
    );

    let shall = job
        .find("docker/integration/prebuilt/shall")
        .expect("the runner build must write docker/integration/prebuilt/shall");
    let suite = job
        .find("docker/integration/prebuilt/suite")
        .expect("the runner build must write docker/integration/prebuilt/suite");
    let image = job
        .find("- name: Build the ubuntu image")
        .expect("the job must still build the ubuntu image");
    assert!(
        shall < image && suite < image,
        "the prebuilt pair must exist before the image build, or the build context carries \
         nothing for Dockerfile.ubuntu's `/tmp/prebuilt` branch to reuse and the image \
         compiles the tree itself again:\n{job}"
    );
}

#[test]
fn the_per_push_ubuntu_probe_runs_the_prebuilt_suite_instead_of_compiling_one() {
    let ci = ci();
    let job = job(&ci, "containers-ubuntu");

    let probe_at = job
        .find("sh /usr/local/bin/probe-in-container")
        .expect("ci.yml must still run the argv probe");
    // The `docker run` invocation that carries the probe, back to its `- name:` line.
    let step_start = job[..probe_at].rfind("- name:").unwrap_or(0);
    let step = &job[step_start..];

    assert!(
        !step.contains("CARGO_PROFILE_DEV_DEBUG"),
        "the probe must run the prebuilt `suite`, not pay for a dev-profile build of the test \
         binary in the container:\n{step}"
    );
    assert!(
        step.contains(r#"-v "$PWD:$PWD:ro""#),
        "the runner-built `suite` reads scripts/terminator-floor.txt from the \
         CARGO_MANIFEST_DIR it was compiled with (the checkout path), so the probe's docker run \
         must mount the checkout at that same path:\n{step}"
    );
    assert!(
        step.contains("TERMINATOR_PROBE=1"),
        "the probe still has to arm TERMINATOR_PROBE, or the terminator half measures \
         nothing:\n{step}"
    );
}
