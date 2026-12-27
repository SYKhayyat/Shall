use super::*;

#[tokio::test]
async fn a_rhai_hook_can_reach_the_shell() {
    // The bug: this arm had `print` and nothing else, so the shipped example config's
    // `exec("systemctl enable docker")` — and any `sh` — was a call to a function no engine
    // in this binary had ever registered.
    let dir = tempfile::tempdir().expect("a temp dir");
    let marker = dir.path().join("ran");
    let command = touch_command(&marker);
    let hooks = hooks_with(&format!(
        "#rhai\nlet ran = sh_ok(\"{}\");\nif !ran {{ throw \"sh_ok said no\"; }}\n",
        rhai_string(&command)
    ));
    hooks.run_hook("after_install", "pkg").await.unwrap();
    assert!(
        marker.exists(),
        "the Rhai hook never reached the shell: its command left no marker"
    );
}
