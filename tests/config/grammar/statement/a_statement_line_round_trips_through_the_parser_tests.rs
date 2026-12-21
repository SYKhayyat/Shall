//! Every declaration kind renders back to a line that parses to the same statement (#311).
//!
//! `Statement::line()` is the one writer beside the parser. This fence computes the population
//! from [`ResourceKind::ALL`], parses a representative line of every kind (with options, so the
//! writer cannot silently drop them), renders it, parses that again, and demands the two models
//! are equal. A writer that loses one option or changes a name shape goes red here.

use shall::config::grammar::statement::{parse, ResourceKind, Statement};
use shall::config::grammar::Origin;

const BACKENDS: &[&str] = &["nix", "cargo", "apt"];

fn known_backend(name: &str) -> bool {
    BACKENDS.contains(&name)
}

fn origin() -> Origin {
    Origin::new("modules/starter.txt", 1)
}

fn sample(kind: ResourceKind) -> String {
    match kind {
        ResourceKind::Repo => {
            "repo:apt:ppa:example/thing @url=https://example.invalid/thing".to_string()
        }
        ResourceKind::Shim => "shim:ripgrep @source=/tmp/rg,scope=user".to_string(),
        ResourceKind::Schedule => {
            "schedule:nightly @cron=0 4 * * *,run=run -- /bin/true,enabled=true".to_string()
        }
        ResourceKind::Service => "service:nginx @enabled=true,status=running".to_string(),
        ResourceKind::Link => "link:./src.txt @target=/tmp/dst,backup=true".to_string(),
        ResourceKind::Setting => {
            "setting:org.gnome.desktop.interface/color-scheme @value=prefer-dark".to_string()
        }
        ResourceKind::Exec => "exec:./bin/setup.sh @runs=1,undo=./bin/undo.sh".to_string(),
        ResourceKind::Generate => "generate:./bin/gen.sh".to_string(),
        ResourceKind::Dotfiles => "dotfiles:./dotfiles @target=/tmp/home".to_string(),
        ResourceKind::Firewall => "firewall:default/incoming @value=deny".to_string(),
        ResourceKind::Dir => "dir:/tmp/fence-dir @mode=0755,owner=root".to_string(),
        ResourceKind::Clone => {
            "clone:github:owner/repo @dir=fence-clone,rev=latest,on-dirty=report".to_string()
        }
    }
}

#[test]
fn every_declaration_kind_renders_back_to_the_same_statement() {
    for kind in ResourceKind::ALL {
        let line = sample(*kind);
        let stmt = parse(&origin(), &line, &known_backend)
            .unwrap_or_else(|e| panic!("sample for `{kind}` does not parse: {line}: {e}"));
        assert_eq!(
            stmt.kind(),
            Some(*kind),
            "sample parsed as the wrong kind: {line}"
        );
        let rendered = stmt.line();
        assert!(
            !rendered.contains('\n'),
            "`{kind}` rendered a line that is not one line: {rendered:?}"
        );
        let reparsed = parse(&origin(), &rendered, &known_backend).unwrap_or_else(|e| {
            panic!("`{kind}` rendered `{rendered}` and the parser refused it: {e}")
        });
        assert_eq!(
            reparsed, stmt,
            "`{kind}` did not round-trip file -> model -> file: wrote `{rendered}`"
        );
    }
}

#[test]
fn the_other_statement_forms_render_back_to_themselves_too() {
    let lines = [
        "apt:ripgrep",
        "cargo:ripgrep @version=1.6",
        "absent:apt:libreoffice @until=2030-01-01T00:00:00Z",
        "invariant:seforim @path=/tmp/seforim,backed-by=restic:b2:repo,max-age=7d",
        "use editors",
        "use workstation(user=shaul, gpu=nvidia)",
        "param gpu",
        "param gpu = none",
        "exclude heavy",
        "intersect security",
        "-vim",
        "name = value",
        "(Work | gaming) & security",
    ];
    for line in lines {
        let stmt = parse(&origin(), line, &known_backend)
            .unwrap_or_else(|e| panic!("sample `{line}` does not parse: {e}"));
        let rendered = stmt.line();
        let reparsed = parse(&origin(), &rendered, &known_backend).unwrap_or_else(|e| {
            panic!("`{line}` rendered `{rendered}` and the parser refused it: {e}")
        });
        assert_eq!(
            reparsed, stmt,
            "`{line}` did not round-trip: wrote `{rendered}`"
        );
    }
}

#[test]
fn a_quoted_package_name_keeps_its_quotes() {
    let line = "cargo:\"Mozilla Firefox\"";
    let stmt = parse(&origin(), line, &known_backend).expect("quoted name parses");
    let rendered = stmt.line();
    assert_eq!(rendered, line, "a quoted name lost its quotes");
    let reparsed = parse(&origin(), &rendered, &known_backend).expect("rendered parses");
    assert_eq!(
        reparsed,
        Statement::Package(match stmt {
            Statement::Package(d) => d,
            other => panic!("unexpected {other:?}"),
        })
    );
}
