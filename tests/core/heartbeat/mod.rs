pub use shall::core::heartbeat::{current, while_it_speaks};
pub use std::time::Duration;
pub use tokio::time::Instant;

const BUDGET: Duration = Duration::from_secs(300);

mod a_command_that_keeps_printing_outlives_its_budget;
mod a_command_that_went_quiet_is_given_up_on;
