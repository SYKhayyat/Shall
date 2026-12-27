use super::*;

/// `ufw status verbose` prints `ALLOW OUT` for an outbound rule. That rule does not open the
/// port to incoming traffic, and reading it as in force made `sync` skip opening it and made
/// `purge-undeclared` try to delete a rule the declaration never managed.
#[test]
fn an_outbound_rule_is_not_an_open_incoming_port() {
    let out = "Status: active\n\
               \n\
                    To                         Action      From\n\
                    --                         ------      ----\n\
               53/udp                     ALLOW OUT   Anywhere\n\
               22/tcp                     ALLOW IN    Anywhere\n";
    let rules = shipped("ufw").parse_rules(out);
    let rendered: Vec<String> = rules.iter().map(|r| r.to_string()).collect();
    assert_eq!(
        rendered,
        vec!["22/tcp"],
        "an outbound rule must not be read as an incoming port: {rendered:?}"
    );
}
