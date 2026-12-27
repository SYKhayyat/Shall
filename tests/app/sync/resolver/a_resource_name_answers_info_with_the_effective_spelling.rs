use super::*;

/// `list` prints a service under the name the manager knows it by, and a declaration writes a
/// literal `$` as `$$`. `info` must ask the manager with the effective name, or a row copied
/// out of a listing cannot be found.
#[tokio::test]
async fn a_resource_name_answers_info_with_the_effective_spelling() {
    let r = repo(&[
        ("priority", "service\nsetting\n"),
        ("vars", "unit = nginx\n"),
    ]);
    let resolver = StateResolver::new(&r.config, Arc::new(BackendRegistry::new()), false).await;

    let (backend, escaped) = resolver
        .queried_resource("service:MSSQL$$SQLEXPRESS")
        .await
        .unwrap()
        .expect("a service statement is a resource");
    assert_eq!(backend, "service");
    assert_eq!(escaped, "MSSQL$SQLEXPRESS");

    // The raw spelling a `list` row carries is the same name, not a variable to refuse.
    let (_, raw) = resolver
        .queried_resource("service:MSSQL$SQLEXPRESS")
        .await
        .unwrap()
        .expect("a service statement is a resource");
    assert_eq!(raw, "MSSQL$SQLEXPRESS");

    // A `$name` the host defines expands the way the resolver does.
    let (_, expanded) = resolver
        .queried_resource("service:$unit")
        .await
        .unwrap()
        .expect("a service statement is a resource");
    assert_eq!(expanded, "nginx");
}
