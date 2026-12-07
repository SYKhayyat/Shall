use super::*;

/// A managed rewrite replaced the file with a fresh `0600` temp, so an executable `@content`
/// script lost its `x` bit and a world-readable config became unreadable to the service that
/// reads it — on every sync, whatever the user had set. A secret is the one write that must
/// not inherit: it is `0600` whatever it replaces.
#[cfg(unix)]
#[tokio::test]
async fn a_rewrite_keeps_the_mode_of_what_it_replaces() {
    use std::os::unix::fs::PermissionsExt;
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o7777;
    let dir = tempdir().unwrap();
    let exec = CommandExecutor::new(false, false);

    for kept in [0o755, 0o644, 0o640, 0o600] {
        let through_executor = dir.path().join(format!("exec-{kept:o}"));
        std::fs::write(&through_executor, "old").unwrap();
        std::fs::set_permissions(&through_executor, std::fs::Permissions::from_mode(kept)).unwrap();
        exec.write_atomic(&through_executor, "new").await.unwrap();
        assert_eq!(std::fs::read_to_string(&through_executor).unwrap(), "new");
        assert_eq!(mode(&through_executor), kept, "write_atomic over {kept:o}");

        let through_persist = dir.path().join(format!("persist-{kept:o}"));
        std::fs::write(&through_persist, "old").unwrap();
        std::fs::set_permissions(&through_persist, std::fs::Permissions::from_mode(kept)).unwrap();
        shall::utils::file::persist(&through_persist, "new").unwrap();
        assert_eq!(mode(&through_persist), kept, "persist over {kept:o}");
    }

    // A new ordinary file is what any other program would create: 0666 less the umask.
    let umask = {
        let probe = dir.path().join("probe");
        std::fs::write(&probe, "").unwrap();
        0o666 & !mode(&probe)
    };
    let fresh = dir.path().join("fresh");
    exec.write_atomic(&fresh, "new").await.unwrap();
    assert_eq!(mode(&fresh), 0o666 & !umask, "a new managed file");

    let secret = dir.path().join("secret");
    std::fs::write(&secret, "old").unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
    exec.write_secret(&secret, "new").await.unwrap();
    assert_eq!(mode(&secret), 0o600, "a secret over a 0644 file");
}
