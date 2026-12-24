//! Past `--`, an argument belongs to the wrapped program, not to Shall.
//!
//! `settle_data_dir` and `preferences_path_from_argv` scan raw argv before clap runs, because
//! the shim hijack builds an `App` first. That scan had no `--` terminator, so
//! `shall run -p curl -- curl -c cookies.txt` read curl's `-c` as Shall's `--config`, and a
//! forwarded `--data-dir` relocated Shall's registry, locks and snapshots to a path the child
//! named.

use crate::harness::Fixture;

// A program name no host has: the wrapped command is expected to fail, and the test is about
// what Shall did with the forwarded arguments before it got there.
const NO_SUCH_PROGRAM: &str = "shall-no-such-wrapped-program-xyz";

#[test]
fn a_forwarded_data_dir_does_not_relocate_shalls_own_state() {
    let f = Fixture::new("forwarded-data-dir");
    let other = f.root.join("other-data");
    let other_arg = other.to_string_lossy().into_owned();

    let (out, _) = f.run(&["run", "--", NO_SUCH_PROGRAM, "--data-dir", &other_arg]);

    assert!(
        !other.exists(),
        "a `--data-dir` after `--` was read as Shall's own and created {}:\n{out}",
        other.display()
    );
    assert!(
        f.data().exists(),
        "Shall's own data directory was not the one used:\n{out}"
    );
}

#[test]
fn a_forwarded_relative_data_dir_is_not_shalls_usage_error() {
    let f = Fixture::new("forwarded-relative-data-dir");
    let (out, _) = f.run(&[
        "run",
        "--",
        NO_SUCH_PROGRAM,
        "--data-dir",
        "relative-place",
    ]);

    assert!(
        !out.contains("must be absolute"),
        "the wrapped program's argument was validated as Shall's `--data-dir`:\n{out}"
    );
    assert!(
        !f.root.join("relative-place").exists(),
        "a relative `--data-dir` after `--` was settled as Shall's:\n{out}"
    );
}
