//! `execute --yes` applies the resources frozen in the plan, not whatever the manifests
//! declare after they drifted.

use crate::harness::Fixture;

#[test]
fn a_frozen_plan_places_its_own_resources_not_the_current_ones() {
    let f = Fixture::new("execute-frozen-resources");
    let source = f.cfg().join("files").join("hello.txt");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, "hello\n").unwrap();
    f.write("profiles/Default", "use base\n");
    f.write("active", "Default\n");
    f.write("priority", "apt\n");
    let hello = f.root.join(".hello");
    let bye = f.root.join(".bye");
    let src = source.to_string_lossy().to_string();
    f.write(
        "modules/base.txt",
        &format!("link:{} @target={}\n", src, hello.display()),
    );

    let (out, code) = f.run(&["plan", "--out", "p.json"]);
    assert!(matches!(code, 0 | 2), "`plan` failed:\n{out}");
    let frozen = std::fs::read_to_string(f.root.join("p.json")).expect("plan file");
    assert!(
        frozen.contains(".hello"),
        "the plan did not freeze the declared target:\n{frozen}"
    );

    f.write(
        "modules/base.txt",
        &format!("link:{} @target={}\n", src, bye.display()),
    );
    let (out, code) = f.run(&["execute", "p.json", "--yes"]);
    assert_eq!(code, 0, "`execute` failed:\n{out}");
    assert!(
        hello.exists(),
        "`execute` did not place the resource the plan named ({})\n{out}",
        hello.display()
    );
    assert!(
        !bye.exists(),
        "`execute` placed the current declaration's target, which the plan never named ({})\n{out}",
        bye.display()
    );
}
