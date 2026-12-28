//! The tests that mirror `verbs::plan`, one folder per inline test module.

#[cfg(target_os = "linux")]
mod a_drifted_plan_does_not_warn_about_a_frozen_repository_it_placed;
mod a_kept_firewall_row_does_not_stop_the_rest_of_the_frozen_plan;
mod a_manager_this_machine_lacks_does_not_make_the_plan_exit_2;
mod a_plan_with_only_resources_survives_the_review_screen;
mod a_rehearsed_execute_reports_the_refusal_the_act_would_hit;
#[cfg(target_os = "linux")]
mod an_edited_plan_cannot_remove_its_exec_refusal;
mod an_unapproved_exec_script_is_refused_by_plan;
#[cfg(target_os = "linux")]
mod executing_a_drifted_plan_adds_the_repository_before_the_package_transaction;
#[cfg(target_os = "linux")]
mod executing_a_drifted_plan_refuses_the_exec_refusal_it_carries;
#[cfg(target_os = "linux")]
mod executing_a_plan_adds_the_repository_it_names;
mod frozen_plan_tests;
mod lock_axis_tests;
mod the_plan_reports_the_exec_work_sync_would_do;
mod unverified_tests;
