use super::*;

/// The word `imports` inside a comment is not a list. Inserting into the commented-out list
/// ends the comment line early and writes invalid Nix into somebody's boot configuration.
#[test]
fn the_import_goes_into_the_real_list_not_the_commented_one() {
    let body = "{ config, pkgs, ... }:\n{\n  # imports = [ ./old.nix ];\n  \
                imports = [ ./hardware.nix ];\n}\n";
    let out = with_import(body, GENERATED).expect("editable");
    assert!(
        out.contains("imports = [\n    ./shall-packages.nix ./hardware.nix ];"),
        "{out}"
    );
    assert!(
        !out.contains("# imports = [\n    ./shall-packages.nix"),
        "the insertion landed inside the comment:\n{out}"
    );
}

/// A bracket inside a comment after the word `imports` must not be the insertion point either.
#[test]
fn a_comment_bracket_does_not_catch_the_insertion() {
    let body = "{ config, pkgs, ... }:\n{\n  # for imports see [nixos.org/manual]\n  \
                imports = [ ./hardware.nix ];\n}\n";
    let out = with_import(body, GENERATED).expect("editable");
    assert!(
        out.contains("imports = [\n    ./shall-packages.nix ./hardware.nix ];"),
        "{out}"
    );
    assert!(
        !out.contains("# for imports see [\n    ./shall-packages.nix"),
        "the insertion landed at the comment's bracket:\n{out}"
    );
}
