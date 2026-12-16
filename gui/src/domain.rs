//! Framework-free domain models and rules.
//!
//! Nothing in this module touches the GUI toolkit or spawns processes; the
//! modules under crate::services perform the side effects these models
//! describe, and crate::native_ui renders them.

pub mod config;
pub mod injection;
pub mod service;
pub mod target;
