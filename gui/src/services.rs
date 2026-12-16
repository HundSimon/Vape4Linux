//! Side-effecting adapters: child processes, /proc, the loopback service and
//! Java discovery. Everything here is GUI-framework agnostic.

pub mod discovery;
pub mod health;
pub mod injection;
pub mod java;
pub mod lunar;
pub mod messages;
pub mod process;
pub mod service;
