use super::*;

/// `allow_write` is permission to write, and `<ReadOnly>` is its refusal.
///
/// The home mount was pushed with `config.allow_write` as the `read_only` flag, so a writable
/// sandbox mounted `%USERPROFILE%` read-only and a read-only request mounted it writable.
#[test]
fn the_home_mount_is_read_only_only_when_write_is_refused() {
    let home = shall::core::account::home().expect("this account has a home");
    assert!(
        home.exists(),
        "fixture needs the home to exist for the mount to be emitted: {}",
        home.display()
    );

    let writable = SandboxConfig {
        allow_home: true,
        allow_write: true,
        ..Default::default()
    };
    let wsb = Sandbox::generate_wsb_config("cmd", &[], &writable);
    assert!(
        wsb.contains("<ReadOnly>false</ReadOnly>"),
        "the writable sandbox mounted its home read-only:\n{wsb}"
    );
    assert!(!wsb.contains("<ReadOnly>true</ReadOnly>"), "{wsb}");

    let refused = SandboxConfig {
        allow_home: true,
        allow_write: false,
        ..Default::default()
    };
    let wsb = Sandbox::generate_wsb_config("cmd", &[], &refused);
    assert!(
        wsb.contains("<ReadOnly>true</ReadOnly>"),
        "a read-only sandbox mounted its home writable:\n{wsb}"
    );
    assert!(!wsb.contains("<ReadOnly>false</ReadOnly>"), "{wsb}");
}
