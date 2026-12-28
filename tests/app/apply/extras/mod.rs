pub use shall::app::apply::extras::in_effect;
pub use shall::app::apply::extras::*;
pub use shall::app::sync::guard;
pub use shall::backends::service::{InitProviderFile, ServiceBackendCore, ServiceQueryable};
pub use shall::backends::BackendRegistry;
pub use shall::config::grammar::{Options, Origin, Statement};
pub use shall::core::extras_lock::ExtraKey;
pub use shall::core::{BackendCapabilities, CommandExecutor, Error, LockFile, Result};
use std::sync::Arc;
use tracing::warn;

fn registry_listing_nginx() -> BackendRegistry {
    #[cfg(windows)]
    let toml = r#"
[[init]]
name = "probe"
detect = "cmd"
start = [["cmd", "/C", "exit 0"]]
stop  = [["cmd", "/C", "exit 0"]]
list  = ["cmd", "/C", "echo SERVICE_NAME: nginx"]
list_pattern = 'SERVICE_NAME:\s+(\S+)'
"#;
    #[cfg(not(windows))]
    let toml = r#"
[[init]]
name = "probe"
detect = "sh"
start = [["sh", "-c", "exit 0"]]
stop  = [["sh", "-c", "exit 0"]]
list  = ["sh", "-c", "echo 'SERVICE_NAME: nginx'"]
list_pattern = 'SERVICE_NAME:\s+(\S+)'
"#;
    let file: InitProviderFile = toml::from_str(toml).expect("the probe row parses");
    let core = Arc::new(ServiceBackendCore::with_providers(
        CommandExecutor::new(false, false),
        file.init,
    ));
    let mut reg = BackendRegistry::new();
    reg.register(Arc::new(
        BackendCapabilities::builder(core.clone())
            .with_queryable(Arc::new(ServiceQueryable { core }))
            .build(),
    ));
    reg
}
fn service(name: &str, key: &str, value: &str) -> (Statement, ExtraKey) {
    let mut opts = Options::default();
    opts.insert(key, value);
    (
        Statement::Service(name.to_string(), opts),
        ExtraKey::new(shall::config::grammar::ResourceKind::Service, name),
    )
}
mod a_content_naming_a_secret_is_not_reported_as_drift;
mod a_directory_participates_in_convergence_for_type_mode_and_owner;
mod a_dry_run_reconcile_keeps_a_nixos_firewall_row_the_module_still_declares;
mod a_failed_forget_leaves_the_restored_sentinel_in_place;
mod a_firewall_line_on_nixos_is_expressible_without_an_adapter;
mod a_firewall_line_on_nixos_is_in_effect_once_the_module_holds_it;
mod a_firewall_on_a_host_with_no_adapter_is_unplaceable_in_the_preview;
#[cfg(target_os = "linux")]
mod a_firewall_opening_before_a_later_failure_is_still_recorded;
mod a_firewall_rule_the_machine_lost_is_reported_as_work;
mod a_firewall_subject_keys_the_same_spelling_everywhere;
mod a_link_to_a_directory_source_is_in_effect;
mod a_nixos_firewall_row_is_cleared_once_the_module_no_longer_declares_it;
mod a_nixos_firewall_row_is_kept_while_the_module_still_declares_the_rule;
mod a_placement_before_a_later_failure_is_still_recorded;
mod a_preserved_directory_is_not_promised_as_a_teardown;
mod a_recorded_service_with_a_transition_or_enablement_is_still_work;
mod a_rendered_template_is_read_back_rendered_not_raw;
mod a_schedule_the_sweep_removed_is_not_reported_adopted;
mod a_service_already_in_its_declared_state_is_not_placed_again;
mod each_kind_either_answers_or_says_why_it_cannot;
mod what_the_listing_cannot_answer_is_left_unverifiable;
