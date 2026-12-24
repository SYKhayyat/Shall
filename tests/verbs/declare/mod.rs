//! Mirrors for `src/verbs/declare.rs`.

pub use shall::app::pm_hooks::{hook_specs, HookOp, HookSpec};
pub use shall::backends::BackendRegistry;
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

mod a_foreign_file_at_a_hook_path_is_not_hooked;
mod a_hook_install_targets_only_managers_on_this_machine;
mod removing_a_local_package_file_withdraws_its_row;
