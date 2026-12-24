use super::*;

#[test]
fn systemd_oncalendar_mapping() {
    let p = LinuxSystemdProvisioner;
    // every Monday 04:30 -> zero-padded time, full date wildcards, weekday name
    assert_eq!(p.map_cron_to_systemd("30 4 * * 1"), "Mon *-*-* 04:30:00");
    // daily midnight: no weekday constraint
    assert_eq!(p.map_cron_to_systemd("0 0 * * *"), "*-*-* 00:00:00");
    // @-macros pass through
    assert_eq!(p.map_cron_to_systemd("@daily"), "daily");
    assert_eq!(p.map_cron_to_systemd("@midnight"), "daily");
}

/// Six fields put seconds first and seven add a year last; reading six as a five-field cron
/// moved the job to a different day of the month.
#[test]
fn systemd_reads_the_seconds_and_year_fields_in_their_own_places() {
    let p = LinuxSystemdProvisioner;
    assert_eq!(
        p.map_cron_to_systemd("0 0 9 * * 1"),
        "Mon *-*-* 09:00:00",
        "seconds first: Mondays at 09:00, not the 9th at midnight"
    );
    assert_eq!(
        p.map_cron_to_systemd("30 0 9 1 6 * 2030"),
        "2030-6-1 09:00:30",
        "seven fields put the year last"
    );
}

/// An unknown macro is refused by name on every scheduler; it used to be accepted here and
/// widened to `daily`.
#[test]
fn an_unknown_macro_is_refused_by_every_scheduler() {
    let config = cfg("@fortnightly");
    assert!(LinuxSystemdProvisioner.refuse_unsupported(&config).is_err());
    assert!(MacLaunchdProvisioner.refuse_unsupported(&config).is_err());
    assert!(WindowsTaskProvisioner.refuse_unsupported(&config).is_err());
}
