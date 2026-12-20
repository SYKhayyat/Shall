//! `shall add cargo:bat` said "`cargo:bat` does not exist on this machine" (#253): anything
//! `add` did not recognise was read as a path, so a package line and an unknown scheme were both
//! refused as missing files. A `scheme:rest` that is not on disk is now refused as what it is.

use std::process::Command;

fn add(source: &str) -> (String, i32) {
    let root = tempfile::TempDir::new().unwrap();
    let cfg = root.path().join("config");
    let run = |args: &[&str]| {
        let out = Command::new(env!("CARGO_BIN_EXE_shall"))
            .args(args)
            .env("SHALL_CONFIG_DIR", &cfg)
            .env("HOME", &cfg)
            .env("XDG_CONFIG_HOME", cfg.join("xdg-config"))
            .env("XDG_DATA_HOME", cfg.join("xdg-data"))
            .env("SHALL_DATA_DIR", root.path().join("data"))
            .current_dir(root.path())
            .stdin(std::process::Stdio::null())
            .output()
            .expect("the binary should run");
        (
            format!(
                "{}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            ),
            out.status.code().unwrap_or(-1),
        )
    };
    let (out, code) = run(&["init"]);
    assert_eq!(code, 0, "{out}");
    run(&["add", source])
}

#[test]
fn a_package_line_is_pointed_at_apply() {
    let (out, code) = add("cargo:bat");
    assert_ne!(code, 0, "{out}");
    assert!(!out.contains("does not exist on this machine"), "{out}");
    assert!(out.contains("shall apply cargo:bat"), "{out}");
}

#[test]
fn an_unknown_scheme_is_named_with_the_shapes_add_takes() {
    let (out, code) = add("nosuchscheme:foo");
    assert_ne!(code, 0, "{out}");
    assert!(!out.contains("does not exist on this machine"), "{out}");
    assert!(
        out.contains("`nosuchscheme:`") && out.contains("github:owner/repo"),
        "{out}"
    );
}

#[test]
fn a_missing_path_is_still_a_missing_path() {
    let (out, code) = add("./no-such-module.txt");
    assert_ne!(code, 0, "{out}");
    assert!(out.contains("does not exist on this machine"), "{out}");
}

#[test]
fn a_plain_http_fetch_is_refused_before_the_network() {
    let (out, code) = add("http://127.0.0.1:9/module.txt");
    assert_ne!(code, 0, "{out}");
    assert!(
        out.contains("HTTPS") || out.contains("https"),
        "the refusal does not name the secure scheme:\n{out}"
    );
}
