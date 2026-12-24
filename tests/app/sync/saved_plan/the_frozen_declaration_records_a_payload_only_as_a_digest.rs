use super::*;

/// The plan's `place_intents` already carried a `@content=`/`@value=` payload as a digest; the
/// declaration frozen beside it (`place_declarations`) carried the text, so the plan file a user
/// leaves on disk still held the payload in clear. Serialising the whole plan must not contain
/// the literal, and must still carry the declaration.
#[test]
fn the_frozen_declaration_records_a_payload_only_as_a_digest() {
    let statement = link("/etc/motd", &[("content", "the secret body")]);
    let key = shall::core::extras_lock::extra_key(&statement)
        .expect("the declaration keys")
        .expect("a link is a resource");
    let attributes = desired_state_attributes(&statement, key.kind);
    let declaration = shall::app::apply::ResourceDeclaration::of(&statement)
        .expect("a link freezes as a declaration");
    let resources = PlanResources {
        place: vec![key.to_string()],
        place_intents: vec![shall::app::apply::ResourceIntent {
            key: key.to_string(),
            attributes,
        }],
        place_declarations: vec![declaration],
        ..Default::default()
    };

    let text = artifact(&resources);
    assert!(
        !text.contains("the secret body"),
        "a plan file a user leaves on disk carried the content it would write: {text}"
    );
    assert!(
        text.contains("\"place_declarations\""),
        "the declaration was dropped instead of frozen: {text}"
    );
    assert!(
        text.contains("\"content\":[\"#"),
        "the frozen declaration did not record the payload as a digest: {text}"
    );
}
