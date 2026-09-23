//! The local VapeService: presentation-independent states and facts.

use std::path::PathBuf;

pub const SERVICE_REPOSITORY: &str = "https://github.com/OpenVapeCN/VapeService.git";
pub const DEFAULT_HTTP_PORT: u16 = 8080;
pub const DEFAULT_ZEUS_PORT: u16 = 8091;

/// The access token the injected client presents.
///
/// The POSIX loader bootstrap is a stub that hands the payload the literal
/// "0" (native/loader_bootstrap_posix.c: vape_loader_access_token()). The
/// service documentation claims it creates an account for that token on first
/// start, but nothing in the service does: accounts are only minted by
/// POST /loader/login (which returns a random 48 hex digit token) or by the
/// App Auth browser challenge. Because FileStore.requireAccount rejects
/// unknown tokens, every /api/v1/0/... request answers
/// {"successful":false,"error":"Invalid access token"} and the Zeus handshake
/// closes the socket. The client then shows "Error establishing connection /
/// Unknown error", so the GUI provisions the account itself before starting
/// the service.
pub const BRIDGE_TOKEN: &str = "0";

/// Lifecycle of the local service process.
#[derive(Clone, PartialEq, Debug)]
pub enum ServiceState {
    Missing,
    Building(String),
    Starting,
    Running,
    /// Another process already owns the ports; OpenVape reuses it.
    External,
    Stopped,
    Failed(String),
}

impl ServiceState {
    pub fn is_alive(&self) -> bool {
        matches!(self, Self::Running | Self::External)
    }

    pub fn is_busy(&self) -> bool {
        matches!(self, Self::Starting | Self::Building(_))
    }

    pub fn is_failed(&self) -> bool {
        matches!(self, Self::Failed(_))
    }
}

/// Everything needed to launch the service process.
#[derive(Clone, Debug)]
pub struct ServiceConfig {
    pub java_path: PathBuf,
    pub jar: PathBuf,
    pub http_port: u16,
    pub zeus_port: u16,
    pub data_file: PathBuf,
}

/// Human readable one-liner for the service row.
pub fn describe(state: &ServiceState, http_port: u16, zeus_port: u16) -> String {
    match state {
        ServiceState::Running => format!("127.0.0.1:{http_port} · Zeus {zeus_port}"),
        ServiceState::External => format!("reusing 127.0.0.1:{http_port} · Zeus {zeus_port}"),
        ServiceState::Starting => "waiting for the HTTP endpoint…".to_string(),
        ServiceState::Building(step) => step.clone(),
        ServiceState::Stopped => "not running".to_string(),
        ServiceState::Missing => "not built yet".to_string(),
        ServiceState::Failed(reason) => reason.clone(),
    }
}
