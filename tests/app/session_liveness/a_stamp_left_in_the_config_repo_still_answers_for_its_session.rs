//! **A stamp left where the old writer put it still answers for its session.**
//!
//! The stamp used to live in the config repo (`<config_root>/sessions/<id>.pid`). It is written
//! under the data directory now, and a reader that looks only there finds no stamp for a session
//! killed before the move. No stamp is `Live` (the fail-open rule), so that session would protect
//! its packages for ever — the state `C16` exists to close.
//!
//! The config repo is read only as a fallback: a stamp in the data directory is the current
//! answer and wins when both exist.

use super::*;
use shall::config::Config;

/// Two distinct roots, like a Linux default (`~/.config` beside `~/.local/share`), so the
/// fallback is exercised against real files rather than against one shared directory.
fn split_config(dir: &Path) -> Config {
    let mut config = Config::sandboxed(dir);
    config.config_root = dir.join("config-repo");
    config.data_root = dir.join("data-store");
    std::fs::create_dir_all(config.config_root.join("sessions"))
        .expect("the directory the old writer used");
    std::fs::create_dir_all(&config.data_root).expect("the data directory");
    config
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "shall-old-session-stamp-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the fixture root");
    dir
}

/// **A session killed before the move stops protecting once its pid is gone.**
#[test]
fn a_stamp_in_the_config_repo_still_answers_for_its_session() {
    let dir = scratch("answers");
    let config = split_config(&dir);
    std::fs::write(
        config.config_root.join("sessions").join("shell-old.pid"),
        "4242",
    )
    .expect("the leftover stamp");

    assert_eq!(
        stamp_for(&config, "shell-old"),
        Some(stamp("shell-old", 4242)),
        "a stamp in the config repo was not found, so the session answers `Live` for ever"
    );

    let alive = Table { alive: vec![4242] };
    assert_eq!(
        session_liveness(&config, "shell-old", &alive),
        SessionLiveness::Live,
        "a running legacy session must still protect its rows"
    );

    let gone = Table { alive: vec![] };
    assert_eq!(
        session_liveness(&config, "shell-old", &gone),
        SessionLiveness::Stale,
        "a dead legacy session must go stale, not protect its rows for ever"
    );
    assert!(!session_liveness(&config, "shell-old", &gone).protects());

    let _ = std::fs::remove_dir_all(&dir);
}

/// **A stamp already in the data directory is the current answer and wins over a leftover.**
#[test]
fn the_data_directories_stamp_wins_over_the_leftover() {
    let dir = scratch("wins");
    let config = split_config(&dir);
    std::fs::write(
        config.config_root.join("sessions").join("shell-both.pid"),
        "4242",
    )
    .expect("the leftover stamp");
    std::fs::create_dir_all(config.data_root.join("sessions")).expect("the data session directory");
    std::fs::write(
        config.data_root.join("sessions").join("shell-both.pid"),
        "5151",
    )
    .expect("the current stamp");

    assert_eq!(
        stamp_for(&config, "shell-both"),
        Some(stamp("shell-both", 5151))
    );

    let old_alive = Table { alive: vec![4242] };
    assert_eq!(
        session_liveness(&config, "shell-both", &old_alive),
        SessionLiveness::Stale,
        "the leftover pid answered for a session that had stamped again since the move"
    );

    let current_alive = Table { alive: vec![5151] };
    assert_eq!(
        session_liveness(&config, "shell-both", &current_alive),
        SessionLiveness::Live
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// **No stamp in either place is still `Live`** — the fail-open rule is not relaxed by the
/// fallback (II.80).
#[test]
fn no_stamp_in_either_place_still_protects() {
    let dir = scratch("neither");
    let config = split_config(&dir);
    let gone = Table { alive: vec![] };

    assert_eq!(stamp_for(&config, "shell-unknown"), None);
    assert_eq!(
        session_liveness(&config, "shell-unknown", &gone),
        SessionLiveness::Live
    );
    assert!(session_liveness(&config, "shell-unknown", &gone).protects());

    let _ = std::fs::remove_dir_all(&dir);
}

/// **Reaping removes the stamp wherever it was written**, so a leftover cannot start protecting
/// again when its pid is reused.
#[test]
fn removing_a_session_stamp_clears_the_leftover_in_the_config_repo() {
    let dir = scratch("removes");
    let config = split_config(&dir);
    let legacy = config.config_root.join("sessions").join("shell-old.pid");
    std::fs::write(&legacy, "4242").expect("the leftover stamp");
    std::fs::create_dir_all(config.data_root.join("sessions")).expect("the data session directory");
    let current = config.data_root.join("sessions").join("shell-old.pid");
    std::fs::write(&current, "5151").expect("the current stamp");

    remove_stamp(&config, "shell-old");

    assert!(
        !current.exists(),
        "the stamp in the data directory survived the removal"
    );
    assert!(
        !legacy.exists(),
        "the stamp left in the config repo survived the removal"
    );
    assert_eq!(stamp_for(&config, "shell-old"), None);

    let _ = std::fs::remove_dir_all(&dir);
}
