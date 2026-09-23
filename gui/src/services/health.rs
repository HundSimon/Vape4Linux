//! Background readiness probe for the loopback service ports.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use crate::domain::service::{DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT};
use crate::services::process::{Msg, StopFlag};
use crate::services::service as service_ops;

/// Polls the service ports and, once per (re)start, verifies that the service
/// accepts the token the injected payload presents.
#[derive(Clone)]
pub struct HealthProbe {
    stop: StopFlag,
    verify_bridge: Arc<AtomicBool>,
}

impl Default for HealthProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl HealthProbe {
    pub fn new() -> Self {
        Self {
            stop: StopFlag::new(),
            verify_bridge: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Ask the next healthy probe to check the bridge account.
    pub fn request_bridge_check(&self) {
        self.verify_bridge.store(true, Ordering::Relaxed);
    }

    pub fn stop(&self) {
        self.stop.stop();
    }

    /// Runs the probe loop until stop is requested; call once.
    pub fn run(&self, tx: Sender<Msg>) {
        while !self.stop.stopped() {
            let http = service_ops::http_healthy(DEFAULT_HTTP_PORT);
            let zeus = service_ops::port_open(DEFAULT_ZEUS_PORT);
            if tx.send(Msg::Health { http, zeus }).is_err() {
                return;
            }
            if http && self.verify_bridge.swap(false, Ordering::Relaxed) {
                let result = service_ops::check_bridge_account(DEFAULT_HTTP_PORT);
                if tx.send(Msg::BridgeAccount(result)).is_err() {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(1400));
        }
    }
}
