use super::*;

/// Every table `preferences.toml` can hold, as `Config` itself writes them. Driven from the
/// struct rather than listed, so a table added without `deny_unknown_fields` fails here instead
/// of going quiet — which is how `[guard]`, `[sandbox]` and `[remove]` were missed (#242).
fn tables() -> Vec<String> {
    let value = toml::Value::try_from(Config::default()).unwrap();
    value
        .as_table()
        .unwrap()
        .iter()
        .filter(|(_, v)| v.is_table())
        .map(|(k, _)| k.clone())
        .collect()
}

fn parse(text: &str) -> std::result::Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(shall::config::PREFERENCES_FILE_NAME);
    fs::write(&path, text).unwrap();
    Config::from_file(&path).map_err(|e| e.to_string())
}

#[test]
fn the_tables_whose_silence_costs_a_refusal_are_among_those_checked() {
    let tables = tables();
    for name in ["guard", "sandbox", "remove"] {
        assert!(
            tables.iter().any(|t| t == name),
            "`[{name}]` is not enumerated, so the test below would not cover it: {tables:?}"
        );
    }
}

#[test]
fn a_key_no_table_has_is_refused_in_every_table() {
    let mut silent = Vec::new();
    for table in tables() {
        match parse(&format!("[{table}]\nzz_no_such_key = 1\n")) {
            Ok(_) => silent.push(table),
            Err(message) => assert!(
                message.contains("zz_no_such_key"),
                "`[{table}]` refused, but without naming the key:\n{message}"
            ),
        }
    }
    assert!(
        silent.is_empty(),
        "these tables drop an unknown key without a word: {silent:?}"
    );
}

/// The reported typos, and the spelling each one missed — the right spelling must still hold.
#[test]
fn the_reported_misspellings_are_refused_and_the_real_keys_still_parse() {
    for (wrong, right) in [
        (
            "[guard]\ndeny_package = [\"hexyl\"]\n",
            "[guard]\ndeny_packages = [\"hexyl\"]\n",
        ),
        (
            "[guard]\nprotect_packages = [\"cargo\"]\n",
            "[guard]\nprotected_packages = [\"cargo\"]\n",
        ),
        (
            "[sandbox]\nrequire_bwarp = true\n",
            "[sandbox]\nrequire_bwrap = true\n",
        ),
        (
            "[sandbox]\nfallback_allow = false\n",
            "[sandbox]\nfallback_allowed = false\n",
        ),
        (
            "[remove]\npurge_config = true\n",
            "[remove]\npurge = true\n",
        ),
    ] {
        assert!(parse(wrong).is_err(), "accepted a misspelling:\n{wrong}");
        if let Err(message) = parse(right) {
            panic!("refused the real key:\n{right}\n{message}");
        }
    }
    let config = parse("[guard]\ndeny_packages = [\"hexyl\"]\n").unwrap();
    assert_eq!(config.guard.deny_packages, vec!["hexyl".to_string()]);
}
