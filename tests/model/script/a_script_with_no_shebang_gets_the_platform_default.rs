use super::*;

#[test]
fn a_script_with_no_shebang_gets_the_platform_default() {
    let launch = launch_for(Path::new("/tmp/hook"), "echo hi\n").expect("launch");
    if cfg!(windows) {
        assert_eq!(launch.program, "powershell");
        assert!(
            launch.args.iter().any(|a| a == "-NoProfile"),
            "{:?}",
            launch
        );
        assert!(launch.args.iter().any(|a| a == "-File"), "{:?}", launch);
    } else {
        assert_eq!(launch.program, "sh");
        assert_eq!(launch.args.len(), 1);
    }
}

/// A `.bat` or `.cmd` with no shebang was launched as itself before shebangs were read, and
/// PowerShell's `-File` refuses it.
#[cfg(windows)]
#[test]
fn a_batch_file_is_not_handed_to_powershell() {
    for name in ["C:/cfg/gen.bat", "C:/cfg/gen.CMD"] {
        let launch = launch_for(std::path::Path::new(name), "@echo off").unwrap();
        assert!(!launch.args.iter().any(|a| a == "-File"), "{launch:?}");
    }
}
