//! What a browser was doing when it froze, crashed or stopped answering
//! the pointer: one recorder per process, a run log on disk, and a
//! report per incident, all under `<data dir>/diagnostics/`. The types,
//! the findings and the report's text are `osmena_core::diagnostics`;
//! this module owns the files and the process-wide state.

#[allow(dead_code)]
mod retention;
#[allow(dead_code)]
mod run_log;

/// What a run log's first two lines say.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RunHeader {
    pub brand: String,
    /// The CI build number, or "local".
    pub build: String,
    /// The engine's name and version, "<name> <version>".
    pub engine: String,
    pub system: String,
    pub pid: u32,
    pub start_unix: u64,
}
