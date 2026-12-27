use super::*;

/// The freeze list narrows what a bare `lock` does, in the same words the command takes —
/// a group, a kind, or `everything` minus an exclusion. All three spellings, because a
/// vocabulary that works on the command line and not in the file is two vocabularies.
#[test]
fn the_freeze_list_narrows_a_bare_lock_in_the_commands_own_words() {
    use shall::core::lock_kind::LockKind;

    let group = LockSettings {
        freeze: vec!["scripts".into()],
        ..LockSettings::default()
    };
    assert!(group.freezes().includes(LockKind::Exec));
    assert!(!group.freezes().includes(LockKind::Versions));

    let one_kind = LockSettings {
        freeze: vec!["exec".into()],
        ..LockSettings::default()
    };
    let kinds: Vec<LockKind> = shall::core::lock_kind::ALL
        .into_iter()
        .filter(|k| one_kind.freezes().includes(*k))
        .collect();
    assert_eq!(kinds, vec![LockKind::Exec]);

    let subtracted = LockSettings {
        except: vec!["versions".into()],
        ..LockSettings::default()
    };
    assert!(!subtracted.freezes().includes(LockKind::Versions));
    assert!(subtracted.freezes().includes(LockKind::Backends));
    assert_eq!(
        shall::core::lock_kind::ALL
            .into_iter()
            .filter(|k| subtracted.freezes().includes(*k))
            .count(),
        shall::core::lock_kind::ALL.len() - 1
    );
}

/// A qualifier or a subtraction in `preferences.toml` narrows a bare `shall lock` the same way
/// the command's own `--except` does: `versions:apt` pins apt's packages and leaves cargo's
/// floating, and `except = ["versions:cargo"]` drops cargo's pins from everything else.
#[test]
fn a_config_qualifier_and_subtraction_survive_into_a_bare_lock() {
    use shall::core::lock_kind::{LockKind, LockSelection};

    let apt_only = LockSettings {
        freeze: vec!["versions:apt".into()],
        ..LockSettings::default()
    };
    let selection = LockSelection::everything().narrowed_by_config(apt_only.freezes());
    assert!(!selection.takes_all_of(LockKind::Versions));
    assert!(selection.admits(LockKind::Versions, "apt:curl", None));
    assert!(!selection.admits(LockKind::Versions, "cargo:ripgrep", None));

    let except_cargo = LockSettings {
        except: vec!["versions:cargo".into()],
        ..LockSettings::default()
    };
    let selection = LockSelection::everything().narrowed_by_config(except_cargo.freezes());
    assert!(!selection.takes_all_of(LockKind::Versions));
    assert!(selection.admits(LockKind::Versions, "apt:curl", None));
    assert!(!selection.admits(LockKind::Versions, "cargo:ripgrep", None));
}
