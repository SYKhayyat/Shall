//! **A deleted `firewall:default/incoming @value=allow` line puts the deny back on NixOS.**
//!
//! Dropping `networking.firewall.enable = false` from the generated module hands the policy
//! back to NixOS's own default — an enabled firewall — which closes the session port just as the
//! adapter path's `ufw default deny incoming` does. The lockout check has to count that reset.
use super::*;

#[test]
fn an_explicit_allow_that_disappears_is_a_deny_returning() {
    assert!(
        default_incoming_becomes_deny(None, Some(false)),
        "clearing `enable = false` hands the policy to NixOS's enabled default"
    );
    assert!(
        default_incoming_becomes_deny(Some(true), Some(false)),
        "declaring the deny is still a deny to answer for"
    );
}

#[test]
fn a_policy_that_does_not_tighten_is_not_counted() {
    assert!(
        !default_incoming_becomes_deny(None, None),
        "an undeclared policy with nothing written before it changes nothing"
    );
    assert!(
        !default_incoming_becomes_deny(None, Some(true)),
        "the firewall was already enabled, so dropping the explicit line does not tighten it"
    );
    assert!(
        !default_incoming_becomes_deny(Some(false), Some(true)),
        "declaring the allow opens the firewall rather than closing it"
    );
    assert!(
        !default_incoming_becomes_deny(Some(true), Some(true)),
        "re-declaring a deny that is already in force changes no policy"
    );
}
