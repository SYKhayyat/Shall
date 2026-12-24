use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// An actual package discovered on the system or found in a repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Package {
    /// Unique only within `backend` — two backends may each hold a different "ripgrep".
    pub name: String,
    pub backend: String,
    pub version: Option<String>,
    pub properties: HashMap<String, String>,
}

/// One declaration: a package, and whether it must exist.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageSpec {
    pub name: String,
    pub backend: String,
    /// Parsed from the manifest entry's `@` tag — **the grammar's own type**.
    ///
    /// It was `HashMap<String, String>`, and the seam that forced was not small:
    /// `to_spec` joined every option value the grammar had kept as a `Vec` with `;` because
    /// "that is what the planner already splits on", and `ArtifactOptions::read` split it back
    /// on a `LIST_SEPARATOR` nothing validated. The comment above the join said *"requires is a
    /// list; the rest are single values"* — which is not true, because II.2 makes any repeated
    /// key a list and `validate_setting` refuses two values by counting them. `requires` was
    /// the one list somebody remembered, and it got a real `Vec<String>` three lines below.
    /// Every other one got a delimiter.
    pub options: crate::config::grammar::Options,
    pub requires: Vec<String>,
    /// `false` for an `absent:` line — declare it must NOT exist (SPEC II.2).
    ///
    /// It lives here rather than in a second map beside the desired state because the map
    /// type IS the seam: everything upstream produces `HashMap<backend, Vec<PackageSpec>>`
    /// and everything downstream consumes it, so `absent:` arriving as a field means most
    /// of the codebase never notices the model changed.
    ///
    /// `absent:` is the one exception to "Shall only removes what it manages" — because
    /// you named it (V.7).
    pub present: bool,
}

impl Default for PackageSpec {
    /// **A bare line already means present. There is no `present:`** (II.3).
    fn default() -> Self {
        Self {
            name: String::new(),
            backend: String::new(),
            options: Default::default(),
            requires: Vec::new(),
            present: true,
        }
    }
}

impl PackageSpec {
    /// Does this declaration freeze the package against a bulk upgrade (`@hold=true`)?
    ///
    /// **The option existed, the grammar validated it, and nothing read it.** `@hold` is in
    /// `PACKAGE_OPTION_KEYS`, `validate_package` refuses it beside `@version` as a
    /// contradiction, and II.2 documents it — and the only writer of the hold set was the
    /// imperative `shall hold` command, so `apt:jq@hold=true` in a manifest parsed, validated,
    /// and did nothing at all. Found by enumerating that table rather than by anybody hitting
    /// it, which is the point of the enumeration: an option nobody reads passes every
    /// lifecycle test for ever.
    ///
    /// Read here rather than folded into the ledger on sync: the ledger is `shall hold`'s, the
    /// declaration is the manifest's, and a sync that wrote one into the other would have to
    /// decide which of them owns an entry when the line goes away. Two sources, one question,
    /// asked at both places that ask it.
    pub fn declares_hold(&self) -> bool {
        crate::config::grammar::boolean::is_on(&self.options, "hold")
    }
}

/// PEP 503's canonical distribution name: lowercase, with every run of `-`, `_` and `.`
/// collapsed to one `-`. `pip list` reports the project's own spelling (`PyYAML`), while a
/// declaration may use any equivalent spelling; without this the two never meet.
fn pep503_name(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut after_separator = false;
    for ch in name.chars() {
        if matches!(ch, '-' | '_' | '.') {
            if !after_separator {
                out.push('-');
            }
            after_separator = true;
        } else {
            out.push(ch.to_ascii_lowercase());
            after_separator = false;
        }
    }
    out
}

impl Package {
    pub fn new(name: impl Into<String>, backend: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            backend: backend.into(),
            version: None,
            properties: HashMap::new(),
        }
    }

    pub fn with_version(name: &str, version: &str, backend: &str) -> Self {
        let mut p = Self::new(name, backend);
        p.version = Some(version.to_string());
        p
    }

    /// The architecture this listing reports, when the manager reports one.
    pub fn architecture(&self) -> Option<&str> {
        self.properties.get("architecture").map(String::as_str)
    }

    /// Whether this installed package is the one a declaration names.
    ///
    /// A declared `name:arch` is matched by a package of that architecture, a package the
    /// manager marks architecture-independent (`all`), or a row that carries no architecture at
    /// all — a manager whose listing has none. A bare name still matches the bare package name,
    /// and a virtual name matches the provided one.
    pub fn satisfies_declared(&self, declared: &str) -> bool {
        let (base, arch) = match declared.split_once(':') {
            Some((base, arch)) => (base, Some(arch)),
            None => (declared, None),
        };
        let name_matches = self.name == declared
            || self.name == base
            || (self.backend == "pip"
                && (pep503_name(&self.name) == pep503_name(declared)
                    || pep503_name(&self.name) == pep503_name(base)));
        let provided = self.properties.get("provides").is_some_and(|provided| {
            provided
                .split(',')
                .any(|entry| entry.trim() == declared || entry.trim() == base)
        });
        if !name_matches && !provided {
            return false;
        }
        match (arch, self.architecture()) {
            (Some(want), Some(installed)) => installed == want || installed == "all",
            _ => true,
        }
    }

    pub fn display_name(&self) -> String {
        if let Some(version) = &self.version {
            format!("{} ({})", self.name, version)
        } else {
            self.name.clone()
        }
    }
}

impl std::fmt::Display for Package {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.backend, self.display_name())
    }
}
