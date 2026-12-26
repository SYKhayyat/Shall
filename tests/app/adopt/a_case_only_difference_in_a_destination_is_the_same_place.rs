use super::*;

/// `~/.config/Vim/vimrc` and `~/.config/vim/VimRc` are one file on Windows, so a declaration
/// already naming one of them must be recognised when the other spelling is offered.
#[test]
fn a_case_only_difference_in_a_destination_is_the_same_place() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join("Vim")).unwrap();
    let a = dir.path().join("Vim").join("vimrc");
    let b = dir.path().join("vim").join("VimRc");

    let same = same_place(&a, &b);
    if cfg!(windows) {
        assert!(
            same,
            "{} and {} name the same file",
            a.display(),
            b.display()
        );
    } else {
        assert!(!same, "a case-sensitive filesystem has two files here");
    }
}
