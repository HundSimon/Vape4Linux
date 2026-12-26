//! Presentation-independent application state and background work.
//!
//! The struct owns an explicit snapshot of everything the window renders. Slow
//! work (Java discovery, /proc scans, builds) runs on worker threads under
//! crate::services and reports back through a channel, so the UI thread never
//! blocks on disk or on a child process.

mod injection;
mod service;
mod targets;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::{Duration, Instant};

use crate::domain::config::Settings;
use crate::domain::injection::{Artifacts, InjectMode, Outcome, Phase};
use crate::domain::service::{ServiceState, DEFAULT_HTTP_PORT};
use crate::domain::target::Target;
use crate::services::health::HealthProbe;
use crate::services::injection as injection_ops;
use crate::services::java::JavaRuntime;
use crate::services::process::{CancelToken, Finished, Job, LogBuffer, LogKind, Msg};
use crate::services::service as service_ops;
use crate::util;

pub struct App {
    /// Filter for the process list.
    pub(crate) query: String,

    // Environment and settings
    pub(crate) settings: Settings,
    pub(crate) repo_root: Option<PathBuf>,
    pub(crate) artifacts: Option<Artifacts>,
    pub(crate) service_jar: Option<PathBuf>,
    pub(crate) service_java: Option<JavaRuntime>,
    pub(crate) gradle_jdk: Option<JavaRuntime>,
    /// Set once Java discovery has finished, so the UI can show a loading state.
    pub(crate) java_ready: bool,
    pub(crate) owner_uid: u32,

    // Service
    pub(crate) service_state: ServiceState,
    pub(crate) service_job: Option<Job>,
    pub(crate) service_healthy: bool,
    pub(crate) zeus_open: bool,
    pub(crate) health_misses: u32,
    pub(crate) probe: HealthProbe,

    // Builds
    pub(crate) service_building: bool,
    pub(crate) service_build_cancel: Option<CancelToken>,
    pub(crate) bundle_building: bool,
    pub(crate) bundle_build_cancel: Option<CancelToken>,

    // Targets
    pub(crate) target_list: Vec<Target>,
    pub(crate) targets_scanning: bool,
    pub(crate) selected: Option<u32>,
    pub(crate) outcomes: HashMap<u32, Outcome>,
    pub(crate) scan_at: Instant,

    // Injection
    pub(crate) inject_job: Option<Job>,
    pub(crate) inject_target: Option<u32>,
    pub(crate) inject_mode: InjectMode,
    pub(crate) bootstrap_cancel: Option<CancelToken>,
    /// Bootstrap logs and their length when the current injection started.
    pub(crate) bootstrap_logs: Vec<(PathBuf, u64)>,
    pub(crate) status: Option<(LogKind, String)>,

    // Diagnostics
    pub(crate) log: LogBuffer,
    pub(crate) tx: Sender<Msg>,
    pub(crate) rx: Receiver<Msg>,
}

impl App {
    pub fn new() -> Self {
        let settings = Settings::load();
        let repo_root = util::repo_root();
        let artifacts = injection_ops::find_artifacts(repo_root.as_deref());
        let service_jar = util::find_service_jar(repo_root.as_deref());
        let inject_mode = InjectMode::from(settings.force_attach);
        let owner_uid = util::target_owner_uid();

        let (tx, rx) = channel();
        let mut app = Self {
            query: String::new(),
            settings,
            repo_root,
            artifacts,
            service_jar,
            service_java: None,
            gradle_jdk: None,
            java_ready: false,
            owner_uid,
            service_state: ServiceState::Missing,
            service_job: None,
            service_healthy: false,
            zeus_open: false,
            health_misses: 0,
            probe: HealthProbe::new(),
            service_building: false,
            service_build_cancel: None,
            bundle_building: false,
            bundle_build_cancel: None,
            target_list: Vec::new(),
            targets_scanning: false,
            selected: None,
            outcomes: HashMap::new(),
            scan_at: Instant::now() - Duration::from_secs(10),
            inject_job: None,
            inject_target: None,
            inject_mode,
            bootstrap_cancel: None,
            bootstrap_logs: Vec::new(),
            status: None,
            log: LogBuffer::new(),
            tx,
            rx,
        };

        app.log.push(
            "app",
            LogKind::Dim,
            format!(
                "OpenVape {} · uid {} · {}",
                env!("CARGO_PKG_VERSION"),
                app.owner_uid,
                app.repo_root
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "checkout not detected".to_string())
            ),
        );

        app.start_health_probe();
        app.discover_java();
        app.scan();
        app
    }

    fn start_health_probe(&self) {
        let probe = self.probe.clone();
        let tx = self.tx.clone();
        std::thread::spawn(move || probe.run(tx));
    }

    // -------------------------------------------------------------- messaging

    pub(crate) fn pump(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Msg::Targets(list) => {
                    self.targets_scanning = false;
                    self.apply_targets(list);
                }
                Msg::JavaDiscovered { service, gradle } => {
                    self.service_java = service;
                    self.gradle_jdk = gradle;
                    self.java_ready = true;
                    match &self.service_java {
                        Some(java) => {
                            let line = java.describe();
                            self.log.push("app", LogKind::Dim, format!("Using {line}"));
                        }
                        None => self.log.push(
                            "app",
                            LogKind::Error,
                            "No Java 17+ runtime found: the service and the attach injector cannot run",
                        ),
                    }
                    self.bootstrap_service();
                }
                Msg::Health { http, zeus } => {
                    self.zeus_open = zeus;
                    if http {
                        self.health_misses = 0;
                        self.service_healthy = true;
                        match self.service_state {
                            ServiceState::Starting => {
                                self.service_state = ServiceState::Running;
                                self.log.push(
                                    "service",
                                    LogKind::Good,
                                    format!("The service answers on 127.0.0.1:{DEFAULT_HTTP_PORT}"),
                                );
                            }
                            ServiceState::Stopped | ServiceState::Missing
                                if self.service_job.is_none() =>
                            {
                                self.service_state = ServiceState::External;
                            }
                            _ => {}
                        }
                    } else {
                        self.health_misses += 1;
                        if self.health_misses >= 3 {
                            self.service_healthy = false;
                            if self.service_job.is_none() {
                                if matches!(self.service_state, ServiceState::External) {
                                    self.service_state = ServiceState::Stopped;
                                }
                            } else if matches!(self.service_state, ServiceState::Running) {
                                self.service_state = ServiceState::Starting;
                            }
                        }
                    }
                }
                Msg::BridgeAccount(result) => match result {
                    Ok(()) => self.log.push(
                        "service",
                        LogKind::Good,
                        format!(
                            "Access token \"{}\" authenticates against the service",
                            service_ops::BRIDGE_TOKEN
                        ),
                    ),
                    Err(reason) => {
                        self.log.push(
                            "service",
                            LogKind::Error,
                            format!(
                                "The service rejected the payload's access token: {reason}. The in-game Online page will show a connection error."
                            ),
                        );
                        self.status =
                            Some((LogKind::Error, format!("Service auth failed: {reason}")));
                    }
                },
                Msg::ServiceBuilt(result) => {
                    self.service_building = false;
                    self.service_build_cancel = None;
                    match result {
                        Ok(jar) => {
                            if let Some(root) = &self.repo_root {
                                service_ops::mirror_jar(&jar, &root.join("build/service"));
                            }
                            self.service_jar = Some(jar.clone());
                            self.start_service(jar);
                        }
                        Err(error) => self.service_state = ServiceState::Failed(error),
                    }
                }
                Msg::BundleBuilt(result) => {
                    self.bundle_building = false;
                    self.bundle_build_cancel = None;
                    match result {
                        Ok(()) => {
                            self.artifacts =
                                injection_ops::find_artifacts(self.repo_root.as_deref());
                            self.status =
                                Some((LogKind::Good, "Injection bundle rebuilt".to_string()));
                        }
                        Err(error) => self.status = Some((LogKind::Error, error)),
                    }
                }
                Msg::Bootstrap(result) => self.on_bootstrap(result),
            }
        }
    }

    fn on_bootstrap(&mut self, result: Result<String, String>) {
        let Some(pid) = self.inject_target else {
            return;
        };
        match result {
            Ok(_) => {
                if let Some(outcome) = self.outcomes.get_mut(&pid) {
                    outcome.phase = Phase::Verified;
                    outcome.message = "Agent active in the game".to_string();
                }
                self.log.push(
                    "inject",
                    LogKind::Good,
                    format!("Bootstrap confirmed for PID {pid}"),
                );
                self.status = Some((
                    LogKind::Good,
                    format!("Agent verified in PID {pid} — OpenVape is live"),
                ));
            }
            Err(reason) => {
                if let Some(outcome) = self.outcomes.get_mut(&pid) {
                    outcome.phase = Phase::Failed;
                    outcome.message = reason.clone();
                }
                self.log.push("inject", LogKind::Warn, reason.clone());
                if let Some(artifacts) = &self.artifacts {
                    if let Some(tail) = injection_ops::bootstrap_tail(pid, artifacts, 6) {
                        self.log.push("bootstrap", LogKind::Dim, tail);
                    }
                }
                self.status = Some((LogKind::Warn, reason));
            }
        }
    }

    pub(crate) fn poll_jobs(&mut self) {
        // Long-lived service process
        let mut finished: Option<Finished> = None;
        if let Some(job) = self.service_job.as_mut() {
            finished = job.poll();
        }
        if let Some(done) = finished {
            self.service_job = None;
            self.service_healthy = false;
            if service_ops::http_healthy(DEFAULT_HTTP_PORT) {
                self.service_state = ServiceState::External;
            } else if done.success {
                self.log
                    .push("service", LogKind::Warn, "The service exited");
                self.service_state = ServiceState::Stopped;
            } else {
                self.service_state = ServiceState::Failed(format!(
                    "The service exited with status {}",
                    done.code
                        .map(|code| code.to_string())
                        .unwrap_or_else(|| "?".to_string())
                ));
            }
        }

        // Injector process
        let mut finished: Option<Finished> = None;
        if let Some(job) = self.inject_job.as_mut() {
            finished = job.poll();
        }
        if let Some(done) = finished {
            let interpretation = self
                .inject_job
                .as_ref()
                .map(|job| injection_ops::interpret(self.inject_mode, job))
                .unwrap_or_else(|| Err("The injector disappeared".to_string()));
            self.inject_job = None;
            let pid = self.inject_target;
            self.log.push(
                "inject",
                LogKind::Dim,
                format!(
                    "The injector finished in {:.1}s",
                    done.duration.as_secs_f32()
                ),
            );

            match interpretation {
                Ok(message) => {
                    if let Some(pid) = pid {
                        if let Some(outcome) = self.outcomes.get_mut(&pid) {
                            outcome.phase = Phase::Loaded;
                            outcome.message = "Loaded, waiting for the game".to_string();
                        }
                    }
                    self.log.push("inject", LogKind::Good, message.clone());
                    self.status = Some((
                        LogKind::Good,
                        format!("{message} — waiting for the payload to confirm"),
                    ));
                    if pid.is_some() {
                        self.watch_bootstrap();
                    }
                }
                Err(error) => {
                    if let Some(pid) = pid {
                        if let Some(outcome) = self.outcomes.get_mut(&pid) {
                            outcome.phase = Phase::Failed;
                            outcome.message = error.clone();
                        }
                    }
                    self.log.push("inject", LogKind::Error, error.clone());
                    self.status = Some((LogKind::Error, error));
                }
            }
        }
    }

    pub(crate) fn tick(&mut self) {
        let interval = if self.inject_job.is_some() {
            Duration::from_millis(1500)
        } else {
            Duration::from_millis(2000)
        };
        if self.scan_at.elapsed() >= interval {
            self.scan();
        }
    }

    pub(crate) fn shutdown(&mut self) {
        self.probe.stop();
        if let Some(cancel) = self.bootstrap_cancel.take() {
            cancel.cancel();
        }
        if let Some(job) = self.service_job.as_mut() {
            job.terminate();
        }
        self.service_job = None;
    }
}
