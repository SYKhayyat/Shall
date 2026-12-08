//! `#214`, item 2: the repositories `apt` and `dnf` keep in files, read into `(name, source)`.
//!
//! **The pair is not cosmetic.** `adopt` offers a repository as `repo:<backend>:<name>` and, when
//! the two differ, appends `@url=<source>`; `apply` then adds with the source and *removes* with
//! the name. So a parser that picks the wrong string either offers an address the manager cannot
//! add (`repolist`'s display name) or a name that removal cannot find (`rm {name}.repo`).
//!
//! Each case below is a real file shape, and the two that matter most are the ones that were
//! wrong before: apt had no listing at all, and dnf's listing gave the display name as the
//! address.

use shall::backends::generic::repo_files::parse;
use shall::backends::generic::RepoListing;

fn apt(text: &str) -> Vec<(String, String)> {
    parse(&RepoListing::AptSources, text)
}

fn dnf(text: &str) -> Vec<(String, String)> {
    parse(&RepoListing::DnfIniRepos, text)
}

#[test]
fn an_apt_one_line_source_is_named_by_its_address() {
    // `add-apt-repository -y <url>` writes it and `--remove -y <url>` takes it back, so the name
    // and the source are one string — the plain line, no `@url=`.
    let rows = apt(
        "# a comment\ndeb http://archive.ubuntu.com/ubuntu noble main restricted\n\
         deb-src http://archive.ubuntu.com/ubuntu noble main\n",
    );
    assert_eq!(
        rows,
        vec![(
            "http://archive.ubuntu.com/ubuntu".to_string(),
            "http://archive.ubuntu.com/ubuntu".to_string()
        )],
        "one repository, offered once, even though `deb` and `deb-src` both name it"
    );
}

#[test]
fn an_options_block_is_skipped_rather_than_read_as_the_address() {
    // `[arch=… signed-by=…]` contains spaces, so "the third token" is a URL only by luck.
    // A PPA from `add-apt-repository` carries exactly this block, which is why it is the case
    // that matters rather than an edge case.
    let rows = apt(
        "deb [arch=amd64 signed-by=/usr/share/keyrings/x.gpg] https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu noble main\n",
    );
    assert_eq!(
        rows,
        vec![(
            "https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu".to_string(),
            "https://ppa.launchpadcontent.net/deadsnakes/ppa/ubuntu".to_string()
        )]
    );
}

#[test]
fn an_unterminated_options_block_is_not_guessed_at() {
    // Better to report nothing for a line this parser cannot split than to read half of it as
    // an address: the consequence of a wrong address is a repository added somewhere else.
    assert!(apt("deb [arch=amd64 https://ppa.example/ubuntu noble main\n").is_empty());
}

#[test]
fn an_apt_sources_stanza_is_one_repository_and_a_disabled_one_is_not_offered() {
    let rows = apt("Types: deb\n\
         URIs: https://ppa.example/one\n\
         Suites: noble\n\
         Components: main\n\
         \n\
         Types: deb\n\
         URIs: https://ppa.example/two\n\
         Suites: noble\n\
         Enabled: no\n");
    assert_eq!(
        rows,
        vec![(
            "https://ppa.example/one".to_string(),
            "https://ppa.example/one".to_string()
        )],
        "the enabled stanza is a repository and the disabled one is not in force"
    );
}

#[test]
fn a_dnf_drop_in_is_named_by_its_id_and_addressed_by_its_baseurl() {
    // The name has to be the id: removal is `rm /etc/yum.repos.d/{name_component}.repo`.
    let rows = dnf("[fedora]\n\
         name=Fedora 41 - x86_64\n\
         baseurl=https://mirror.example/fedora/$releasever/Everything/x86_64/\n\
         enabled=1\n\
         \n\
         [copr:copr.example:tool]\n\
         name=Copr repo\n\
         baseurl=https://copr.example/tool/repo\n");
    assert_eq!(
        rows,
        vec![
            (
                "fedora".to_string(),
                "https://mirror.example/fedora/$releasever/Everything/x86_64/".to_string()
            ),
            (
                "copr:copr.example:tool".to_string(),
                "https://copr.example/tool/repo".to_string()
            ),
        ],
        "the id names it, the baseurl is where it comes from, and the display name is neither"
    );
}

#[test]
fn a_dnf_repository_kept_as_a_mirrorlist_still_has_an_address() {
    // A repository defined only by `mirrorlist=` still comes from somewhere; a line with no
    // address at all could not be re-added, so the row would be a declaration Shall ignores.
    let rows = dnf("[base]\nmirrorlist=https://mirrors.example/list?release=$releasever\n");
    assert_eq!(
        rows,
        vec![(
            "base".to_string(),
            "https://mirrors.example/list?release=$releasever".to_string()
        )]
    );
}

#[test]
fn a_dnf_section_that_names_no_address_is_not_a_repository() {
    // `[main]` and similar global sections are not repositories, and a section with neither
    // `baseurl` nor `mirrorlist` is not one either — which is the same rule, so there is no
    // list of "sections to ignore" to fall behind.
    assert!(dnf("[main]\ngpgcheck=1\n\n[empty]\nname=Nothing\n").is_empty());
}

#[test]
fn a_file_with_two_the_same_address_offers_it_once() {
    // The two spellings apt accepts can name one PPA, and a manifest with it twice is a config
    // that fails on its second line.
    let rows = apt("deb https://ppa.example/one noble main\n\
         Types: deb\n\
         URIs: https://ppa.example/one\n\
         Suites: noble\n");
    assert_eq!(rows.len(), 1, "{rows:?}");
}

fn pairs(rows: &[(&str, &str)]) -> Vec<(String, String)> {
    rows.iter()
        .map(|(n, s)| (n.to_string(), s.to_string()))
        .collect()
}

#[test]
fn gems_banner_is_not_a_repository() {
    // `gem sources` opens with `*** CURRENT SOURCES ***`. Read as columns it was the repository
    // `***` at `CURRENT`, which `adopt` wrote as `repo:gem:*** @url=CURRENT` and every later
    // `sync` refused for its unsafe name — on every machine with Ruby.
    let rows = parse(
        &RepoListing::Addresses,
        "*** CURRENT SOURCES ***\n\nhttps://rubygems.org/\n",
    );
    assert_eq!(
        rows,
        pairs(&[("https://rubygems.org/", "https://rubygems.org/")])
    );
}

#[test]
fn an_apk_repositories_file_offers_its_addresses_and_skips_what_it_cannot_add() {
    // A comment, a tagged line (`@edge url` — two tokens, not one address `apk` takes back) and
    // a local directory, which is an address like any other.
    let rows = parse(
        &RepoListing::Addresses,
        "# main\nhttps://dl-cdn.alpinelinux.org/alpine/v3.20/main\n\
         @edge https://dl-cdn.alpinelinux.org/alpine/edge/main\n\
         /var/cache/local-repo\n\
         https://dl-cdn.alpinelinux.org/alpine/v3.20/main\n",
    );
    assert_eq!(
        rows,
        pairs(&[
            (
                "https://dl-cdn.alpinelinux.org/alpine/v3.20/main",
                "https://dl-cdn.alpinelinux.org/alpine/v3.20/main"
            ),
            ("/var/cache/local-repo", "/var/cache/local-repo"),
        ])
    );
}

#[test]
fn a_zypper_table_is_read_by_its_header_not_its_column_order() {
    // `zypper repos --uri` leads with a `#` column: read as columns, every repository was
    // named `1`, `2`, … at the address `|`.
    let text = "Repository priorities are without effect. All enabled repositories share the same priority.\n\n\
# | Alias       | Name              | Enabled | GPG Check | Refresh | URI\n\
--+-------------+-------------------+---------+-----------+---------+------------------------------------------------\n\
1 | repo-oss    | Main Repository   | Yes     | (r ) Yes  | Yes     | http://download.opensuse.org/tumbleweed/repo/oss/\n\
2 | repo-update | Main Update       | Yes     | (r ) Yes  | Yes     | http://download.opensuse.org/update/tumbleweed/\n";
    let rows = parse(
        &RepoListing::PipeTable {
            name: "Alias".into(),
            source: "URI".into(),
        },
        text,
    );
    assert_eq!(
        rows,
        pairs(&[
            (
                "repo-oss",
                "http://download.opensuse.org/tumbleweed/repo/oss/"
            ),
            (
                "repo-update",
                "http://download.opensuse.org/update/tumbleweed/"
            ),
        ])
    );
}

#[test]
fn a_table_without_the_named_columns_offers_nothing() {
    let rows = parse(
        &RepoListing::PipeTable {
            name: "Alias".into(),
            source: "URI".into(),
        },
        "No repositories defined.\n",
    );
    assert!(rows.is_empty());
}
