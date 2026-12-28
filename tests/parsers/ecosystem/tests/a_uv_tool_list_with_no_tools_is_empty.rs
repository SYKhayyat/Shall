use super::*;

/// `uv tool list` with nothing installed prints `No tools installed` with no trailing period.
/// That is uv's empty answer, not a package named `No` at version `tools`.
#[test]
fn a_uv_tool_list_with_no_tools_is_empty() {
    let pkgs = uv_tool_list("No tools installed\n", "uv").expect("uv's own empty answer");
    assert!(
        pkgs.is_empty(),
        "an empty uv listing became packages: {:?}",
        pkgs.iter()
            .map(|p| (p.name.as_str(), p.version.as_deref()))
            .collect::<Vec<_>>()
    );
}
