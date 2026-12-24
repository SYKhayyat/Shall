use super::*;

#[test]
fn a_non_applying_block_does_not_shadow_the_top_level_name() {
    // The block does not apply on this host, so the unconditional line below it is the
    // occurrence in force and the profile is active.
    let body = "when host == desktop {\n  Work\n}\nWork\n";
    let entries = read(body, "laptop").unwrap();
    let work: Vec<&ActiveEntry> = entries.iter().filter(|e| e.name == "Work").collect();
    assert_eq!(work.len(), 1, "{:?}", work);
    assert!(work[0].on, "{:?}", work);
    assert_eq!(on(body, "laptop"), ["Work"]);
    assert!(activating_entry(&entries, "Work").is_some());
}

#[test]
fn a_gate_that_does_not_apply_here_is_not_already_active() {
    let entries = read("when host == desktop {\n  Work\n}\n", "laptop").unwrap();
    assert!(activating_entry(&entries, "Work").is_none());
}
