//! **`check drift`, its `--json` view name the refused `exec:` script whose refusal already
//! decides their exit code** (#637).
//!
//! `handle_status` dropped the exec work, so the human view printed an empty `> scripts — sync
//! would run (0):` block and the JSON carried `"refused": []` — a non-zero exit with no reason.

use std::path::{Path, PathBuf};
use std::process::Command;

fn shall() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_shall"))
}

fn run(dir: &Path, args: &[&str]) -> (String, i32) {
    let out = Command::new(shall())
        .args(args)
        .env("SHALL_CONFIG_DIR", dir)
        .env("HOME", dir)
        .env("XDG_CONFIG_HOME", dir.join("xdg-config"))
        .env("XDG_DATA_HOME", dir.join("xdg-data"))
        .env("SHALL_DATA_DIR", dir.join("data"))
        .current_dir(dir)
        .stdin(std::process::Stdio::null())
        .output()
        .expect("the binary should run");
    (
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
        out.status.code().unwrap_or(-1),
    )
}

fn config_with_an_unapproved_script() -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!("shall-status-exec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).ok()?;
    let (_, code) = run(&dir, &["init"]);
    if code != 0 {
        return None;
    }
    std::fs::write(dir.join("setup.sh"), "echo setup\n").expect("the script writes");
    std::fs::write(
        dir.join("modules").join("starter.txt"),
        "exec:./setup.sh @runs=1\n",
    )
    .expect("the module writes");
    Some(dir)
}

#[test]
fn status_names_the_refused_exec_script_it_exits_over() {
    let Some(dir) = config_with_an_unapproved_script() else {
        return;
    };

    let (human, code) = run(&dir, &["check", "drift"]);
    assert_eq!(code, 2, "a refused script is drift:\n{human}");
    assert!(
        human.contains("never been approved"),
        "`check drift` exited over a refused script without naming the refusal:\n{human}"
    );
    assert!(
        !human.contains("would run (0)"),
        "`check drift` printed an empty scripts block instead of the refusal:\n{human}"
    );

    let (json, code) = run(&dir, &["check", "drift", "--json"]);
    assert_eq!(code, 2, "a refused script is drift:\n{json}");
    assert!(
        json.contains("never been approved"),
        "`check drift --json` carried no refusal for the script it exited over:\n{json}"
    );

    let (drift, code) = run(&dir, &["check", "drift"]);
    assert_eq!(code, 2, "`check drift` exits like `status`:\n{drift}");
    assert!(
        drift.contains("never been approved"),
        "`check drift` exited over a refused script without naming the refusal:\n{drift}"
    );
}
