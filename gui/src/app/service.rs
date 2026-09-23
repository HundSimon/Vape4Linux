//! Service control: discovery, bootstrap, start/stop and background builds.

use std::path::PathBuf;

use super::App;
use crate::domain::service::{ServiceConfig, ServiceState, DEFAULT_HTTP_PORT, DEFAULT_ZEUS_PORT};
use crate::services::java;
use crate::services::process::{CancelToken, LogKind, Msg};
use crate::services::service as service_ops;
use crate::util;

impl App {
    /// Java discovery runs off the UI thread; the result arrives as a
    /// JavaDiscovered message and then bootstraps the service.
    pub(crate) fn discover_java(&mut self) {
        let tx = self.tx.clone();
        let configured = self.settings.java_path.clone();
        std::thread::spawn(move || {
            let service = configured
                .as_deref()
                .map(PathBuf::from)
                .and_then(|path| java::probe_java_path(&path))
                .or_else(|| java::discover_java(17, None));
            let gradle = java::discover_java(17, Some(23));
            let _ = tx.send(Msg::JavaDiscovered { service, gradle });
        });
    }

    pub(crate) fn bootstrap_service(&mut self) {
        if let Some(jar) = self.service_jar.clone() {
            self.start_service(jar);
        } else if self.settings.auto_build {
            self.start_service_build();
        } else {
            self.service_state = ServiceState::Missing;
        }
    }

    pub(crate) fn start_service(&mut self, jar: PathBuf) {
        let Some(java) = self.service_java.clone() else {
            self.service_state = ServiceState::Failed("No Java runtime available".to_string());
            return;
        };

        // Never fight another process for the same ports.
        if service_ops::http_healthy(DEFAULT_HTTP_PORT) {
            self.service_state = ServiceState::External;
            self.service_jar = Some(jar);
            self.log.push(
                "service",
                LogKind::Good,
                format!("Reusing the service already listening on port {DEFAULT_HTTP_PORT}"),
            );
            return;
        }

        let data_file = util::service_state_dir().join("vape-service.json");

        // The injected payload authenticates with the stub loader token, which
        // no VapeService build creates an account for. Provision it while the
        // service is stopped, otherwise the client shows
        // "Error establishing connection".
        if let Err(error) = service_ops::provision_bridge_account(&data_file, &self.log) {
            self.log.push(
                "service",
                LogKind::Error,
                format!("Could not provision the bridge account: {error}"),
            );
        }
        self.probe.request_bridge_check();

        let config = ServiceConfig {
            java_path: java.path,
            jar: jar.clone(),
            http_port: DEFAULT_HTTP_PORT,
            zeus_port: DEFAULT_ZEUS_PORT,
            data_file,
        };
        match service_ops::launch(&config, &self.log) {
            Ok(job) => {
                self.log.push(
                    "service",
                    LogKind::Info,
                    format!("Started the local service (pid {})", job.pid),
                );
                self.service_job = Some(job);
                self.service_jar = Some(jar);
                self.service_state = ServiceState::Starting;
                self.service_healthy = false;
                self.health_misses = 0;
            }
            Err(error) => {
                let message = error.to_string();
                self.log.push("service", LogKind::Error, message.clone());
                self.service_state = ServiceState::Failed(message);
            }
        }
    }

    pub(crate) fn stop_service(&mut self) {
        if let Some(job) = self.service_job.as_mut() {
            job.terminate();
        }
        self.service_job = None;
        self.service_healthy = false;
        self.service_state = if service_ops::http_healthy(DEFAULT_HTTP_PORT) {
            ServiceState::External
        } else {
            ServiceState::Stopped
        };
        self.probe.request_bridge_check();
        self.log
            .push("service", LogKind::Warn, "Stopped the local service");
    }

    pub(crate) fn start_service_build(&mut self) {
        if self.service_building {
            return;
        }
        let Some(jdk) = self.gradle_jdk.clone() else {
            self.service_state = ServiceState::Failed(
                "A JDK between 17 and 22 is required to build the service".to_string(),
            );
            self.log.push(
                "build",
                LogKind::Error,
                "No usable JDK found; install openjdk-17 or set JAVA_HOME",
            );
            return;
        };

        let dir = util::service_source_dir();
        let log = self.log.clone();
        let tx = self.tx.clone();
        let cancel = CancelToken::new();
        self.service_build_cancel = Some(cancel.clone());
        self.service_building = true;
        self.service_state = ServiceState::Building("cloning the service repository…".to_string());
        self.log.push(
            "build",
            LogKind::Info,
            "Preparing the service (clone + Gradle build)",
        );

        std::thread::spawn(move || {
            let result = service_ops::ensure_source(&dir, &log, &cancel)
                .and_then(|_| service_ops::build_source(&dir, &jdk, &log, &cancel));
            let _ = tx.send(Msg::ServiceBuilt(result));
        });
    }

    pub(crate) fn start_bundle_build(&mut self) {
        if self.bundle_building {
            return;
        }
        let Some(root) = self.repo_root.clone() else {
            self.status = Some((
                LogKind::Error,
                "The Vape4Linux checkout was not found; set OPENVAPE_ROOT".to_string(),
            ));
            return;
        };
        let Some(jdk) = self.gradle_jdk.clone() else {
            self.status = Some((
                LogKind::Error,
                "A JDK between 17 and 22 is required to rebuild the bundle".to_string(),
            ));
            return;
        };

        let log = self.log.clone();
        let tx = self.tx.clone();
        let cancel = CancelToken::new();
        self.bundle_build_cancel = Some(cancel.clone());
        self.bundle_building = true;

        std::thread::spawn(move || {
            let result = service_ops::build_injection_bundle(&root, &jdk, &log, &cancel);
            let _ = tx.send(Msg::BundleBuilt(result));
        });
    }
}
