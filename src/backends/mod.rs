pub mod artifact;
pub mod backup;
pub mod capability;
pub mod generic;
pub mod node_registry;
pub mod onboarder;
pub mod pip_search;
pub mod proving;
pub mod registry;
pub mod version;

pub mod appimage;
pub mod btrfs;
pub mod dir;
pub mod emacs;
pub mod firewall;
pub mod flatpak;
pub mod github;
pub mod link;

pub mod mise;
pub mod nix;
pub mod nixos;
pub mod service;
pub mod setting;
pub mod shared_database;
pub mod snap;
pub mod storage;
pub mod unit_owner;
pub mod vscode;
pub mod web;

pub mod psresource;

pub mod brew;

// Dedicated backends whose CLI doesn't fit the generic config model (no uninstall verb,
// filesystem enumeration, or a subcommand-of-another-binary invocation).
pub mod go;

pub use generic::{GenericBackendCore, ManagerConfig};
pub use registry::{create_default_registry, BackendRegistry};

pub use version::{concrete_version, exact_version};
