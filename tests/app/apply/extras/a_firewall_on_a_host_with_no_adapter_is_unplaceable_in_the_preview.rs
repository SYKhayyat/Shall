use super::*;

use crate::mock_providers::TestKernel;
use shall::app::apply::dotfiles::Held;
use shall::config::grammar::statement::parse;
use shall::config::grammar::Origin;
use shall::model::DesiredState;

fn declaring(line: &str) -> DesiredState {
    let origin = Origin::argument();
    let stmt = parse(&origin, line, &|_: &str| false).expect("the firewall line parses");
    let mut state = DesiredState::default();
    state.extras.push((stmt, origin));
    state
}

/// **A host with no firewall adapter has nothing to express a `firewall:` line with.** The
/// phase skips every line as unplaceable and `sync` exits 0 over it; the preview must say the
/// same instead of promising a placement `sync` never makes (#620).
#[tokio::test]
async fn a_firewall_line_on_a_host_with_no_adapter_is_unplaceable_in_the_preview() {
    let kernel = TestKernel::new().await;
    let all = shall::backends::firewall::adapters(shall::backends::firewall::user_rows(
        &kernel.app.config,
    ));
    assert!(
        !all.is_empty(),
        "the fixture needs at least one adapter row so setting them all absent proves something"
    );
    for adapter in all {
        kernel
            .mock_executor
            .set_command_exists(&adapter.detect, false);
    }

    for (line, key) in [
        ("firewall:80/tcp", "firewall:80/tcp"),
        (
            "firewall:default/incoming @value=deny",
            "firewall:default/incoming",
        ),
    ] {
        let changes = kernel
            .app
            .extras()
            .changes(&declaring(line), &Held::default())
            .await
            .expect("the resource preview");
        assert_eq!(
            changes.place,
            Vec::<String>::new(),
            "the preview promised a placement sync skips for {line}: {changes:?}"
        );
        assert_eq!(
            changes.unplaceable,
            vec![key.to_string()],
            "a firewall line with no adapter must be named unplaceable: {changes:?}"
        );
    }
}
