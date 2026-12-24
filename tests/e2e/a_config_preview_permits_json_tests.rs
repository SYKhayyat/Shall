//! A config-level preview is preview enough for `sync --json`.
//!
//! `dry_run = true` in `preferences.toml` merges into `config.dry_run` before dispatch, and
//! every other path consults the merged value. `refuse_json_without_dry_run` looked only at
//! `cli.dry_run`, so `shall sync --json` exited 1 with "Add `--dry-run`" while the run it was
//! refusing was already a preview — and adding the flag changed nothing about it.

use crate::harness::Fixture;

#[test]
fn a_config_level_preview_is_preview_enough_for_sync_json() {
    let f = Fixture::new("config-dry-run-json");
    f.write_module("");
    std::fs::write(f.cfg().join("preferences.toml"), "dry_run = true\n").unwrap();

    let (stdout, stderr, code) = f.run_split(&["sync", "--json"]);
    let said = format!("{stdout}{stderr}");

    assert!(
        !said.contains("Add `--dry-run`"),
        "the run is already a preview through `preferences.toml` and was refused for a flag \
         that would change nothing:\n{said}"
    );
    assert_ne!(
        code, 1,
        "`sync --json` failed under a config-level preview:\n{said}"
    );
    serde_json::from_str::<serde_json::Value>(&stdout).unwrap_or_else(|e| {
        panic!(
            "no JSON plan document reached stdout under a config-level preview ({e}):\n{said}"
        )
    });
}
