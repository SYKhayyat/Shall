//! **A resolved secret written in the documented quoted form keeps its digest and restriction**
//! (#644).
//!
//! `"${secret:token}"` resolves to the quoted value `"TOPSECRET"`. The next projection without
//! decrypting classified that quoted value as an ordinary Nix literal, emptied the digest
//! record, and the run after that released the secret-bearing generated module to 0644.

#![cfg(unix)]

use super::*;

fn mode_of(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[tokio::test]
async fn a_quoted_resolved_secret_keeps_its_digest_and_restriction() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let cfg = dir.path().join("nixos");
    let data = dir.path().join("data");
    std::fs::create_dir_all(&cfg).unwrap();
    std::fs::write(
        cfg.join("configuration.nix"),
        format!("{{ ... }}: {{ imports = [ ./{} ]; }}\n", GENERATED),
    )
    .unwrap();
    std::fs::create_dir_all(&data).unwrap();

    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    mock.answer_everything_with(Ok(shall::core::executor::DryRunOutput::new().into()));
    let exec = CommandExecutor::with_layer(
        false,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = Arc::new(
        NixosBackendCore::new(exec, cfg.clone(), true).with_storage(cfg.clone(), data.clone()),
    );
    let generated = core.generated_path();
    let record = data.join("nixos-generated-secret.json");

    // First write: the reference was resolved into the quoted plaintext.
    let mut resolved = packages(&[]);
    resolved
        .config_text
        .push(("nix.access-tokens".to_string(), "\"TOPSECRET\"".to_string()));
    core.write_and_switch_with_secret(&resolved, Switch::Always, true)
        .await
        .expect("the first write runs");
    assert_eq!(
        mode_of(&generated) & 0o077,
        0,
        "the secret module is restricted"
    );

    // A later projection without decrypting, with a port change to force a write.
    let mut second = core.declared().expect("the written module reads back");
    assert!(
        second
            .config_text
            .iter()
            .any(|(attr, value)| attr == "nix.access-tokens" && value == "\"TOPSECRET\""),
        "the fixture did not read the quoted secret back: {:?}",
        second.config_text
    );
    second.tcp_ports.insert(23231);
    core.write_and_switch(&second, Switch::Always)
        .await
        .expect("the second write runs");
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        !record_text.contains("\"value_digests\":[]"),
        "the quoted secret emptied its digest record: {record_text}"
    );
    assert_eq!(
        mode_of(&generated) & 0o077,
        0,
        "the generated file holding the quoted secret was released"
    );

    // One more projection without decrypting: the record must still hold the secret's digest.
    let mut third = core.declared().expect("the written module reads back");
    third.tcp_ports.insert(23232);
    core.write_and_switch(&third, Switch::Always)
        .await
        .expect("the third write runs");
    assert_eq!(
        mode_of(&generated) & 0o077,
        0,
        "the secret-bearing module was released to 0644 while the plaintext remained"
    );
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        record_text.contains("shall-packages.nix"),
        "the secret record was dropped while the plaintext remained: {record_text}"
    );

    // Only removing the secret line releases the file and drops the record.
    let mut fourth = core.declared().expect("the written module reads back");
    fourth
        .config_text
        .retain(|(attr, _)| attr != "nix.access-tokens");
    fourth.tcp_ports.insert(23233);
    core.write_and_switch(&fourth, Switch::Always)
        .await
        .expect("the fourth write runs");
    assert_ne!(
        mode_of(&generated) & 0o077,
        0,
        "the generated file stayed restricted after the secret line was removed"
    );
    let record_text = std::fs::read_to_string(&record).unwrap_or_default();
    assert!(
        !record_text.contains("shall-packages.nix"),
        "the secret record stayed after the secret line was removed: {record_text}"
    );
    assert!(
        !std::fs::read_to_string(&generated)
            .unwrap_or_default()
            .contains("TOPSECRET"),
        "the removed secret is still in the generated file"
    );
}
