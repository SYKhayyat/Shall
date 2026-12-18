//! `#167` route 2: `export --from-declaration --format ansible|nix` writes the same command
//! sequence as bash, in a playbook or a Nix activation-script expression.

use crate::harness::Fixture;

#[cfg(unix)]
fn stub_cargo(f: &Fixture) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let stub = f.root.join("stub-bin");
    std::fs::create_dir_all(&stub).unwrap();
    let script = stub.join("cargo");
    std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    stub
}

#[cfg(unix)]
#[test]
fn ansible_and_nix_exports_write_their_own_files_with_the_same_command() {
    let f = Fixture::new("167-formats");
    f.write("priority", "cargo\n");
    let stub = stub_cargo(&f);
    f.write_module("cargo:ripgrep\n");

    let (out, code) = f.run_with_path(
        &stub,
        &["export", "--from-declaration", "--format", "ansible"],
    );
    assert_eq!(code, 0, "ansible export failed:\n{out}");
    let playbook = std::fs::read_to_string(f.root.join("playbook.yml")).unwrap();
    assert!(playbook.contains("ansible.builtin.shell:"), "{playbook}");
    assert!(
        playbook.contains("cargo install -- pv ripgrep")
            || playbook.contains("cargo install -- ripgrep"),
        "{playbook}"
    );

    let (out, code) = f.run_with_path(&stub, &["export", "--from-declaration", "--format", "nix"]);
    assert_eq!(code, 0, "nix script export failed:\n{out}");
    let expr = std::fs::read_to_string(f.root.join("bootstrap.nix")).unwrap();
    assert!(
        expr.contains("pkgs.writeShellScript \"shall-bootstrap\""),
        "{expr}"
    );
    assert!(
        expr.contains("cargo install --") && expr.contains("ripgrep"),
        "{expr}"
    );
    if let Ok(result) = std::process::Command::new("nix-instantiate")
        .arg("--parse")
        .arg(f.root.join("bootstrap.nix"))
        .output()
    {
        assert!(
            result.status.success(),
            "nix rejected the exported expression:\n{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}

#[cfg(unix)]
#[test]
fn nix_without_a_source_still_takes_the_native_manifest_path() {
    let f = Fixture::new("167-native-nix");
    let (out, _code) = f.run(&["export", "--format", "nix", "--stdout"]);
    // An empty fixture has no managed nix/nixos package, so the native manifest renderer
    // refuses with its own sentence. The point is that it reached that renderer rather than
    // being treated as a script that needs `--from-declaration`/`--from-scan`.
    assert!(
        out.contains("no packages map to shall-packages.nix")
            && !out.contains("needs exactly one source"),
        "the native NixOS module export was treated as a script:\n{out}"
    );
}
