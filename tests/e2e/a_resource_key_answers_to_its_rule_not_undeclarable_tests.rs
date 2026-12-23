//! `shall protected <resource key>` answered "protected: yes" for `link:`, `service:` and `shim:`
//! keys, with a reason that was false of them, while `sync` tore them down freely.
//!
//! The guard's extras path checks a `protected_packages` rule against the key or its basename
//! and skips the declarability test — a `link:` line is declarable by its own grammar. The
//! inspector split the argument with `split_removal_target`, got `(None, "link:…")`, and asked
//! the package question, which called every resource undeclarable.

use crate::harness::Fixture;

impl Fixture {
    /// The row for one queried key: `(protected, reason)`.
    fn protected_row(&self, name: &str) -> (bool, String) {
        let (out, code) = self.run(&["protected", name]);
        assert_eq!(code, 0, "`protected {name}` exited {code}:\n{out}");
        let line = out
            .lines()
            .find(|l| l.starts_with(name))
            .unwrap_or_else(|| panic!("no row for `{name}` in:\n{out}"));
        let rest = line[name.len()..].trim_start();
        let yes = rest.starts_with("yes");
        let reason = rest
            .trim_start_matches("yes")
            .trim_start_matches("no")
            .trim()
            .to_string();
        (yes, reason)
    }
}

#[test]
fn a_resource_key_with_no_rule_is_not_protected() {
    let f = Fixture::new("protected-resource-keys");
    for key in [
        "link:/home/u/.vimrc",
        "service:nginx",
        "shim:my-tool",
        "setting:org.gnome.desktop.interface/color-scheme@value=prefer-dark",
    ] {
        let (yes, reason) = f.protected_row(key);
        assert!(
            !yes,
            "`shall protected {key}` says the guard protects it — {reason}\n\n\
             The extras teardown checks only `protected_packages`, and no rule names it."
        );
        assert!(
            !reason.contains("no line can hold") && !reason.contains("no package line"),
            "the reason given for `{key}` is the undeclarable sentence, which is false of a \
             resource a grammar line can hold: {reason}"
        );
    }
}

#[test]
fn a_resource_key_its_rule_matches_is_protected_by_that_rule() {
    let f = Fixture::new("protected-resource-rule");
    std::fs::write(
        f.cfg().join("preferences.toml"),
        "[guard]\nprotected_packages = [\"f3\"]\n",
    )
    .unwrap();

    let (yes, reason) = f.protected_row("link:/home/u/dest/f3");
    assert!(
        yes,
        "`protected_packages` names this resource's basename and the constructor refuses its \
         teardown, so the inspector owes the same answer; it said: {reason}"
    );
    assert!(
        reason.contains("config rule"),
        "the answer does not name the rule that decides it: {reason}"
    );
}
