use super::*;

/// `one()` reads the first value, so a repeated single-valued key silently discarded the rest.
/// Every kind's option table is behind the same gate, not just the five keys checked by hand.
#[test]
fn a_repeated_single_valued_option_is_refused_for_every_kind() {
    for line in [
        "schedule:nightly@cron=@daily,run=a,run=b",
        "schedule:nightly@cron=@daily,run=a,persistent=true,persistent=false",
        "schedule:nightly@cron=@daily,run=a,jitter=1m,jitter=2m",
        "schedule:nightly@cron=@daily,run=a,elevated=true,elevated=false",
        "clone:github:o/r @dir=a,dir=b",
        "clone:github:o/r @dir=a,rev=latest,rev=latest",
        "clone:github:o/r @dir=a,on-dirty=report,on-dirty=declare",
        "apt:ripgrep@health=port:1,health=port:2",
        "apt:ripgrep@url=https://a,url=https://b",
        "apt:ripgrep@classic=true,classic=false",
        "apt:ripgrep@shim=true,shim=false",
        "apt:ripgrep@allow_shrink=true,allow_shrink=false",
        "apt:ripgrep@mount=/a,mount=/b",
        "apt:ripgrep@mount_options=rw,mount_options=ro",
        "service:nginx@enabled=true,enabled=false",
        "service:nginx@status=running,status=stopped",
        "link:./a@target=./b,backup=no,backup=yes",
        "repo:apt:ppa:x @url=https://a,url=https://b",
        "exec:./s@runs=1,runs=2",
        "exec:./s@after=apt:a,after=apt:b",
    ] {
        let err = p(line).unwrap_err();
        assert!(
            err.to_string().contains("takes one value"),
            "`{line}` did not refuse its repeat: {err}"
        );
    }
    for line in [
        "clone:github:o/r @dir=a",
        "apt:ripgrep@health=port:1",
        "apt:ripgrep@url=https://a",
        "service:nginx@enabled=true@status=running",
    ] {
        assert!(p(line).is_ok(), "one value was refused: {line}");
    }
}
