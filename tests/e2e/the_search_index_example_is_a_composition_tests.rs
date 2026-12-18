use std::path::{Path, PathBuf};

use shall::backends::link::template_context;
use shall::config::grammar::{parse_document, Statement};
use shall::config::parser::HostFacts;
use shall::config::Config;
use shall::model::schedule::{schedule_config, words};

fn examples() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples")
}

fn facts() -> HostFacts {
    HostFacts {
        os: "linux".into(),
        arch: "x86_64".into(),
        host: "laptop".into(),
        family: "debian".into(),
        home: None,
        user: None,
        vars: Default::default(),
    }
}

/// `#73`'s shipped recoll workflow: no new `search:` noun, but a composition enforced so it
/// cannot rot. The module must parse into the package, the templated `link:`, and the two
/// `schedule:` timers, the template must render this machine's home into `topdirs`, and the
/// timers must build into valid schedules whose `run` invokes `recollindex` through `shall`.
#[test]
fn the_recoll_workflow_is_a_parseable_and_renderable_composition_of_existing_nouns() {
    let known = |_: &str| true;
    let search = std::fs::read_to_string(examples().join("modules/search.txt")).unwrap();
    let doc = parse_document(&examples().join("modules/search.txt"), &search, &known).unwrap();
    let stmts = doc.every_statement();
    let package = stmts.iter().any(|(s, _, _)| {
        matches!(s, Statement::Package(d) if d.backend.is_none() && d.selector.as_str() == "recoll")
    });
    assert!(package, "search module must declare the recoll package");
    let link = stmts.iter().find_map(|(s, _, _)| match s {
        Statement::Link(name, opts) => Some((name.as_str(), opts)),
        _ => None,
    });
    let (source, opts) = link.expect("search module must declare the recoll link");
    assert_eq!(source, "./modules/recoll.conf.tmpl");
    assert_eq!(opts.one("target"), Some("~/.config/recoll/recoll.conf"));
    assert_eq!(opts.one("template"), Some("true"));

    let template = std::fs::read_to_string(examples().join("modules/recoll.conf.tmpl")).unwrap();
    let ctx = template_context(&facts(), &Config::default(), Some(("u", "/home/u")));
    let mut tera = tera::Tera::default();
    tera.add_raw_template("config", &template).unwrap();
    let rendered = tera.render("config", &ctx).unwrap();
    assert!(
        rendered.contains("topdirs = /home/u/Documents/seforim"),
        "{rendered}"
    );
    assert!(
        rendered.contains("indexstemminglanguages = hebrew english"),
        "{rendered}"
    );
    for mime in [
        "application/pdf",
        "application/epub+zip",
        "text/markdown",
        "text/org",
        "text/plain",
    ] {
        assert!(
            rendered.contains(mime),
            "template must name {mime}: {rendered}"
        );
    }

    let schedules = std::fs::read_to_string(examples().join("schedules")).unwrap();
    let doc = parse_document(&examples().join("schedules"), &schedules, &known).unwrap();
    let schedules: Vec<_> = doc
        .every_statement()
        .into_iter()
        .filter_map(|(s, o, _)| match s {
            Statement::Schedule(name, opts) => Some((name.clone(), opts.clone(), o.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        schedules.len(),
        2,
        "the example ships a periodic and a boot run"
    );
    let periodic = schedules
        .iter()
        .find(|(name, _, _)| name == "recoll-index")
        .expect("the periodic schedule");
    let cfg = schedule_config(&periodic.0, &periodic.1, &periodic.2, &[]).unwrap();
    assert_eq!(cfg.cron, "0 */4 * * *");
    assert_eq!(cfg.persistent, Some(true));
    assert_eq!(words(&cfg.command), vec!["run", "--", "recollindex"]);
    let boot = schedules
        .iter()
        .find(|(name, _, _)| name == "recoll-index-boot")
        .expect("the boot schedule");
    let cfg = schedule_config(&boot.0, &boot.1, &boot.2, &[]).unwrap();
    assert_eq!(cfg.cron, "@reboot");
    assert_eq!(words(&cfg.command), vec!["run", "--", "recollindex"]);

    let profile = std::fs::read_to_string(examples().join("profiles/Search.txt")).unwrap();
    assert!(profile.lines().any(|l| l.trim() == "use search"));
}
