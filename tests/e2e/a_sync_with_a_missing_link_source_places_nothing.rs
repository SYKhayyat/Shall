use crate::harness::{decl, Fixture};

/// **A sync that cannot place every line places none of them and says so.**
///
/// The `link:` source check ran per resource inside the apply pass, so a run whose second line
/// named a file that is not there failed after the first line had already been placed and
/// recorded — exit 1, no "Placed" summary, and a link on disk the run said it had not made
/// (`#378`). The check is now an objection, asked before anything is applied.
#[test]
fn a_sync_with_a_missing_link_source_places_nothing() {
    let f = Fixture::new("sync-missing-link-source");
    std::fs::create_dir_all(f.cfg().join("dotfiles")).unwrap();
    std::fs::write(f.cfg().join("dotfiles/vimrc"), "set number\n").unwrap();
    std::fs::create_dir_all(f.root.join("dest")).unwrap();
    let good = f.root.join("dest").join("vimrc");
    let missing = f.root.join("dest").join("missing");
    f.write(
        "modules/starter.txt",
        &format!(
            "link:./dotfiles/vimrc @target={}\nlink:./missingfile @target={}\n",
            decl(&good),
            decl(&missing)
        ),
    );

    let (out, code) = f.run(&["sync", "-y"]);
    assert_ne!(code, 0, "the run must fail over the missing source:\n{out}");
    assert!(
        out.contains("missingfile"),
        "the failure must name the line whose source is missing:\n{out}"
    );
    assert!(
        !good.exists() && !good.is_symlink(),
        "the valid line declared before the missing one was placed anyway:\n{out}"
    );
    assert!(
        !missing.exists() && !missing.is_symlink(),
        "nothing may be placed at the target of the refused line:\n{out}"
    );
}
