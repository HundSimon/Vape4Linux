//! Messages sent from worker threads back to the UI thread.

use std::path::PathBuf;

use crate::domain::target::Target;
use crate::services::java::JavaRuntime;

pub enum Msg {
    /// Port readiness of the loopback service.
    Health {
        http: bool,
        zeus: bool,
    },
    /// A completed /proc scan, produced by a background worker.
    Targets(Vec<Target>),
    /// Java discovery finished on a background worker.
    JavaDiscovered {
        service: Option<JavaRuntime>,
        gradle: Option<JavaRuntime>,
    },
    ServiceBuilt(Result<PathBuf, String>),
    BundleBuilt(Result<(), String>),
    Bootstrap(Result<String, String>),
    /// Result of probing the service with the payload's access token.
    BridgeAccount(Result<(), String>),
}
