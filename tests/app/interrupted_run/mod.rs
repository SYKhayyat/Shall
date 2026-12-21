pub use shall::app::interrupted_run::*;
pub use shall::core::{Error, Retryability};
pub use std::path::Path;

fn holding(names: &'static [&'static str]) -> impl Fn(&Path) -> Vec<String> {
    move |_| names.iter().map(|n| n.to_string()).collect()
}

mod a_refusal_after_an_interrupted_run_names_the_repair;
mod an_interrupted_run_is_found_the_way_apt_finds_it;
mod finishing_a_run_cannot_remove_a_package;
