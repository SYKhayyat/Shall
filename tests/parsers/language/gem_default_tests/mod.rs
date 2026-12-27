use serde_json::Value;
pub use shall::core::Package;
pub use shall::parsers::language::*;
pub use shall::parsers::{or_unrecognised, ParseResult, Unrecognised};
pub use shall::utils::text::sanitize;
mod a_default_gem_reports_its_version_and_not_the_marker;
mod gem_list_drops_the_platform_from_a_native_version;
