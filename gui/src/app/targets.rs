//! Target discovery runs off the UI thread; selection is pure state.

use std::time::Instant;

use super::App;
use crate::domain::injection::{Outcome, Phase};
use crate::domain::target::Target;
use crate::services::discovery;
use crate::services::process::Msg;

impl App {
    /// Kicks off a background /proc scan. A scan already in flight wins, so a
    /// fast rescan cannot pile up worker threads.
    pub(crate) fn scan(&mut self) {
        self.scan_at = Instant::now();
        if self.targets_scanning {
            return;
        }
        self.targets_scanning = true;
        let tx = self.tx.clone();
        let uid = self.owner_uid;
        std::thread::spawn(move || {
            let list = discovery::scan(uid);
            let _ = tx.send(Msg::Targets(list));
        });
    }

    /// Folds a fresh scan into the current selection.
    pub(crate) fn apply_targets(&mut self, list: Vec<Target>) {
        if let Some(pid) = self.selected {
            if !list.iter().any(|target| target.pid == pid) {
                self.selected = None;
            }
        }
        if self.selected.is_none() && list.len() == 1 {
            self.selected = Some(list[0].pid);
        }
        self.outcomes
            .retain(|pid, _| list.iter().any(|target| target.pid == *pid));
        self.target_list = list;
    }

    pub(crate) fn selected_target(&self) -> Option<&Target> {
        let pid = self.selected?;
        self.target_list.iter().find(|target| target.pid == pid)
    }

    pub(crate) fn injection_outcome(&self) -> Option<&Outcome> {
        self.outcomes.get(&self.inject_target?)
    }

    /// Counts of verified, in-flight and failed injections, for the rail legend.
    pub(crate) fn outcome_counts(&self) -> (usize, usize, usize) {
        let mut verified = 0;
        let mut loading = 0;
        let mut failed = 0;
        for outcome in self.outcomes.values() {
            match outcome.phase {
                Phase::Verified => verified += 1,
                Phase::Injecting | Phase::Loaded => loading += 1,
                Phase::Failed => failed += 1,
            }
        }
        (verified, loading, failed)
    }
}
