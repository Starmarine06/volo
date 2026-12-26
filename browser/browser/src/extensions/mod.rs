//! Chrome extension support. Stage 1: package and manifest checks. See engine/docs/extensions.md.
//! Nothing here runs extension code yet, and the module is off unless `extensions.enabled` is set.

pub mod crx;
pub mod manifest;
pub mod package;
pub mod paths;
