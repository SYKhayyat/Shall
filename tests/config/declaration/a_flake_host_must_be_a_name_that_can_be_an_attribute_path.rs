//! **`[nixos] flake` reaches an argv, so it is validated as a name** (`#299`, owner ruling
//! 2026-12-10).
//!
//! It is used as `nixos-rebuild switch --flake <dir>#<host>`, where the host is an attribute path
//! inside the flake. A value carrying a space, a `#` or a Nix expression is not a host that is
//! merely spelled oddly — it is a *different installable* than the one the person meant, which is
//! the same class of mistake the package-name refusals exist for. So it is refused at load, by
//! name, with the reason.

use super::*;

fn parse(text: &str) -> std::result::Result<Config, String> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(shall::config::PREFERENCES_FILE_NAME);
    fs::write(&path, text).unwrap();
    Config::from_file(&path).map_err(|e| e.to_string())
}

#[test]
fn a_flake_host_naming_an_attribute_path_is_accepted() {
    let config = parse("[nixos]\nflake = \"desktop\"\n").expect("a plain host name");
    assert_eq!(config.nixos.flake.as_deref(), Some("desktop"));

    // Dots and dashes are how real hosts are spelled: `nixosConfigurations."my-box.lan"`.
    let config = parse("[nixos]\nflake = \"my-box.lan\"\n").expect("a dotted host name");
    assert_eq!(config.nixos.flake.as_deref(), Some("my-box.lan"));
}

#[test]
fn a_flake_value_that_is_not_a_host_name_is_refused_rather_than_interpolated() {
    for bad in [
        "two words",
        "desktop#other",
        "${throw 1}",
        "desktop;rm -rf /",
        "",
    ] {
        let error = parse(&format!("[nixos]\nflake = \"{bad}\"\n"))
            .expect_err(&format!("`{bad}` is not a host name and must be refused"));
        assert!(
            error.contains("flake") && error.contains("host name"),
            "the refusal names the key and says what it wanted: {error}"
        );
    }
}
