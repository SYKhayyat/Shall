use super::*;

/// The Windows row cannot use `netsh advfirewall set allprofiles firewallpolicy`, which takes a
/// pair of directions and so changes both when only one was declared. Each direction is set on
/// its own by `Set-NetFirewallProfile`, with the profile's own policy words.
#[test]
fn windows_default_policy_uses_powershell_and_the_profiles_own_words() {
    let win = shipped("windows-defender");

    assert_eq!(
        win.default_command(Direction::Incoming, "deny")
            .expect("windows sets an incoming policy"),
        vec![
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Set-NetFirewallProfile -All -DefaultInboundAction Block",
        ]
    );
    assert_eq!(
        win.default_command(Direction::Incoming, "allow")
            .expect("windows sets an incoming policy"),
        vec![
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Set-NetFirewallProfile -All -DefaultInboundAction Allow",
        ]
    );
    assert_eq!(
        win.default_command(Direction::Outgoing, "deny")
            .expect("windows sets an outgoing policy"),
        vec![
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Set-NetFirewallProfile -All -DefaultOutboundAction Block",
        ]
    );

    // N5: the row restores what Windows itself ships, not an empty policy.
    assert_eq!(
        win.reset_policy_command(Direction::Incoming)
            .expect("windows restores its own incoming default"),
        vec![
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Set-NetFirewallProfile -All -DefaultInboundAction Block",
        ]
    );
    assert_eq!(
        win.reset_policy_command(Direction::Outgoing)
            .expect("windows restores its own outgoing default"),
        vec![
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Set-NetFirewallProfile -All -DefaultOutboundAction Allow",
        ]
    );
}
