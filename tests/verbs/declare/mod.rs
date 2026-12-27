//! Mirrors for `src/verbs/declare.rs`.

pub use shall::app::pm_hooks::{hook_specs, HookOp, HookSpec};
pub use shall::backends::BackendRegistry;
pub use shall::config::grammar::{parse_document, Document, Statement};
pub use shall::config::parser::HostFacts;
pub use shall::core::manager::{BackendCapabilities, BackendCore};
pub use shall::verbs::declare::*;
pub use std::sync::Arc;

/// A backend this build registered, standing in for a manager installed on the machine.
pub(crate) struct Present(pub &'static str);

impl BackendCore for Present {
    fn name(&self) -> &str {
        self.0
    }
    fn is_available(&self) -> bool {
        true
    }
    fn probes(&self) -> Vec<String> {
        Vec::new()
    }
    fn needs_root(&self) -> bool {
        false
    }
}

pub(crate) fn registry_with(present: &[&'static str]) -> BackendRegistry {
    let mut reg = BackendRegistry::new();
    for name in present {
        reg.register(Arc::new(
            BackendCapabilities::builder(Arc::new(Present(name))).build(),
        ));
    }
    reg
}

mod a_failed_ledger_write_leaves_the_hook_declaration;
mod a_foreign_file_at_a_hook_path_is_not_hooked;
mod a_gate_on_an_undefined_variable_is_not_another_machines_schedule;
mod a_hook_install_targets_only_managers_on_this_machine;
mod a_mapped_miss_recovery_names_the_declaration_it_wrote;
mod a_mapped_package_already_declared_is_not_written_again;
mod a_variable_gated_schedule_is_read_with_this_runs_variables;
mod a_wildcard_word_is_not_a_package_name;
mod removing_a_local_package_file_withdraws_its_row;
