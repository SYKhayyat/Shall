use super::*;

/// A plan written before the resource hash changed must be refused as a schema mismatch, naming
/// the numbers and telling the user to make the plan again — never read as a current plan whose
/// hash drifted.
#[test]
fn an_older_schema_plan_is_refused_telling_the_user_to_make_it_again() {
    let plan: SavedPlan = serde_json::from_str(
        r#"{"schema":3,"created_at":null,"desired_hash":"x","installs":[],"removals":[]}"#,
    )
    .expect("the old artifact parses");
    let refusal = plan
        .schema_refusal("plan.json")
        .expect("a schema-3 plan must be refused");
    assert!(refusal.contains("schema 3"), "{refusal}");
    assert!(
        refusal.contains(&format!("schema {PLAN_SCHEMA}")),
        "{refusal}"
    );
    assert!(refusal.contains("Make the plan again"), "{refusal}");

    let current = SavedPlan {
        schema: PLAN_SCHEMA,
        created_at: None,
        desired_hash: String::new(),
        installs: Vec::new(),
        removals: Vec::new(),
        resources: PlanResources::default(),
        vars: Default::default(),
    };
    assert!(current.schema_refusal("plan.json").is_none());
}
