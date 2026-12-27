use super::*;

/// An editor named by `$EDITOR`/`$VISUAL` is resolved through PATH the same way every other
/// launch is. On Windows a bare `code` must become `code.cmd`, which `CreateProcess` can start
/// and a bare name cannot.
#[test]
fn an_editor_name_resolves_through_path_like_every_other_launch() {
    let target = std::path::Path::new("/tmp/the-target");

    if cfg!(windows) {
        let dir = std::env::temp_dir().join(format!("shall-editor-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let shim = dir.join("fakeedit.cmd");
        std::fs::write(&shim, "@echo off\n").unwrap();

        let old = std::env::var_os("PATH");
        let joined = match &old {
            Some(old) => {
                std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(old)))
                    .unwrap()
            }
            None => dir.clone().into_os_string(),
        };
        std::env::set_var("PATH", &joined);
        let (program, args) = editor_command_line("fakeedit", target);
        match &old {
            Some(old) => std::env::set_var("PATH", old),
            None => std::env::remove_var("PATH"),
        }
        let _ = std::fs::remove_dir_all(&dir);

        assert!(
            program.to_ascii_lowercase().ends_with("fakeedit.cmd"),
            "the editor was spawned by bare name instead of its PATH shim: {program}"
        );
        assert_eq!(args, vec![target.to_string_lossy().to_string()]);
    } else {
        let (program, args) = editor_command_line("fakeedit", target);
        assert_eq!(program, "fakeedit");
        assert_eq!(args, vec![target.to_string_lossy().to_string()]);
    }
}
