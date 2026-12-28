pub use shall::app::Backends;
pub use shall::core::CommandExecutor;
pub use shall::verbs::perform_maintenance;
pub use shall::verbs::plan::{
    approve_adapters, approve_exec_scripts, approve_generate_commands, build_and_write_locks,
    resolve_for_approval,
};
pub use shall::verbs::prelude::*;
pub use shall::verbs::setup::*;
pub use shall::verbs::sync::{enforce_policy, print_flight_plan};
mod a_failed_vendor_force_restore_keeps_the_replaced_file;
mod a_failed_vendor_leaves_nothing_behind_and_can_be_retried;
mod a_local_module_file_is_vendored;
mod a_previewed_try_runs_no_container;
mod a_rolled_back_canary_fails_the_run;
mod an_editor_name_resolves_through_path_like_every_other_launch;
mod answers_layer_onto_config;
mod config_from_answers_round_trips_through_toml;
mod config_template_actually_parses_and_matches_the_defaults;
mod omitted_snapshot_count_keeps_base_default;
mod the_shipped_example_parses_too;
mod the_template_documents_no_setting_that_would_disarm_the_guard;
mod the_template_index_names_every_key_the_file_takes;
