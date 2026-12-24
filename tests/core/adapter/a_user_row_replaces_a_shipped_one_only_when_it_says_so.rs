use super::*;

fn replacing(name: &str) -> Row {
    Row {
        name: name.into(),
        os: None,
        broken: None,
        live: None,
        replaces: true,
    }
}

#[test]
fn a_user_row_replaces_a_shipped_one_only_when_it_says_so() {
    // Without the flag the shipped row stands and the user row is dropped, as it always was.
    let without = merge(
        vec![row("ufw", None), row("firewalld", None)],
        vec![row("UFW", None)],
    );
    let names: Vec<&str> = without.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["ufw", "firewalld"]);

    // With the flag it takes the shipped row's place, keeping the ship order.
    let with = merge(
        vec![row("ufw", None), row("firewalld", None)],
        vec![replacing("UFW")],
    );
    let names: Vec<&str> = with.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["UFW", "firewalld"],
        "the replacing row stands exactly where the shipped row stood"
    );

    // The flag on a name nothing ships is harmless: the row is kept.
    let harmless = merge(vec![row("ufw", None)], vec![replacing("newfw")]);
    let names: Vec<&str> = harmless.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["ufw", "newfw"]);
}
