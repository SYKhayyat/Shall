//! **`docs/start-here.md` calls every preview read-only while `plan` writes its own document.**
//!
//! The exemption is ruled (Q15, II.8b): `--dry-run plan` writes the plan file exactly as `plan`
//! does, because that file is the preview. The safety page said `plan` and every `--dry-run`
//! were read-only without naming the exception, so a reader running `shall --dry-run plan` saw a
//! file appear that the page promised could not.

#[test]
fn start_here_names_the_plan_exception_to_read_only() {
    let page = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/start-here.md"))
        .expect("docs/start-here.md");
    let section = page
        .split_once("## Checking never changes anything")
        .expect("start-here's read-only section moved")
        .1
        .split_once("\n## ")
        .expect("start-here's read-only section never ends")
        .0;

    assert!(
        section.contains("shall-plan.json"),
        "start-here calls previews read-only without saying that `plan` writes its plan \
         document (default `shall-plan.json`) even under `--dry-run`: {section}"
    );
    assert!(
        !section.contains("`shall plan`, `shall eval`"),
        "start-here still calls `shall plan` read-only without naming its exception"
    );
}
