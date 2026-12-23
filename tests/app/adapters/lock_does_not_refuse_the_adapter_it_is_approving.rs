use super::*;

/// `shall lock` is the command that approves an unapproved adapter file. The registry built
/// before the command runs must not tell the user to run `shall lock` while they are in it.
#[test]
fn lock_does_not_refuse_the_adapter_it_is_approving() {
    let f = crate::harness::Fixture::new("adapters-lock-does-not-refuse-itself");
    f.write(
        "adapters/backends.toml",
        "[[backend]]\nname = \"paru\"\nbinary = \"paru\"\ninstall_args = [\"-S\"]\nremove_args = [\"-R\"]\nlist_args = [\"-Q\"]\n",
    );
    let (out, code) = f.run(&["lock"]);
    assert!(code == 0, "{out}");
    assert!(
        !out.contains("has never been approved"),
        "the approving command refused the file it was approving:\n{out}"
    );
    assert!(
        out.contains("adapters/backends.toml"),
        "lock did not report approving the adapter file:\n{out}"
    );
}
