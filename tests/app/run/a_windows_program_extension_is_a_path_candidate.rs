use super::*;

/// On Windows `shall run` / a shim must find `.cmd`, `.bat`, `.com` and `.ps1` programs on
/// PATH, not only `.exe`: npm installs `tsc.cmd`, scoop ships a `.ps1` shim, and
/// `CreateProcess` only appends `.exe` to a bare name. A resolved `.ps1` is launched through
/// PowerShell, the same way manager commands are.
#[tokio::test]
async fn a_windows_program_extension_is_a_path_candidate() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path().join("bin");
    tokio::fs::create_dir_all(&dir).await.unwrap();
    tokio::fs::write(dir.join("tsc.cmd"), b"@echo off\n")
        .await
        .unwrap();
    tokio::fs::write(dir.join("tsc.ps1"), b"Write-Output 'hi'\n")
        .await
        .unwrap();
    let path = std::env::join_paths([&dir]).unwrap();

    let names: Vec<String> = program_candidates(&dir, "tsc")
        .into_iter()
        .map(|c| c.file_name().unwrap().to_string_lossy().into_owned())
        .collect();

    #[cfg(windows)]
    {
        assert_eq!(
            names,
            vec!["tsc.exe", "tsc.cmd", "tsc.bat", "tsc.com", "tsc.ps1", "tsc"]
        );
        let found = real_program_on("tsc", Some(path)).await;
        assert!(found.ends_with("tsc.cmd"), "resolved to {found}");

        let ps1 = dir.join("tsc.ps1");
        let (program, _) =
            shall::core::launch::resolved_launch(ps1.as_os_str(), &["--version".into()]);
        assert_eq!(
            program.to_string_lossy().to_ascii_lowercase(),
            "powershell",
            "a resolved .ps1 must go through PowerShell, as manager commands do"
        );
    }
    #[cfg(not(windows))]
    {
        assert_eq!(names, vec!["tsc"]);
        assert_eq!(real_program_on("tsc", Some(path)).await, "tsc");
        assert!(shall::core::launch::WINDOWS_PROGRAM_EXTENSIONS.contains(&".cmd"));
    }
}
