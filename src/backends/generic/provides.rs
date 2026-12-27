//! Answering "which package ships this program?" — the query behind `on-miss`'s mapping
//! from a missing command to the package that provides it.

use super::*;

/// The `Provides` capability over a generic manager's `provides` probe.
pub struct GenericProvides {
    pub core: Arc<GenericBackendCore>,
}

#[async_trait]
impl Provides for GenericProvides {
    async fn provided_by(&self, program: &str) -> Result<Vec<String>> {
        let Some(probe) = &self.core.config.relations.provides else {
            return Err(Error::Validation(format!(
                "`{}` has no query for which package provides a program.",
                self.core.name
            )));
        };
        if !probe.args.iter().any(|a| a.contains("{name}")) {
            return Err(Error::Validation(format!(
                "backend `{}`: its provides-probe row carries no `{{name}}`, so there is no \
                 way to ask about a program; fix the row",
                self.core.name
            )));
        }
        let bin = probe.binary.as_deref().unwrap_or(self.core.binary());
        // The query tool is sometimes a separate program (`apt-file` for apt). A host without
        // it cannot answer, and that must be reported as the tool being missing rather than as
        // a manager that found nothing.
        if !self.core.executor.command_exists_sync(bin) {
            return Err(Error::Other(format!(
                "`{bin}` is not on PATH, so `{}` cannot say which package provides `{program}`",
                self.core.name
            )));
        }
        let args: Vec<String> = probe
            .args
            .iter()
            .map(|a| a.replace("{name}", program))
            .collect();
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = self.core.executor.run_output(bin, &refs, false).await?;
        let mut names = (probe.parse)(&output);
        names.sort();
        names.dedup();
        Ok(names)
    }
}
