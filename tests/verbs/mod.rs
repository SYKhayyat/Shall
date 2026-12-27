//! Mirrors for verb modules whose inline tests have moved out of `src/`.

mod apply;
mod check;
mod cleanup;
mod declare;
mod plan;
mod setup;
mod sync;
mod upgrade;
mod watch_signature;

mod an_overwrite_refusal_is_a_refusal_and_not_a_failure;
mod verbs_are_reachable_tests;

mod ephemeral;

mod a_scan_names_every_channel_it_found_and_cannot_carry;
mod an_export_names_the_firewall_dir_and_clone_lines_it_cannot_carry;
