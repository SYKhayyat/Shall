//! The cursor the two XML dialects are read with: launchd's property lists and Task Scheduler's
//! task documents. It reads tags and leaf text and nothing else — what a tag means is the
//! dialect's.

/// Nesting past this is not a job description in either dialect. The bound is what stops a
/// hostile document from spending the stack: both readers recurse once per level.
pub(super) const DEEPEST: usize = 32;

pub(super) struct Cursor<'a> {
    pub(super) rest: &'a str,
}

impl<'a> Cursor<'a> {
    /// Past whitespace, comments, the XML declaration and the DOCTYPE.
    pub(super) fn skip_filler(&mut self) {
        loop {
            self.rest = self.rest.trim_start();
            let end = if self.rest.starts_with("<!--") {
                "-->"
            } else if self.rest.starts_with("<?") {
                "?>"
            } else if self.rest.starts_with("<!") {
                ">"
            } else {
                return;
            };
            self.rest = match self.rest.find(end) {
                Some(at) => &self.rest[at + end.len()..],
                None => "",
            };
        }
    }

    /// The next tag's name, and whether it closes itself (`<true/>`, `<array/>`).
    pub(super) fn tag(&mut self) -> Option<(&'a str, bool)> {
        self.skip_filler();
        let inner = self.rest.strip_prefix('<')?;
        let inner = &inner[..inner.find('>')?];
        self.rest = &self.rest[inner.len() + 2..];
        let name = inner.trim_end_matches('/').split_whitespace().next()?;
        Some((name, inner.ends_with('/')))
    }

    /// Consume `</name>` if that is what comes next.
    pub(super) fn closes(&mut self, name: &str) -> bool {
        self.skip_filler();
        let close = format!("</{}>", name);
        match self.rest.strip_prefix(close.as_str()) {
            Some(rest) => {
                self.rest = rest;
                true
            }
            None => false,
        }
    }

    /// The text up to `</name>`.
    ///
    /// A `<` (a CDATA section) or a numeric character reference is text the five-entity table
    /// does not decode, and passing either through undecoded would hand back an argument the
    /// job is not run with — so the document is unreadable rather than nearly read.
    pub(super) fn text(&mut self, name: &str) -> Option<String> {
        let close = format!("</{}>", name);
        let raw = &self.rest[..self.rest.find(&close)?];
        if raw.contains('<') || raw.contains("&#") {
            return None;
        }
        self.rest = &self.rest[raw.len() + close.len()..];
        Some(crate::app::scheduler::unescape_xml(raw))
    }
}
