use super::*;

#[test]
fn cron_accepts_five_fields_six_fields_and_macros_and_refuses_garbage() {
    for good in ["30 4 * * 1", "0 30 4 * * 1", "@daily", "0 2 * * *"] {
        assert!(validate_cron(good).is_ok(), "{} was refused", good);
    }
    assert!(validate_cron("not a cron").is_err());
}

/// Only the documented macro names are macros. Anything else beginning with `@` is a typo or a
/// word no cron daemon runs, and the systemd mapper used to widen it into `daily`.
#[test]
fn a_macro_outside_the_documented_set_is_refused() {
    for good in [
        "@reboot",
        "@hourly",
        "@daily",
        "@midnight",
        "@weekly",
        "@monthly",
        "@yearly",
        "@annually",
    ] {
        assert!(
            validate_cron(good).is_ok(),
            "`{good}` was refused: {:?}",
            validate_cron(good)
        );
    }
    for bad in ["@fortnightly", "@reboto", "@daily extra", "@"] {
        let err = validate_cron(bad).expect_err(bad);
        assert!(
            err.contains("macro"),
            "`{bad}`: the refusal should name the macros, got {err:?}"
        );
    }
}

/// The validator is this crate's own since `#193` (the `cron` crate it replaced pulled in the
/// unmaintained `chrono`). What cron daemons accept, it accepts — including `0` for Sunday, which
/// the old crate refused — and every way a field can be wrong is named.
#[test]
fn every_cron_field_form_is_accepted_and_every_malformed_one_is_refused() {
    for good in [
        "0 0 * * 0",
        "0 0 * * 7",
        "0 0 * * sun",
        "0 9-17 * * Mon-Fri",
        "*/15 * * * *",
        "0 0 1,15 * *",
        "0 0 ? * 1",
        "0 0 1 jan-mar *",
        "0 0 0 1 1 * 2030",
        "5-55/10 * * * *",
    ] {
        assert!(
            validate_cron(good).is_ok(),
            "`{good}` was refused: {:?}",
            validate_cron(good)
        );
    }
    for (bad, says) in [
        ("* * * *", "has 4"),
        ("60 * * * *", "outside the minute field's range, 0–59"),
        ("0 24 * * *", "outside the hour"),
        ("0 0 32 * *", "outside the day of month"),
        ("0 0 * 13 *", "outside the month"),
        ("0 0 * * 8", "outside the day of week"),
        ("0 0 * foo *", "`foo` is not a month"),
        ("5-1 * * * *", "backwards range"),
        ("*/0 * * * *", "`/0` is not a step"),
        ("1,,2 * * * *", "empty item"),
        ("? * * * *", "`?` is not a minute"),
    ] {
        let err = validate_cron(bad).expect_err(bad);
        assert!(err.contains(says), "`{bad}`: expected {says:?} in {err:?}");
    }
}
