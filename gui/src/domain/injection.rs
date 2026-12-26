//! Injection vocabulary shared by the app, the services layer and the CLI.

use std::path::{Path, PathBuf};

/// Confirmation the payload writes once it is live inside the game.
pub const VERIFIED_MARKER: &str = "NativeBridge.start completed; Linux injection is active";
pub const FORCE_FAILED_MARKER: &str = "FORCE_BOOTSTRAP_FAILED";
pub const ATTACH_FAILED_MARKER: &str = "ATTACH_BOOTSTRAP_FAILED";
/// Written before a failure marker when the game has no world open yet.
pub const WORLD_REQUIRED_MARKER: &str = "WORLD_REQUIRED";
pub const WORLD_REQUIRED_REASON: &str =
    "Join a world or server first, then inject again. No game restart is needed.";
/// Precedes the reason when the payload was loaded but could not start.
pub const STARTUP_FAILED_MARKER: &str = "STARTUP_FAILED: ";
pub const THREAD_TIMEOUT_MARKER: &str = "Minecraft client/render thread was not found";

/// How the agent is loaded into the target JVM.
///
/// Attach mirrors the default path of tools/inject.sh: HotSpot's Attach API
/// loads the JVMTI agent. Force mirrors tools/inject.sh --force: the native
/// ptrace injector is used instead, which also works when Attach is disabled.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum InjectMode {
    Attach,
    Force,
}

impl InjectMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Attach => "Attach",
            Self::Force => "Force (ptrace)",
        }
    }
}

impl From<bool> for InjectMode {
    /// A true force flag selects the ptrace path.
    fn from(force: bool) -> Self {
        if force {
            Self::Force
        } else {
            Self::Attach
        }
    }
}

/// Progress of one injection, driven by real lifecycle milestones rather than
/// timers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Phase {
    Injecting,
    Loaded,
    Verified,
    Failed,
}

impl Phase {
    pub fn progress(self) -> f32 {
        match self {
            Self::Injecting => 0.35,
            Self::Loaded => 0.72,
            Self::Verified | Self::Failed => 1.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Injecting => "Starting injector",
            Self::Loaded => "Agent loaded · waiting for game",
            Self::Verified => "Injection verified",
            Self::Failed => "Injection failed",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::Injecting | Self::Loaded)
    }
}

/// Per-target injection result shown in the process list.
#[derive(Clone, Debug)]
pub struct Outcome {
    pub phase: Phase,
    pub message: String,
}

/// The files produced by ./gradlew prepareInjectionBundle.
#[derive(Clone, Debug)]
pub struct Artifacts {
    pub dir: PathBuf,
    pub agent: PathBuf,
    pub payload: PathBuf,
    pub attach_jar: PathBuf,
    pub force_binary: PathBuf,
}

impl Artifacts {
    pub fn detect(dir: &Path) -> Self {
        Self {
            dir: dir.to_path_buf(),
            agent: dir.join("libVape421Native.so"),
            payload: dir.join("Vape421Payload.jar"),
            attach_jar: dir.join("Vape421LinuxInjector.jar"),
            force_binary: dir.join("Vape421LinuxNativeInjector"),
        }
    }

    /// Names of the files that are missing or unreadable.
    pub fn missing(&self) -> Vec<String> {
        [
            ("libVape421Native.so", &self.agent),
            ("Vape421Payload.jar", &self.payload),
            ("Vape421LinuxInjector.jar", &self.attach_jar),
            ("Vape421LinuxNativeInjector", &self.force_binary),
        ]
        .into_iter()
        .filter(|(_, path)| {
            !std::fs::metadata(path)
                .map(|meta| meta.is_file())
                .unwrap_or(false)
        })
        .map(|(name, _)| name.to_string())
        .collect()
    }

    pub fn ready(&self) -> bool {
        self.missing().is_empty()
    }

    /// Current end of each bootstrap log. The payload appends to one log per
    /// PID, so this must be taken before launching: it separates a new attempt
    /// from the result of an earlier one.
    pub fn log_offsets(&self, pid: u32) -> Vec<(PathBuf, u64)> {
        self.log_candidates(pid)
            .into_iter()
            .map(|path| {
                let length = std::fs::metadata(&path).map_or(0, |meta| meta.len());
                (path, length)
            })
            .collect()
    }

    /// Directories that may hold the native bootstrap log for a PID.
    pub fn log_candidates(&self, pid: u32) -> Vec<PathBuf> {
        let name = format!("vape421-native-{pid}.log");
        vec![
            crate::util::injection_state_dir().join(&name),
            self.dir.join(name),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{InjectMode, Phase};

    #[test]
    fn injection_progress_tracks_real_milestones() {
        assert_eq!(Phase::Injecting.progress(), 0.35);
        assert_eq!(Phase::Loaded.progress(), 0.72);
        assert_eq!(Phase::Verified.progress(), 1.0);
        assert_eq!(Phase::Failed.progress(), 1.0);
        assert!(Phase::Injecting.is_active());
        assert!(Phase::Loaded.is_active());
        assert!(!Phase::Verified.is_active());
        assert!(!Phase::Failed.is_active());
    }

    #[test]
    fn force_flag_selects_the_ptrace_mode() {
        assert_eq!(InjectMode::from(true), InjectMode::Force);
        assert_eq!(InjectMode::from(false), InjectMode::Attach);
    }
}
