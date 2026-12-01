//! What every tool can be asked to do, as plain functions over serialisable types. No window code.
//! Nothing returned from here holds a file path.

#![forbid(unsafe_code)]

pub mod annotate;
mod annotate_read;
pub mod backup;
pub mod clean;
#[cfg(test)]
mod contract_tests;
pub mod dashboards;
pub mod data_dir;
pub mod design;
pub mod docs;
mod docs_files;
mod docs_journal;
#[cfg(test)]
mod docs_tests;
pub mod error;
pub mod first_job;
pub mod projects;
pub mod sheets;
pub mod shell;
pub mod slides;
mod tool_files;

pub use error::{AppError, AppResult};
pub use shell::Shell;
