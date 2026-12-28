//! The tests that mirror `verbs::upgrade`, one folder per inline test module.

mod a_corrupt_pin_file_refuses_the_upgrade_before_any_writer_runs;
mod a_failed_upgrade_still_re_records_the_pins_that_moved;
mod a_security_dry_run_json_is_a_document;
mod skipped_note_names_the_reason;
mod steps_scope_tests;
mod typed_pin_tests;
