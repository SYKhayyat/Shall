use super::*;

/// `#267`: Windows starts a trigger-start service on an event and stops it when it idles, so a
/// `running` line for one never holds. `smphost` was running when `adopt` read it and stopped by
/// the next `plan`. The row lists them, `adopt` leaves them out by name, and the switch or
/// `--all-services` (which passes `false` here) takes them.
#[test]
fn windows_leaves_out_what_it_starts_on_demand() {
    let row = shipped("windows-sc");
    assert!(
        !row.list_triggered.is_empty(),
        "the windows row lists its trigger-start services"
    );
    let triggered = row.triggered_names("SERVICE_NAME: smphost\nSERVICE_NAME: W32Time\n");

    let mut listed = row.parse_list("SERVICE_NAME: SMPHost\nSERVICE_NAME: Spooler\n");
    mark_triggered(&mut listed, &triggered);
    let [smphost, spooler] = &listed[..] else {
        panic!("{listed:?}")
    };

    let reason = left_out_of_adoption(smphost, &[], true).expect("left out by default");
    assert!(reason.contains("on demand"), "{reason}");
    assert_eq!(
        left_out_of_adoption(smphost, &[], false),
        None,
        "the switch takes it"
    );
    assert_eq!(
        left_out_of_adoption(spooler, &[], true),
        None,
        "not triggered, offered"
    );
}

/// Only Windows has trigger-start services; any other row that gains the field owes a reason.
#[test]
fn only_windows_lists_services_started_on_demand() {
    for init in providers(vec![]) {
        assert_eq!(
            !init.list_triggered.is_empty(),
            init.name == "windows-sc",
            "`{}`",
            init.name
        );
    }
}
