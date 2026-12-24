use super::*;

/// `@exclusive=true` claims the incoming perimeter, so it belongs on the one line that owns
/// that perimeter and nowhere else.
#[test]
fn an_exclusive_incoming_default_is_the_only_place_exclusive_belongs() {
    assert!(pv("firewall:default/incoming@value=deny,exclusive=true").is_ok());
    assert!(pv("firewall:default/incoming@value=allow,exclusive=false").is_ok());

    let err = pv("firewall:default/incoming@value=deny,exclusive=maybe").unwrap_err();
    assert!(
        err.what
            .contains("takes `@exclusive=true` or `@exclusive=false`"),
        "{}",
        err
    );

    let err = pv("firewall:default/outgoing@value=allow,exclusive=true").unwrap_err();
    assert!(err.what.contains("takes no `exclusive`"), "{}", err);

    let err = pv("firewall:22/tcp@exclusive=true").unwrap_err();
    assert!(err.what.contains("takes no `exclusive`"), "{}", err);
}
