//! Launching the two injectors and watching the native bootstrap log.
//!
//! Attach mirrors the default path of tools/inject.sh (HotSpot's Attach API);
//! Force mirrors tools/inject.sh --force (the native ptrace injector).

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::domain::injection::{
    Artifacts, InjectMode, ATTACH_FAILED_MARKER, FORCE_FAILED_MARKER, STARTUP_FAILED_MARKER,
    THREAD_TIMEOUT_MARKER, VERIFIED_MARKER, WORLD_REQUIRED_MARKER, WORLD_REQUIRED_REASON,
};
use crate::domain::target::Target;
use crate::services::java::JavaRuntime;
use crate::services::process::{CancelToken, Job, LogBuffer, LogKind, Msg};
use crate::util;

fn is_readable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file())
        .unwrap_or(false)
}

fn is_executable(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        .unwrap_or(false)
}

/// Locates build/injection next to the repository or the executable.
pub fn find_artifacts(repo_root: Option<&Path>) -> Option<Artifacts> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(root) = repo_root {
        candidates.push(root.join("build/injection"));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            candidates.push(parent.join("injection"));
            candidates.push(parent.to_path_buf());
        }
    }
    candidates
        .into_iter()
        .find(|dir| dir.join("Vape421Payload.jar").is_file())
        .map(|dir| Artifacts::detect(&dir))
}

pub fn runtime_agent_path(agent: &Path) -> Result<PathBuf, String> {
    let bytes = std::fs::read(agent)
        .map_err(|error| format!("Cannot read {}: {error}", agent.display()))?;
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let digest = hasher.finalize();
    let short: String = digest
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(util::injection_state_dir().join(format!("libVape421Native-{short}.so")))
}

/// Replicates the immutable, content-addressed copy the shell helper performs
/// before a force injection.
pub fn prepare_force_agent(
    agent: &Path,
    target_uid: u32,
    target_gid: u32,
    log: &LogBuffer,
) -> Result<PathBuf, String> {
    let runtime_agent = runtime_agent_path(agent)?;
    let dir = runtime_agent
        .parent()
        .ok_or_else(|| "Invalid runtime agent path".to_string())?;

    std::fs::create_dir_all(dir)
        .map_err(|error| format!("Cannot create {}: {error}", dir.display()))?;
    let _ = std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700));

    if !runtime_agent.exists() {
        std::fs::copy(agent, &runtime_agent).map_err(|error| {
            format!(
                "Cannot copy the agent to {}: {error}",
                runtime_agent.display()
            )
        })?;
        let _ = std::fs::set_permissions(&runtime_agent, std::fs::Permissions::from_mode(0o400));
        if util::effective_uid() == 0 {
            let _ = std::os::unix::fs::chown(&runtime_agent, Some(target_uid), Some(target_gid));
        }
        log.push(
            "inject",
            LogKind::Dim,
            format!("Published immutable agent: {}", runtime_agent.display()),
        );
    }

    // cmp -s in the shell helper: never load an artifact that was tampered with.
    let original = std::fs::read(agent).map_err(|error| error.to_string())?;
    let installed = std::fs::read(&runtime_agent).map_err(|error| error.to_string())?;
    if original != installed {
        return Err(format!(
            "Immutable runtime agent does not match the build artifact: {}",
            runtime_agent.display()
        ));
    }
    Ok(runtime_agent)
}

fn target_gid(pid: u32) -> u32 {
    std::fs::read_to_string(format!("/proc/{pid}/status"))
        .ok()
        .and_then(|status| {
            status.lines().find_map(|line| {
                line.strip_prefix("Gid:")
                    .and_then(|rest| rest.split_whitespace().nth(1))
                    .and_then(|value| value.parse().ok())
            })
        })
        .unwrap_or(0)
}

/// Everything that must hold before the target is touched.
pub fn preflight(
    target: &Target,
    artifacts: &Artifacts,
    mode: InjectMode,
    java: &JavaRuntime,
) -> Result<(), String> {
    let missing = artifacts.missing();
    if !missing.is_empty() {
        return Err(format!("Missing build output: {}", missing.join(", ")));
    }
    if mode == InjectMode::Attach {
        if !is_readable(&java.path) {
            return Err(format!("Java runtime not found: {}", java.path.display()));
        }
        if target.attach_disabled {
            let detail = if target.kind == "Lunar Client" {
                crate::services::lunar::attach_hint()
            } else {
                "This JVM was started with -XX:+DisableAttachMechanism. Use force mode, or start the client without that flag and restart the game."
                    .to_string()
            };
            return Err(format!("Attach is unavailable for PID {}: {detail}", target.pid));
        }
    }
    if mode == InjectMode::Force && !is_executable(&artifacts.force_binary) {
        return Err(format!(
            "The native injector is not executable: {}",
            artifacts.force_binary.display()
        ));
    }
    Ok(())
}

/// Spawns the injector for target and returns the running job.
pub fn launch(
    target: &Target,
    artifacts: &Artifacts,
    mode: InjectMode,
    java: &JavaRuntime,
    owner_uid: u32,
    log: &LogBuffer,
) -> Result<Job, String> {
    preflight(target, artifacts, mode, java)?;

    match mode {
        InjectMode::Attach => {
            log.push(
                "inject",
                LogKind::Warn,
                format!(
                    "The agent and payload inherit every permission of PID {}",
                    target.pid
                ),
            );
            let mut command = Command::new(&java.path);
            command
                .arg("--add-modules")
                .arg("jdk.attach")
                .arg("-jar")
                .arg(&artifacts.attach_jar)
                .arg(target.pid.to_string())
                .arg(&artifacts.agent)
                .arg(&artifacts.payload);
            Job::spawn("inject", &mut command, log, &[], true)
                .map_err(|error| format!("Cannot start the injector: {error}"))
        }
        InjectMode::Force => {
            let agent =
                prepare_force_agent(&artifacts.agent, owner_uid, target_gid(target.pid), log)?;
            log.push(
                "inject",
                LogKind::Warn,
                format!(
                    "Force mode uses ptrace to execute native code inside PID {}",
                    target.pid
                ),
            );

            // Yama normally only lets a process trace its own descendants.
            let elevate = util::ptrace_needs_root(target.pid);
            let mut command = if elevate {
                let prompt = util::pkexec_path().ok_or_else(|| {
                    "ptrace needs root here but pkexec is not installed. Start OpenVape with sudo, or lower kernel.yama.ptrace_scope."
                        .to_string()
                })?;
                log.push(
                    "inject",
                    LogKind::Warn,
                    "ptrace is restricted by Yama; authorising through pkexec",
                );
                let mut command = Command::new(prompt);
                command.arg(&artifacts.force_binary);
                command
            } else {
                Command::new(&artifacts.force_binary)
            };
            command
                .arg(target.pid.to_string())
                .arg(&agent)
                .arg(&artifacts.payload);
            Job::spawn("inject", &mut command, log, &[], true)
                .map_err(|error| format!("Cannot start the native injector: {error}"))
        }
    }
}

/// Exit-code plus stdout interpretation, matching the shell helper's contract.
pub fn interpret(mode: InjectMode, job: &Job) -> Result<String, String> {
    match job.exit_code() {
        Some(0) => {
            let confirmed = match mode {
                InjectMode::Attach => job.stdout_contains("agent loaded into PID"),
                InjectMode::Force => {
                    job.stdout_contains("started its native bootstrap in PID")
                        || job.stdout_contains("native bootstrap")
                }
            };
            if confirmed {
                Ok("The agent was loaded into the target JVM".to_string())
            } else {
                Ok("The injector exited successfully".to_string())
            }
        }
        Some(code) => Err(format!("The injector exited with status {code}")),
        None => Err("The injector stopped without reporting a status".to_string()),
    }
}

/// The result recorded in one attempt's log output, once there is one.
fn bootstrap_result(text: &str) -> Option<Result<String, String>> {
    if text.contains(VERIFIED_MARKER) {
        return Some(Ok(VERIFIED_MARKER.to_string()));
    }
    let marker = [FORCE_FAILED_MARKER, ATTACH_FAILED_MARKER]
        .into_iter()
        .find(|marker| text.contains(marker))?;
    Some(Err(if text.contains(WORLD_REQUIRED_MARKER) {
        WORLD_REQUIRED_REASON.to_string()
    } else if let Some((_, rest)) = text.split_once(STARTUP_FAILED_MARKER) {
        let reason = rest.lines().next().unwrap_or_default().trim_end();
        format!("Vape could not start: {reason}. Restart the game before injecting again.")
    } else {
        format!("The native bootstrap reported {marker}")
    }))
}

/// Reads what was appended to a log after `offset`.
fn read_from(path: &Path, offset: u64) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    // A shorter file was replaced, so all of it is new.
    let start = usize::try_from(offset)
        .ok()
        .filter(|start| *start <= bytes.len())
        .unwrap_or(0);
    Some(String::from_utf8_lossy(&bytes[start..]).into_owned())
}

/// Watches the native bootstrap log until the payload reports that it is live.
///
/// This is the only reliable confirmation: the injector returns as soon as the
/// library is loaded, while the payload still has to attach to the render
/// thread. `logs` comes from [`Artifacts::log_offsets`], taken before launch.
pub fn watch_bootstrap(logs: Vec<(PathBuf, u64)>, tx: Sender<Msg>, cancel: CancelToken) {
    let deadline = Instant::now() + Duration::from_secs(95);
    std::thread::spawn(move || {
        let mut last_seen: Option<String> = None;
        loop {
            if cancel.stopped() {
                return;
            }
            for (path, offset) in &logs {
                let Some(text) = read_from(path, *offset) else {
                    continue;
                };
                if let Some(result) = bootstrap_result(&text) {
                    let _ = tx.send(Msg::Bootstrap(result));
                    return;
                }
                if let Some(line) = text.lines().rev().find(|line| !line.trim().is_empty()) {
                    last_seen = Some(line.to_string());
                }
            }
            if Instant::now() >= deadline {
                let reason = match last_seen {
                    Some(line) if line.contains(THREAD_TIMEOUT_MARKER) => {
                        "The payload could not find the Minecraft client thread".to_string()
                    }
                    Some(line) => format!("No confirmation after 95s · last log line: {line}"),
                    None => "No native bootstrap log was written".to_string(),
                };
                let _ = tx.send(Msg::Bootstrap(Err(reason)));
                return;
            }
            std::thread::sleep(Duration::from_millis(600));
        }
    });
}

/// Reads the tail of the bootstrap log for display.
pub fn bootstrap_tail(pid: u32, artifacts: &Artifacts, lines: usize) -> Option<String> {
    for path in artifacts.log_candidates(pid) {
        if let Ok(text) = std::fs::read_to_string(&path) {
            let collected: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
            let start = collected.len().saturating_sub(lines);
            return Some(collected[start..].join("\n"));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::{bootstrap_result, read_from, VERIFIED_MARKER, WORLD_REQUIRED_REASON};

    const REFUSED: &str = "NativeBridge.start: java.lang.IllegalStateException: \
        WORLD_REQUIRED: join a world or server first, then inject again\n\
        ATTACH_BOOTSTRAP_FAILED\n";

    #[test]
    fn failures_are_reported_with_their_reason() {
        assert_eq!(
            bootstrap_result(REFUSED),
            Some(Err(WORLD_REQUIRED_REASON.to_string()))
        );
        assert_eq!(
            bootstrap_result("ATTACH_BOOTSTRAP_FAILED\n"),
            Some(Err(
                "The native bootstrap reported ATTACH_BOOTSTRAP_FAILED".to_string()
            ))
        );
        assert_eq!(
            bootstrap_result("x: STARTUP_FAILED: no frames\nATTACH_BOOTSTRAP_FAILED\n"),
            Some(Err(
                "Vape could not start: no frames. Restart the game before injecting again."
                    .to_string()
            ))
        );
        assert_eq!(bootstrap_result("Loading Linux payload\n"), None);
    }

    #[test]
    fn a_retry_ignores_the_previous_attempts_result() {
        let path = std::env::temp_dir().join(format!("openvape-retry-{}.log", std::process::id()));
        std::fs::write(&path, REFUSED).unwrap();
        let offset = REFUSED.len() as u64;
        assert_eq!(bootstrap_result(&read_from(&path, offset).unwrap()), None);

        std::fs::write(&path, format!("{REFUSED}{VERIFIED_MARKER}\n")).unwrap();
        assert_eq!(
            bootstrap_result(&read_from(&path, offset).unwrap()),
            Some(Ok(VERIFIED_MARKER.to_string()))
        );
        std::fs::remove_file(&path).unwrap();
    }
}
