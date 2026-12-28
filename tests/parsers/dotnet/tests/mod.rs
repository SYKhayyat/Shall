pub use shall::core::Package;
pub use shall::parsers::dotnet::*;
pub use shall::parsers::{or_unrecognised, ParseResult};
pub use shall::utils::text::sanitize;
mod a_localized_header_is_still_a_table;
mod dotnet_first_run_banner_is_not_a_listing;
mod parses_dotnet_tool_list;
mod parses_dotnet_tool_search;
