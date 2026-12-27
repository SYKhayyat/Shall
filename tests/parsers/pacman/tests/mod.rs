pub use shall::core::Package;
pub use shall::parsers::pacman::*;
pub use shall::parsers::{or_unrecognised, ParseResult};
pub use shall::utils::text::sanitize;
mod pacman_file_search_names_the_packages_that_provide_a_program;
mod test_pacman_list_parsing;
mod test_pacman_search_parsing;
