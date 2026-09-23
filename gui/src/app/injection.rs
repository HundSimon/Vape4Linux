//! Starting an injection and watching the payload confirm itself.

use super::App;
use crate::domain::injection::{Outcome, Phase};
use crate::services::discovery;
use crate::services::injection as injection_ops;
use crate::services::process::{CancelToken, LogKind};

impl App {
    /// True when a target is selected and every prerequisite is available.
    pub(crate) fn can_inject(&self) -> bool {
        self.selected_target().is_some()
            && self
                .artifacts
                .as_ref()
                .map(|artifacts| artifacts.ready())
                .unwrap_or(false)
            && self.service_java.is_some()
    }

    /// The phase of the most recent injection, if any.
    pub(crate) fn injection_phase(&self) -> Option<Phase> {
        self.injection_outcome().map(|outcome| outcome.phase)
    }

    pub(crate) fn start_injection(&mut self) {
        let Some(pid) = self.selected else {
            self.status = Some((
                LogKind::Error,
                "Select a Minecraft process first".to_string(),
            ));
            return;
        };
        // Re-check the target exactly like tools/inject.sh does: the process
        // may have exited, changed owner, or been replaced since the last scan.
        let target = match discovery::inspect(pid, self.owner_uid) {
            Ok(target) => target,
            Err(error) => {
                self.log.push("inject", LogKind::Error, error.clone());
                self.status = Some((LogKind::Error, error));
                self.scan();
                return;
            }
        };
        let Some(artifacts) = self.artifacts.clone() else {
            self.status = Some((
                LogKind::Error,
                "The injection bundle is missing; rebuild it first".to_string(),
            ));
            return;
        };
        let Some(java) = self.service_java.clone() else {
            self.status = Some((LogKind::Error, "No Java 17+ runtime found".to_string()));
            return;
        };

        let mode = self.inject_mode;
        match injection_ops::launch(&target, &artifacts, mode, &java, self.owner_uid, &self.log) {
            Ok(job) => {
                self.inject_target = Some(target.pid);
                self.inject_job = Some(job);
                self.outcomes.insert(
                    target.pid,
                    Outcome {
                        phase: Phase::Injecting,
                        message: format!("Injecting into PID {}", target.pid),
                    },
                );
                self.status = Some((
                    LogKind::Info,
                    format!("{} → PID {} ({})", mode.label(), target.pid, target.kind),
                ));
            }
            Err(error) => {
                self.inject_target = Some(target.pid);
                self.outcomes.insert(
                    target.pid,
                    Outcome {
                        phase: Phase::Failed,
                        message: error.clone(),
                    },
                );
                self.log.push("inject", LogKind::Error, error.clone());
                self.status = Some((LogKind::Error, error));
            }
        }
    }

    /// Watches the native bootstrap log after the injector process exits.
    pub(crate) fn watch_bootstrap(&mut self, pid: u32) {
        let Some(artifacts) = self.artifacts.clone() else {
            return;
        };
        if let Some(cancel) = self.bootstrap_cancel.take() {
            cancel.cancel();
        }
        let cancel = CancelToken::new();
        self.bootstrap_cancel = Some(cancel.clone());
        injection_ops::watch_bootstrap(pid, &artifacts, self.tx.clone(), cancel);
    }
}
