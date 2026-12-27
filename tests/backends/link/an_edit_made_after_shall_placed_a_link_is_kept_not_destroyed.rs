//! #228: once a target had a `.shall-backup`, any later edit that turned the managed path back
//! into a regular file was deleted by the next sync with nothing kept — every rename-saving
//! editor (KDE's `QSaveFile`, `sed -i`, safe-write) does exactly that to a symlink. The owner's
//! ruling: keep the edit as the next `<target>.shall-backup.<n>`, place the declared version, say
//! so. The same rule for `@content`, for removal, and never for Shall's own previous write.

use super::*;

fn link_spec(source: &Path, target: &Path) -> PackageSpec {
    let mut options = shall::config::grammar::Options::default();
    options.set("target", target.to_string_lossy().to_string());
    PackageSpec {
        name: source.to_string_lossy().to_string(),
        backend: "link".into(),
        options,
        requires: vec![],
        present: true,
    }
}

/// What a rename-saving editor does: write a temporary beside the file, rename over it.
fn rename_save(target: &Path, text: &str) {
    let tmp = target.with_extension("tmp-save");
    std::fs::write(&tmp, text).unwrap();
    std::fs::rename(&tmp, target).unwrap();
}

#[tokio::test]
async fn an_edit_that_replaced_the_symlink_is_kept_and_the_link_put_back() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("dots-app.conf");
    let target = dir.path().join("app.conf");
    std::fs::write(&source, "declared\n").unwrap();
    std::fs::write(&target, "orig\n").unwrap();
    let inst = installer();

    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    assert!(target.is_symlink());
    rename_save(&target, "MY EDIT\n");

    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();

    assert!(target.is_symlink(), "the declared link was not put back");
    assert_eq!(
        std::fs::read_to_string(backup_path(&target)).unwrap(),
        "orig\n"
    );
    assert_eq!(
        std::fs::read_to_string(kept_edit_path(&target, 1)).unwrap(),
        "MY EDIT\n",
        "the user's edit exists nowhere on disk"
    );

    // A second edit is kept beside the first, not over it; a sync with nothing new keeps nothing.
    rename_save(&target, "SECOND EDIT\n");
    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    assert_eq!(
        std::fs::read_to_string(kept_edit_path(&target, 2)).unwrap(),
        "SECOND EDIT\n"
    );
    assert_eq!(kept_edits(&target).len(), 2);
}

#[tokio::test]
async fn an_edit_to_managed_content_is_kept_and_shalls_own_versions_are_not() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("app.conf");
    std::fs::write(&target, "PRISTINE ORIGINAL").unwrap();
    let inst = installer();

    inst.install(&[inline_spec(&target, "v1")], false)
        .await
        .unwrap();
    // The declaration changes: v1 is Shall's own write, not something to keep.
    inst.install(&[inline_spec(&target, "v2")], false)
        .await
        .unwrap();
    assert!(
        kept_edits(&target).is_empty(),
        "Shall kept a copy of its own output"
    );

    std::fs::write(&target, "user tweak").unwrap();
    inst.install(&[inline_spec(&target, "v3")], false)
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "v3");
    assert_eq!(
        std::fs::read_to_string(backup_path(&target)).unwrap(),
        "PRISTINE ORIGINAL"
    );
    assert_eq!(
        std::fs::read_to_string(kept_edit_path(&target, 1)).unwrap(),
        "user tweak"
    );
}

#[tokio::test]
async fn shalls_own_write_is_not_taken_for_the_original_when_nothing_was_there() {
    let dir = tempdir().unwrap();
    let target = dir.path().join("fresh.conf");
    let inst = installer();

    inst.install(&[inline_spec(&target, "v1")], false)
        .await
        .unwrap();
    inst.install(&[inline_spec(&target, "v2")], false)
        .await
        .unwrap();
    // Backing up v1 as "the original" made a later removal restore Shall's old output.
    assert!(!backup_path(&target).exists());

    inst.remove(
        &[target.to_string_lossy().to_string()],
        false,
        removal_token().await,
    )
    .await
    .unwrap();
    assert!(
        !target.exists(),
        "removal restored Shall's own earlier write"
    );
}

#[tokio::test]
async fn removing_the_declaration_keeps_the_edit_and_restores_the_original() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("dots-app.conf");
    let target = dir.path().join("app.conf");
    std::fs::write(&source, "declared\n").unwrap();
    std::fs::write(&target, "orig\n").unwrap();
    let inst = installer();

    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    rename_save(&target, "MY EDIT\n");
    inst.remove(
        &[target.to_string_lossy().to_string()],
        false,
        removal_token().await,
    )
    .await
    .unwrap();

    assert_eq!(std::fs::read_to_string(&target).unwrap(), "orig\n");
    assert_eq!(
        std::fs::read_to_string(kept_edit_path(&target, 1)).unwrap(),
        "MY EDIT\n"
    );
}

#[tokio::test]
async fn the_preview_names_the_file_the_run_keeps() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("dots-app.conf");
    let target = dir.path().join("app.conf");
    std::fs::write(&source, "declared\n").unwrap();
    std::fs::write(&target, "orig\n").unwrap();
    let inst = installer();
    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    rename_save(&target, "MY EDIT\n");

    let record = WrittenRecord::load(&dir.path().join("no-record-here")).unwrap();
    let predicted = edit_to_keep(&target, &record).expect("the edit is not previewed");
    inst.install(&[link_spec(&source, &target)], false)
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(predicted).unwrap(), "MY EDIT\n");
}

/// T1 still holds under C53: a decrypted secret is Shall's own write, so removing its line
/// deletes the plaintext rather than "keeping the user's edit" as a `.shall-backup.<n>` copy.
#[tokio::test]
async fn removing_a_secret_keeps_no_plaintext_copy() {
    let dir = tempdir().unwrap();
    let source = dir.path().join("token.enc");
    tokio::fs::write(&source, "THE SECRET").await.unwrap();
    let target = dir.path().join("token");

    let sandbox = Box::leak(Box::new(tempdir().unwrap()));
    let core = LinkBackendCore::new(
        CommandExecutor::new(false, false),
        Arc::new(Config::sandboxed(sandbox.path())),
    )
    .with_secret_providers(vec![shall::model::secret::SecretProvider {
        name: "plain".into(),
        os: None,
        replaces_shipped: false,
        decrypt: vec!["cat".into(), "{ref}".into()],
        stdout_only: true,
    }]);
    let inst = LinkInstallable {
        core: Arc::new(core),
    };

    inst.install(&[decrypt_spec(&source, &target, "plain")], false)
        .await
        .unwrap();
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "THE SECRET");

    inst.remove(
        &[target.to_string_lossy().to_string()],
        false,
        removal_token().await,
    )
    .await
    .unwrap();
    assert!(!target.exists());
    assert!(
        !kept_edit_path(&target, 1).exists(),
        "removal kept a plaintext copy of the secret"
    );
}
