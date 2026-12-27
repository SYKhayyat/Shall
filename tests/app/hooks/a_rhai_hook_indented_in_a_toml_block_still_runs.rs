use super::*;

#[tokio::test]
async fn a_rhai_hook_indented_in_a_toml_block_still_runs() {
    // TOML multi-line strings routinely arrive with a leading newline and indentation, which
    // is exactly how the example config writes them.
    let dir = tempfile::tempdir().expect("a temp dir");
    let marker = dir.path().join("ran");
    let command = touch_command(&marker);
    let hooks = hooks_with(&format!(
        "\n  #rhai\n  let ran = sh_ok(\"{}\");\n  if !ran {{ throw \"sh_ok said no\"; }}\n",
        rhai_string(&command)
    ));
    hooks.run_hook("after_install", "pkg").await.unwrap();
    assert!(
        marker.exists(),
        "the indented Rhai hook never reached the shell: its command left no marker"
    );
}
