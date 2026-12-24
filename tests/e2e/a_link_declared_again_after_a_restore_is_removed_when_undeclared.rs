use crate::harness::{decl, Fixture};

/// The restored sentinel exists only to cover a crash between the rename and the extras ledger
/// save. Left in place after a completed restore, a later declaration that created a fresh link
/// was treated as the restored original and its teardown left the link on disk.
#[test]
fn a_link_declared_again_after_a_restore_is_removed_when_undeclared() {
    let f = Fixture::new("redeclared_link_removed");
    let active = f.cfg().join("profiles").join("Main");
    let mut profile = std::fs::read_to_string(&active).unwrap();
    profile.push_str("\nuse extras\n");
    std::fs::write(&active, profile).unwrap();
    f.write("dotfiles/source.conf", "from source\n");

    let dest = f.root.join("dest.conf");
    std::fs::write(&dest, "original\n").unwrap();
    let line = format!(
        "link:{} @target={}\n",
        decl(&f.cfg().join("dotfiles/source.conf")),
        decl(&dest)
    );
    f.write("modules/extras.txt", &line);

    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        std::fs::read_to_string(&dest).unwrap(),
        "from source\n",
        "the link was not placed: {out}"
    );

    // Undeclaring restores the original.
    f.write("modules/extras.txt", "");
    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "{out}");
    assert_eq!(
        std::fs::read_to_string(&dest).unwrap(),
        "original\n",
        "the undeclared link did not restore the original: {out}"
    );

    // The restored original is gone; declaring the same link again makes a fresh one with no
    // backup, so the next teardown must remove it rather than trust a stale restored marker.
    std::fs::remove_file(&dest).unwrap();
    f.write("modules/extras.txt", &line);
    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        std::fs::symlink_metadata(&dest).is_ok(),
        "the re-declared link was not placed: {out}"
    );

    f.write("modules/extras.txt", "");
    let (out, code) = f.run(&["-y", "sync"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        std::fs::symlink_metadata(&dest).is_err(),
        "the undeclared link was left in place after an earlier restore: {out}"
    );
}
