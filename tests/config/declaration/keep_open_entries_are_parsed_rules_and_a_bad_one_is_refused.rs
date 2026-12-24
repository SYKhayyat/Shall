use super::*;

fn parse(text: &str) -> std::result::Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(shall::config::PREFERENCES_FILE_NAME);
    fs::write(&path, text).unwrap();
    Config::from_file(&path).map_err(|e| e.to_string())
}

/// A `keep_open` entry is written as on a `firewall:` line; one that cannot parse is refused
/// when the file loads rather than silently matching nothing.
#[test]
fn a_keep_open_entry_that_cannot_parse_is_refused_at_load() {
    let e = parse("[guard]\nkeep_open = [\"22\"]\n")
        .expect_err("a subject with no protocol must be refused at load");
    assert!(e.contains("keep_open"), "{e}");
}

/// Entries are compared as parsed rules, not as strings, and `"*"` matches every subject.
#[test]
fn keep_open_matches_by_the_parsed_rule() {
    let cfg = parse("[guard]\nkeep_open = [\"022/TCP\", \"default/incoming\"]\n")
        .expect("these are legal firewall subjects");
    let port = shall::model::firewall::Rule::Port {
        port: 22,
        proto: shall::model::firewall::Proto::Tcp,
    };
    let other = shall::model::firewall::Rule::Port {
        port: 80,
        proto: shall::model::firewall::Proto::Tcp,
    };
    assert!(cfg.firewall_kept_open(&port));
    assert!(!cfg.firewall_kept_open(&other));
    assert!(
        cfg.firewall_kept_open(&shall::model::firewall::Rule::Default {
            direction: shall::model::firewall::Direction::Incoming,
        })
    );
    let all = parse("[guard]\nkeep_open = [\"*\"]\n").expect("star is legal");
    assert!(all.firewall_kept_open(&other));
}
