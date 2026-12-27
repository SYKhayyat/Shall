pub use shall::app::apply::dotfiles::*;
pub use shall::config::grammar::{Options, Origin, Statement};
pub use shall::core::{Error, PackageSpec, Result};
use tracing::info;

fn link(name: &str, target: &str) -> (Statement, Origin) {
    let mut opts = Options::default();
    opts.insert("target".to_string(), target);
    (
        Statement::Link(name.to_string(), opts),
        Origin::new("modules/files.txt", 1),
    )
}
fn state_with(extras: Vec<(Statement, Origin)>) -> shall::model::DesiredState {
    shall::model::DesiredState {
        extras,
        ..Default::default()
    }
}
mod a_held_link_is_not_recorded_as_applied;
mod a_held_tree_file_is_neither_refused_nor_counted_as_work;
mod a_tree_and_a_hand_written_link_may_not_claim_one_destination;
mod a_tree_file_placed_before_a_later_failure_is_still_recorded;
mod a_trees_files_outside_home_are_asked_about_too;
mod only_a_new_link_outside_home_is_asked_about;
mod outside_home_uses_the_selected_user_home;
