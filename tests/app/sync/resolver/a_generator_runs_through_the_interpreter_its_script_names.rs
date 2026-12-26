use super::*;

/// A `generate:` script is launched the way every other script is — through its shebang, or
/// this platform's shell when it has none — never as a raw file.
///
/// Spawning the file directly works on Unix only because the file may carry an execute bit, and
/// never on Windows, where `CreateProcess` will not start a non-PE image. The empty script here
/// has no shebang, so the platform default runs it: `sh` on Unix, `powershell -File` on Windows.
#[tokio::test]
async fn a_generator_runs_through_the_interpreter_its_script_names() {
    let mut r = repo(&[
        ("priority", "cargo\n"),
        ("active", "Work\n"),
        ("profiles/Work", "use tools\n"),
        ("modules/tools.txt", "generate:./gen\n"),
        ("gen", ""),
    ]);
    r.config.allow_generators = true;

    let locks = r.config.layout().locks_dir();
    std::fs::create_dir_all(&locks).unwrap();
    let body = "";
    let ledger = format!(
        "[approvals]\n\"generate:./gen\" = \"{}\"\n",
        shall::core::hook_lock::hash_script(body)
    );
    std::fs::write(shall::core::hook_lock::HookLedger::path_in(&locks), ledger).unwrap();

    resolve(&r)
        .await
        .expect("the approved generator must run through an interpreter, not as a raw file");
}
