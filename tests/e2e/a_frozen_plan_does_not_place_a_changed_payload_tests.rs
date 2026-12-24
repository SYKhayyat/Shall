//! A frozen plan whose declaration's payload changed after the plan was written must not place
//! the changed payload: the digest it froze no longer matches, so the plan is stale and the
//! current declaration must not be rebuilt in its place.

use crate::harness::Fixture;

#[test]
fn a_frozen_plan_does_not_place_a_changed_payload() {
    let f = Fixture::new("execute-changed-payload");
    let source = f.cfg().join("files").join("hello.txt");
    std::fs::create_dir_all(source.parent().unwrap()).unwrap();
    std::fs::write(&source, "hello\n").unwrap();
    f.write("profiles/Default", "use base\n");
    f.write("active", "Default\n");
    f.write("priority", "apt\n");
    let dest = f.root.join(".motd");
    let src = source.to_string_lossy().to_string();
    f.write(
        "modules/base.txt",
        &format!(
            "link:{} @target={},content=original\n",
            src,
            dest.display()
        ),
    );

    let (out, code) = f.run(&["plan", "--out", "p.json"]);
    assert!(matches!(code, 0 | 2), "`plan` failed:\n{out}");
    let frozen = std::fs::read_to_string(f.root.join("p.json")).expect("plan file");
    assert!(
        !frozen.contains("original"),
        "the plan file carried the payload text:\n{frozen}"
    );

    f.write(
        "modules/base.txt",
        &format!(
            "link:{} @target={},content=changed\n",
            src,
            dest.display()
        ),
    );
    let (out, code) = f.run(&["execute", "p.json", "--yes"]);
    assert_eq!(code, 0, "`execute` failed:\n{out}");
    assert!(
        !dest.exists(),
        "`execute` placed the current declaration's changed payload ({})\n{out}",
        dest.display()
    );
}
