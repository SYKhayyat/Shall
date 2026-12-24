use super::*;

/// A user row with `replaces_shipped = true` takes a shipped row's place and `shall adapters`
/// reports it as in force and as replacing a shipped one.
#[test]
fn a_replacement_is_reported_in_force_and_as_replacing_a_shipped_row() {
    let f = crate::harness::Fixture::new("adapters-replacement-reported");
    f.write(
        "adapters/backends.toml",
        "[[backend]]\nname = \"npm\"\nbinary = \"npm\"\ninstall_args = [\"install\"]\nremove_args = [\"remove\"]\nlist_args = [\"list\"]\nreplaces_shipped = true\n",
    );
    let (out, code) = f.run(&["lock"]);
    assert_eq!(code, 0, "{out}");
    let (stdout, _stderr, _code) = f.run_split(&["adapters", "--json"]);
    let rows: serde_json::Value = serde_json::from_str(&stdout).expect("adapters --json is JSON");
    let backends = rows
        .as_array()
        .expect("a list of surfaces")
        .iter()
        .find(|row| row["surface"] == "backends")
        .expect("the backends surface is surveyed");
    assert_eq!(backends["rows_in_force"], 1, "{backends}");
    assert_eq!(backends["standing"], "in use", "{backends}");
    assert_eq!(backends["replaces_shipped"], 1, "{backends}");
}
