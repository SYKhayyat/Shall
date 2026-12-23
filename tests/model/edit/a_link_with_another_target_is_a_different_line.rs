use super::*;

#[test]
fn a_link_with_another_target_is_a_different_line() {
    // One source can be linked to two destinations; deleting one declaration must leave the
    // other alone.
    let f = fx(&[(
        "modules/links.txt",
        "link:./dotfiles/vimrc@target=~/.config/vimrc\n\
         link:./dotfiles/vimrc @target=~/.vimrc\n",
    )]);
    let file = f.layout.module_file(&ModuleName::literal("links"));
    editor(&f)
        .remove_from(&[file], "link:./dotfiles/vimrc @target=~/.vimrc")
        .unwrap();
    let body = read(&f, "modules/links.txt");
    assert!(
        body.contains("link:./dotfiles/vimrc@target=~/.config/vimrc"),
        "{}",
        body
    );
    assert!(
        !body.contains("link:./dotfiles/vimrc @target=~/.vimrc"),
        "{}",
        body
    );
}
