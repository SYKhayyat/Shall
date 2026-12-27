//! `#532`: a word outside the package-name allowlist must never reach a manager.
//!
//! The provider queries are patterns in each manager's own pattern language (`bin/{name}` for
//! apt-file, `*/bin/{name}` for dnf), so an unvalidated `rg*` asks about the whole file index
//! rather than about a program. The same word the bare-name probe hands to every manager. The
//! strict package-name rule every resolved package passes has to run before the word becomes
//! any manager's argv.

use crate::mock_providers::TestKernel;
use shall::verbs::declare::handle_on_miss;

#[tokio::test]
async fn a_wildcard_word_is_refused_before_any_manager_is_asked() {
    let kernel = TestKernel::new().await;
    let app = kernel.app.reconfigured(|c| c.declare.on_miss = true);

    let err = handle_on_miss(&app, "shalltest-no-*")
        .await
        .expect_err("a wildcard word is not a package name and must be refused");

    let said = format!("{err:#}");
    assert!(
        said.contains("not a package name"),
        "the refusal does not say the word is not a package name: {said}"
    );
    let calls = kernel.mock_executor.get_calls().await;
    assert!(
        !calls.iter().any(|c| c.contains("shalltest-no-*")),
        "a wildcard word reached a manager: {calls:?}"
    );
}
