use async_trait::async_trait;
use dashmap::DashMap;
pub use shall::backends::nixos::*;
pub use shall::core::executor::MockExecutor;
pub use shall::core::{
    BackendCore, CommandExecutor, Error, Installable, MetadataProvider, Package, PackageSpec,
    Queryable, Result,
};
pub use std::collections::{BTreeMap, BTreeSet};
pub use std::path::{Path, PathBuf};
use std::sync::Arc;
pub use tracing::{debug, info};

fn dry_core() -> (
    NixosBackendCore,
    Arc<DashMap<std::path::PathBuf, String>>,
    Arc<MockExecutor>,
) {
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec = CommandExecutor::with_layer(
        true,
        false,
        mock.clone(),
        vfs.clone(),
        Arc::new(DashMap::new()),
    );
    let core = NixosBackendCore::new(
        exec,
        std::env::temp_dir().join("shall-nixos-test-cfg"),
        true,
    );
    (core, vfs, mock)
}
fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|s| s.to_string()).collect()
}
fn packages(items: &[&str]) -> Module {
    Module {
        packages: set(items),
        ..Module::default()
    }
}
mod a_comment_naming_the_module_is_not_an_import;
mod a_config_attribute_is_read_back_with_the_module;
mod a_dry_run_records_the_generated_file_instead_of_writing_it;
mod a_dry_run_unplace_removes_nothing;
#[cfg(unix)]
mod a_failed_switch_rolls_the_system_profile_back;
mod a_flake_names_its_host_and_the_file_that_imports_the_module;
mod a_name_carrying_nix_syntax_is_refused_not_interpolated;
mod a_package_write_carries_the_services_and_ports_it_knows_nothing_about;
mod a_parse_check_that_could_not_run_is_not_called_a_parse_error;
mod a_quoted_resolved_secret_keeps_its_digest_and_restriction;
mod a_real_unplace_still_removes_and_forgives_already_gone;
mod a_refused_import_leaves_no_generated_file_behind;
mod a_registered_backend_reads_the_layout_the_config_names;
mod a_secret_in_config_text_restricts_the_generated_file;
mod a_secret_in_the_old_store_is_refused_with_the_configured_roots;
mod a_secret_removed_from_the_module_releases_the_generated_file;
mod a_service_declaration_is_split_into_what_nix_says_and_what_the_init_does;
mod a_shape_with_nowhere_to_put_it_is_refused;
mod a_switch_is_not_skipped_because_the_file_already_matches;
mod a_widened_secret_module_is_restricted_again;
mod an_empty_set_still_renders_a_valid_module;
mod an_existing_import_is_recognised_however_it_was_written;
mod an_existing_imports_list_gains_an_entry_rather_than_a_second_list;
mod an_import_word_in_a_comment_is_not_a_list_to_edit;
mod an_old_format_secret_record_keeps_the_file_restricted_when_an_ordinary_value_changes;
mod an_old_format_secret_record_keeps_the_generated_file_restricted;
mod an_unreadable_generated_file_is_not_read_as_absent;
mod escalated_place_stages_beside_the_destination_and_renames;
mod every_edited_configuration_is_written_for_nix_to_parse;
mod every_rendered_shape_is_written_for_nix_to_parse;
mod module_resolve_secrets_replaces_all_config_text_entries;
mod render_with_secrets_fails_on_missing_secret;
mod render_with_secrets_injects_config_text_values;
mod services_and_ports_are_rendered_where_nixos_reads_them;
mod substitute_secrets_leaves_text_without_secrets_unchanged;
mod substitute_secrets_replaces_secret_references;
mod substitute_secrets_returns_error_for_missing_secret;
mod the_escalated_half_of_a_dry_run_never_stages_a_real_temp_file;
mod the_generated_file_is_a_nixos_module_naming_its_packages;
mod the_import_goes_inside_the_attribute_set_not_after_it;
mod the_reader_leaves_the_package_list_where_it_ends;
mod the_rebuild_budget_is_not_a_manager_budget;
mod what_is_rendered_is_what_is_read_back;
