use super::*;

/// N4: the default policy is expressible where the firewall has one...
#[test]
fn a_default_policy_becomes_the_firewalls_own_verb() {
    let cmd = shipped("ufw")
        .default_command(Direction::Incoming, "deny")
        .expect("ufw sets a default");
    assert_eq!(cmd, vec!["ufw", "default", "deny", "incoming"]);

    // firewalld's `--set-target` takes zone targets, not the declaration's two words, and a
    // row that passes them through fails on a Fedora machine with `INVALID_TARGET`.
    let fd = shipped("firewalld");
    assert_eq!(
        fd.default_command(Direction::Incoming, "deny")
            .expect("firewalld sets an incoming policy"),
        vec!["firewall-cmd", "--permanent", "--set-target=DROP"]
    );
    assert_eq!(
        fd.default_command(Direction::Incoming, "allow")
            .expect("firewalld sets an incoming policy"),
        vec!["firewall-cmd", "--permanent", "--set-target=ACCEPT"]
    );
    // A word the row does not translate is passed through, not swallowed.
    assert_eq!(
        fd.default_command(Direction::Incoming, "REJECT")
            .expect("firewalld sets an incoming policy"),
        vec!["firewall-cmd", "--permanent", "--set-target=REJECT"]
    );

    // N5: removing a declared policy restores the firewall's own default, and each row names
    // the command that means that for it.
    assert_eq!(
        shipped("ufw")
            .reset_policy_command(Direction::Incoming)
            .expect("ufw restores its own default"),
        vec!["ufw", "default", "deny", "incoming"]
    );
    assert_eq!(
        shipped("ufw")
            .reset_policy_command(Direction::Outgoing)
            .expect("ufw restores its own default"),
        vec!["ufw", "default", "allow", "outgoing"]
    );
    assert_eq!(
        fd.reset_policy_command(Direction::Incoming)
            .expect("firewalld restores its own default"),
        vec!["firewall-cmd", "--permanent", "--set-target=default"]
    );
}
