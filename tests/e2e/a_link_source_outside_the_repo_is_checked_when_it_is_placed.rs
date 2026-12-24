use crate::harness::{decl, Fixture};

/// A source outside the config repo can be installed by a package in the same run, so it is
/// not refused up front; the placing check still refuses one that is not there by then.
#[cfg(unix)]
mod hosting {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    pub(super) fn stub_cargo_creating(dir: &Path, source: &str) -> std::path::PathBuf {
        std::fs::create_dir_all(dir).unwrap();
        let script = dir.join("cargo");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nif [ \"$1\" = install ]; then\n  mkdir -p \"$(dirname \"{source}\")\"\n  printf 'set number\\n' > \"{source}\"\nfi\nexit 0\n"
            ),
        )
        .unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        dir.to_path_buf()
    }
}

#[cfg(unix)]
#[test]
fn a_link_source_outside_the_repo_is_checked_when_it_is_placed() {
    let f = Fixture::new("link-source-outside-repo");
    f.write("priority", "cargo\n");
    let source = f.root.join("installed-source").join("vimrc");
    let target = f.root.join("dest").join("vimrc");
    let stub = hosting::stub_cargo_creating(&f.root.join("stub-bin"), &decl(&source));
    f.write_module(&format!(
        "cargo:ripgrep\nlink:{} @target={}\n",
        decl(&source),
        decl(&target)
    ));

    let (out, code) = f.run_with_path(&stub, &["sync", "-y"]);
    assert_eq!(
        code, 0,
        "the source outside the repo was refused before the package that installs it ran:\n{out}"
    );
    assert!(
        target.is_symlink() || target.exists(),
        "the link was not placed after its source was installed:\n{out}"
    );
}
