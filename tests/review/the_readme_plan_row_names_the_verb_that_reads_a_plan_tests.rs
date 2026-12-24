//! **A table that pairs `plan` with `apply` sends a reader to a verb that refuses a plan file.**
//!
//! `apply` writes declaration lines (`apt:jq`), `execute` runs a plan `plan` froze — and the
//! binary's own message after `shall plan` says `run \`shall execute <plan>\``. The README's
//! "Plan, lock, reproduce" row named `apply`, contradicting the command's own help and the
//! "Everyday" table two sections above it.

#[test]
fn the_readme_plan_row_names_the_verb_that_reads_a_plan() {
    let readme = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/README.md"))
        .expect("README.md");
    let row = readme
        .lines()
        .find(|l| l.starts_with("| `plan` /"))
        .expect("the README's plan row moved or was deleted");

    assert!(
        row.contains("`execute`"),
        "the README's plan row names {row:?}; the verb that reads a plan file is `execute`"
    );
    assert!(
        !row.contains("`apply`"),
        "the README's plan row still names `apply`, which writes declaration lines and refuses \
         a plan file: {row:?}"
    );
}
