// The parse gate refuses an edit when `nix-instantiate --parse` fails. It also fails for reasons
// about the machine, not the text — a read-only store answers "creating directory
// /nix/store/.links: Read-only file system" — and calling that "does not parse as Nix" sends the
// reader to hunt for a syntax error in a file that has none.

use super::*;

#[test]
fn only_an_error_located_in_the_edited_text_is_called_a_parse_error() {
    let dest = Path::new("/etc/nixos/configuration.nix");
    let script = Path::new("/tmp/.tmpAbC123");
    let located = |what: &str| {
        format!(
            "error: {what}\n       at {}:1:7:\n            1| {{ a = ; }}\n",
            script.display()
        )
    };

    for stderr in [
        located("syntax error, expecting expression"),
        located("undefined variable 'b'"),
    ] {
        let said = nix_parse_refusal(dest, script, &stderr);
        assert!(said.contains("does not parse as Nix"), "{said}");
        assert!(said.contains("/etc/nixos/configuration.nix"), "{said}");
        assert!(said.contains("nothing was written"), "{said}");
    }

    for stderr in [
        "error: creating directory \"/nix/store/.links\": Read-only file system",
        "error: cannot connect to socket at '/nix/var/nix/daemon-socket/socket'",
        "",
    ] {
        let said = nix_parse_refusal(dest, script, stderr);
        assert!(!said.contains("does not parse"), "{stderr:?}: {said}");
        assert!(said.contains("could not check"), "{stderr:?}: {said}");
        assert!(said.contains("nothing was written"), "{stderr:?}: {said}");
        assert!(
            said.contains(stderr.trim()),
            "the tool's own words are kept: {said}"
        );
    }
}
