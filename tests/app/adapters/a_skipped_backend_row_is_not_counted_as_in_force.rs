use super::*;

/// A `[[backend]]` row whose name a built-in already has is skipped, so it is not a row in
/// force and the survey must not report one.
#[test]
fn a_skipped_backend_row_is_not_counted_as_in_force() {
    let f = crate::harness::Fixture::new("adapters-skipped-row-not-in-force");
    f.write(
        "adapters/backends.toml",
        "[[backend]]\nname = \"npm\"\nbinary = \"npm\"\ninstall_args = [\"install\"]\nremove_args = [\"remove\"]\nlist_args = [\"list\"]\n",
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
    assert_eq!(
        backends["rows_in_force"], 0,
        "the only row was skipped, so nothing is in force: {backends}"
    );
    assert_ne!(
        backends["standing"], "in use",
        "a skipped row does not make the surface in use: {backends}"
    );
}
