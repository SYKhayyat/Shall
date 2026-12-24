use super::*;

use shall::backends::create_default_registry;
use shall::core::CommandExecutor;
use std::sync::Arc;

/// The registry built the way the binary builds it — the user's `adapters/backends.toml` loaded
/// into the full default registry — and the standing the survey reports for it.
async fn standing_after_loading(files: &[(&str, &str)]) -> Standing {
    let (dir, layout) = layout_with(files);
    let config = shall::config::Config::sandboxed(dir.path());
    let exec = CommandExecutor::new(true, false);
    let hooks = Arc::new(shall::app::LuaHooks::new(&config).expect("hooks init"));
    let registry = create_default_registry(exec, &config, hooks).await;
    survey_with(&layout, Some(&registry))
        .into_iter()
        .find(|e| e.surface.name == "backends")
        .expect("every surface is surveyed")
        .standing
}

/// The regression: an accepted custom row is in the registry the survey is handed, so asking
/// "is that name taken?" of the finished registry called every working row a collision.
#[tokio::test]
async fn an_accepted_custom_row_is_reported_in_use() {
    let standing = standing_after_loading(&[("backends", "[[backend]]\nname = \"mymgr\"\n")]).await;
    assert_eq!(
        standing,
        Standing::InUse {
            rows: 1,
            replaces_shipped: 0
        }
    );
    assert_eq!(standing.word(), "in use");
}

/// The other half: a row that really did collide with a built-in was skipped, and the survey
/// must not count it.
#[tokio::test]
async fn a_row_colliding_with_a_built_in_is_still_not_in_force() {
    let standing = standing_after_loading(&[("backends", "[[backend]]\nname = \"npm\"\n")]).await;
    assert_eq!(standing, Standing::NotInForce { rows: 1 });
    assert_eq!(standing.word(), "not in force");
}

/// Two rows of one name in one file: the first registers, the second is skipped with the
/// collision warning — one row in force, not two and not zero.
#[tokio::test]
async fn two_rows_of_one_name_count_the_one_that_registered() {
    let body = "[[backend]]\nname = \"mymgr\"\n\n[[backend]]\nname = \"mymgr\"\n";
    let standing = standing_after_loading(&[("backends", body)]).await;
    assert_eq!(
        standing,
        Standing::InUse {
            rows: 1,
            replaces_shipped: 0
        }
    );
}
