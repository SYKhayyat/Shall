use super::*;

fn udp(p: u16) -> Rule {
    Rule::Port {
        port: p,
        proto: Proto::Udp,
    }
}

/// SSH arrives over TCP, so a UDP rule on the same port number does not keep the session
/// alive — neither by holding the door open nor by being the rule that is taken away.
#[test]
fn a_rule_on_the_other_protocol_does_not_hold_the_session_open() {
    assert_eq!(
        would_close_session(&[], true, &[udp(22)], Some(22)),
        Some(22),
        "a UDP rule on port 22 must not be read as keeping the TCP session open"
    );
    assert_eq!(
        would_close_session(&[udp(22)], false, &[], Some(22)),
        None,
        "closing a UDP rule on port 22 does not close the TCP session"
    );
    // The TCP rule on the same port still holds it open.
    assert_eq!(would_close_session(&[], true, &[port(22)], Some(22)), None);
}
