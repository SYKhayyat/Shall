use shall::config::grammar::error::{Origin, Result};
use shall::config::grammar::options::Options;

mod artifact_option_tests;
mod firewall_tests;
mod option_key_tests;
mod scope_tests;
mod scoped_option_tests;
mod tests;

mod a_declaration_carries_back_every_option_it_says_tests;
mod a_statement_line_round_trips_through_the_parser_tests;
mod a_subject_is_the_source_and_the_key_keeps_the_options_tests;
mod grade4_keyword_is_not_a_package_tests;
mod grade6_backslash_is_not_set_math_tests;
mod option_table_coverage_tests;
