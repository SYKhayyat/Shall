pub mod account;
pub mod account_exec;
pub mod adapter;
pub mod argv;
pub mod artifact_lock;
pub mod bare_lock;
pub mod batch;
pub mod blocking;
pub mod capture;
pub mod datalock;
pub mod download;
pub mod dry_run;
pub mod error;
pub mod exec_lock;
pub mod executor;
pub mod exit;
pub mod exit_policy;
pub mod extras_lock;
pub mod git;
pub mod heartbeat;
pub mod hook_lock;
pub mod host_file;
pub mod http;
pub mod index_refresh;
pub mod installed;
pub mod interrupt;
pub mod journal;
pub mod latency;
pub mod launch;
pub mod ledger;
pub mod lock_kind;
pub mod manager;
pub mod output;
pub mod package;
pub mod prompt;
pub mod quiet;
pub mod ratelimiter;
pub mod receipt;
pub mod regex_lock;
pub mod retention;
pub mod rhai_stdlib;
pub mod security;
pub mod size;
pub mod snapshot;
pub mod stable;
pub mod state;
pub mod stdio;
pub mod sudo;
pub mod supervise;
pub mod timing;
pub mod tool_help;
pub mod transaction;
pub mod validator;

pub use adapter::{AdapterRow, Detected};
pub use argv::{push_names, terminates_options};
pub use blocking::{off_the_runtime, on_the_terminal};

pub use error::{Error, FailureKind, Result, Retryability};
pub use exit_policy::ExitPolicy;

pub use git::{GitCommit, GitManager};

pub use batch::BatchRecovery;
pub use executor::{CommandExecutor, ExecutionLayer, RawExecutor};
pub use index_refresh::{IndexRefresh, Refreshed};
pub use transaction::{ContinuePast, GraphAction, Kinds, Transaction, TransactionConfig};

pub use journal::{journalled, ActionStatus, Journal, JournalAction, JournalEntry};
pub use snapshot::{Snapshot, SnapshotManager, SnapshotProvider};

pub use manager::missing_program;
pub use manager::{
    BackendCapabilities, BackendCapabilitiesBuilder, BackendCore, Enumerable, HealthReport,
    HealthStatus, Installable, MetadataProvider, Provides, Queryable, RepoManager,
    ResourceCommands, Searchable, Upgradable,
};

pub use output::Output;
pub use package::{Package, PackageSpec};

pub use security::verify_checksum;

pub use size::{format_size, parse_size, same_size};

pub use hook_lock::{hook_id, HookLedger, Verdict};
pub use ledger::LockFile;

pub use artifact_lock::{verify_set, ArtifactLedger, ArtifactLock};
pub use bare_lock::BareLock;
pub use exec_lock::{Ceiling, ExecLedger};
pub use exit::Exit;
pub use extras_lock::{extra_key, ExtraKey, ExtrasLedger};
pub use regex_lock::RegexLock;

pub use stable::stable;
pub use state::{save_off_the_runtime, ManagedPackage, StateRegistry};

pub use validator::Validator;

pub use ratelimiter::RateLimiter;

pub use retention::{RetentionConfig, RetentionItem, RetentionPolicy};

/// Serialises tests that repoint `SHALL_DATA_DIR`: the variable is process-global, and two
/// tests holding it at once race — whichever set it second sends the first reading and
/// writing some other directory, which surfaced as flakes under full-suite load. One mutex,
/// named for what it protects.
/// **`pub`, and it ships**, because the integration suite and the library's own tests are two
/// processes that both repoint the variable and both need the same lock.
pub fn shall_data_dir_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::OnceLock<std::sync::Mutex<()>> = std::sync::OnceLock::new();
    LOCK.get_or_init(|| std::sync::Mutex::new(()))
        .lock()
        .unwrap()
}
