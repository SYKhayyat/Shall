use super::*;

/// **A `[lock]` section that will not parse falls back to everything rather than refusing
/// the command.** A typo in a preference that narrows a default must not be the thing that
/// stops a machine approving a script.
#[test]
fn an_unparseable_freeze_list_falls_back_to_everything() {
    let freezes_everything = |lock: &LockSettings| {
        shall::core::lock_kind::ALL
            .iter()
            .all(|kind| lock.freezes().includes(*kind) && lock.freezes().takes_all_of(*kind))
    };
    let nonsense = LockSettings {
        freeze: vec!["firewall".into()],
        ..LockSettings::default()
    };
    assert!(freezes_everything(&nonsense));

    let empty = LockSettings {
        freeze: vec!["everything".into()],
        except: vec!["everything".into()],
        ..LockSettings::default()
    };
    assert!(freezes_everything(&empty));
}
