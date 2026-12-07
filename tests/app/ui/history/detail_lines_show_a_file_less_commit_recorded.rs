use super::*;

/// `shall heal` records its repairs as a commit carrying no file (`II.103`, `C35`), so the panel
/// for it has no manifest line to show and the body is the whole answer. Before this, the panel
/// said "No manifest changes in this commit." — true, and the reason a person asking why the
/// machine changed overnight got nothing to read.
#[test]
fn detail_lines_show_a_file_less_commit_recorded() {
    let c = cv_recorded(
        "a1b2c3d",
        "shall heal: 2 repairs",
        &["- reinstalled apt:jq", "- removed apt:pv"],
    );
    let lines = detail_lines(&c);
    let said = lines.join("\n");

    assert!(
        said.contains("Recorded in this commit:"),
        "the panel did not say the commit recorded anything:\n{said}"
    );
    assert!(
        said.contains("reinstalled apt:jq") && said.contains("removed apt:pv"),
        "the repairs the commit is the only record of are not on the panel:\n{said}"
    );
    assert!(
        !said.contains("No manifest changes"),
        "the panel replaced the record with the note it was meant to replace:\n{said}"
    );
}

/// A commit that changed no file **and** says nothing is still worth a sentence: it exists on
/// the timeline and a reader who selects it must not get a blank panel.
#[test]
fn an_empty_body_still_says_there_were_no_manifest_changes() {
    let c = cv("a1b2c3d", "something old", &[]);
    assert!(
        detail_lines(&c)
            .iter()
            .any(|l| l.contains("No manifest changes")),
        "{:?}",
        detail_lines(&c)
    );
}
