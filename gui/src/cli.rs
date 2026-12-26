//! Headless modes for listing, injecting, and supervising launcher sessions.
//!
//! It drives exactly the same code as the window does, which keeps the two
//! entry points honest and makes the injection path scriptable.

use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus};
use std::sync::mpsc::TryRecvError;
use std::time::{Duration, Instant};

use crate::domain::config::Settings;
use crate::domain::injection::{Artifacts, InjectMode, WORLD_REQUIRED_REASON};
use crate::domain::service::ServiceConfig;
use crate::domain::target::Target;
use crate::services::discovery as targets;
use crate::services::injection as inject;
use crate::services::java;
use crate::services::lunar;
use crate::services::process::{CancelToken, Job, LogBuffer, LogKind, Msg};
use crate::services::service;
use crate::util;

const HELP: &str = "\
OpenVape — native Linux launcher for the Vape 4.21 agent

USAGE:
    openvape                 start the graphical client
    openvape --list          list the Minecraft JVMs this user owns
    openvape --inject <pid>  inject into a PID (add --force for ptrace)
    openvape --wrap [--] COMMAND [ARG...]
                             supervise a launcher-provided game command
    openvape --lunar-attach  allow HotSpot Attach in Lunar Client, then stop
    openvape --lunar-status  report the Lunar Client attach setting

OPTIONS:
    -l, --list        list candidate Minecraft processes
    -i, --inject PID  inject into the given PID
    -f, --force       use the native ptrace injector instead of Attach
    -q, --no-wait     return as soon as the injector exits
        --provision-service [FILE]
                      create the account for the loader-stub access token in
                      the service data file (defaults to the GUI's store)
        --wrap [--] COMMAND [ARG...]
                      start the service, run and inject the game, then clean up
    -h, --help        show this message
";

/// Returns `Some(exit_code)` when the command line was handled headlessly.
pub fn dispatch(args: &[String]) -> Option<i32> {
    if args.is_empty() {
        return None;
    }

    // Prism/Fjord append the original Java command after the configured
    // wrapper. Everything after --wrap therefore belongs to the game, even if
    // it resembles one of OpenVape's own options.
    if args.first().is_some_and(|arg| arg == "--wrap") {
        return Some(wrap_game(wrapper_command(&args[1..])));
    }

    let mut list = false;
    let mut inject_pid: Option<u32> = None;
    let mut force = false;
    let mut wait = true;
    let mut provision: Option<Option<String>> = None;
    let mut lunar_attach = false;
    let mut lunar_status = false;

    let mut index = 0;
    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Some(0);
            }
            "-l" | "--list" => list = true,
            "-f" | "--force" => force = true,
            "-q" | "--no-wait" => wait = false,
            "--lunar-attach" | "--enable-lunar-attach" => lunar_attach = true,
            "--lunar-status" => lunar_status = true,
            "--provision-service" => {
                // The path is optional: default to the store the GUI manages.
                let next = args.get(index + 1).filter(|value| !value.starts_with('-'));
                if next.is_some() {
                    index += 1;
                }
                provision = Some(next.cloned());
            }
            "-i" | "--inject" => {
                index += 1;
                match args.get(index).and_then(|value| value.parse().ok()) {
                    Some(pid) => inject_pid = Some(pid),
                    None => {
                        eprintln!("openvape: --inject needs a numeric PID");
                        return Some(2);
                    }
                }
            }
            other => {
                eprintln!("openvape: unknown argument '{other}'");
                eprint!("{HELP}");
                return Some(2);
            }
        }
        index += 1;
    }

    if lunar_attach || lunar_status {
        return Some(lunar_settings(lunar_attach));
    }
    if let Some(path) = provision {
        let data_file = path
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| util::service_state_dir().join("vape-service.json"));
        return Some(provision_service(&data_file));
    }
    if let Some(pid) = inject_pid {
        return Some(inject(pid, force, wait));
    }
    if list {
        return Some(list_targets());
    }

    eprint!("{HELP}");
    Some(2)
}

fn wrapper_command(args: &[String]) -> &[String] {
    if args.first().is_some_and(|arg| arg == "--") {
        &args[1..]
    } else {
        args
    }
}

struct WrapperService {
    owned: Option<Job>,
}

impl Drop for WrapperService {
    fn drop(&mut self) {
        if let Some(job) = self.owned.as_mut() {
            println!("Stopping the Vape service (pid {})…", job.pid);
            job.terminate();
        }
    }
}

fn start_wrapper_service(log: &LogBuffer, printed: &mut usize) -> Result<WrapperService, String> {
    if service::http_healthy(service::DEFAULT_HTTP_PORT) {
        let deadline = Instant::now() + Duration::from_secs(15);
        while !service::port_open(service::DEFAULT_ZEUS_PORT) {
            if Instant::now() >= deadline {
                return Err(
                    "an external service answers on port 8080, but its Zeus port 8091 is not ready"
                        .to_string(),
                );
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        service::check_bridge_account(service::DEFAULT_HTTP_PORT)
            .map_err(|error| format!("the external Vape service rejected the payload: {error}"))?;
        println!("Reusing the Vape service already listening on ports 8080 and 8091.");
        return Ok(WrapperService { owned: None });
    }

    let root = util::repo_root();
    let jar = util::find_service_jar(root.as_deref()).ok_or_else(|| {
        "the Vape service jar was not found; start OpenVape once to build it".to_string()
    })?;
    let config = Settings::load();
    let java = config
        .java_path
        .as_deref()
        .map(PathBuf::from)
        .and_then(|path| java::probe_java_path(&path))
        .or_else(|| java::discover_java(17, None))
        .ok_or_else(|| "no Java 17+ runtime was found for the Vape service".to_string())?;
    let data_file = util::service_state_dir().join("vape-service.json");
    service::provision_bridge_account(&data_file, log)
        .map_err(|error| format!("could not provision the service account: {error}"))?;

    let service_config = ServiceConfig {
        java_path: java.path,
        jar,
        http_port: service::DEFAULT_HTTP_PORT,
        zeus_port: service::DEFAULT_ZEUS_PORT,
        data_file,
    };
    let mut job = service::launch(&service_config, log)
        .map_err(|error| format!("could not start the Vape service: {error}"))?;
    println!("Starting the Vape service (pid {})…", job.pid);

    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        flush(log, printed);
        if service::http_healthy(service::DEFAULT_HTTP_PORT)
            && service::port_open(service::DEFAULT_ZEUS_PORT)
        {
            if let Err(error) = service::check_bridge_account(service::DEFAULT_HTTP_PORT) {
                job.terminate();
                return Err(format!("the Vape service rejected the payload: {error}"));
            }
            println!("Vape service is ready.");
            return Ok(WrapperService { owned: Some(job) });
        }
        if let Some(done) = job.poll() {
            return Err(format!(
                "the Vape service exited during startup with status {}",
                done.code
                    .map(|code| code.to_string())
                    .unwrap_or_else(|| "?".to_string())
            ));
        }
        if Instant::now() >= deadline {
            job.terminate();
            return Err("the Vape service did not become ready within 30 seconds".to_string());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn spawn_game(command: &[String]) -> Result<Child, String> {
    let Some(program) = command.first() else {
        return Err("--wrap needs the game command supplied by Prism/Fjord".to_string());
    };
    let mut child = Command::new(program);
    child.args(&command[1..]);

    // The game is expected to share the wrapper's lifetime. This also covers
    // SIGKILL and launcher crashes, where userspace signal forwarding cannot.
    #[cfg(target_os = "linux")]
    unsafe {
        use std::os::unix::process::CommandExt;
        child.pre_exec(|| {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM) == -1 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }

    child
        .spawn()
        .map_err(|error| format!("could not start the game command '{program}': {error}"))
}

fn wait_for_wrapped_target(
    game: &mut Child,
    existing: &HashSet<u32>,
) -> Result<Option<Target>, ExitStatus> {
    let deadline = Instant::now() + Duration::from_secs(45);
    loop {
        if let Ok(target) = targets::inspect(game.id(), owner_uid()) {
            return Ok(Some(target));
        }

        let mut new_targets: Vec<Target> = targets::scan(owner_uid())
            .into_iter()
            .filter(|target| !existing.contains(&target.pid))
            .collect();
        if let Some(index) = new_targets
            .iter()
            .position(|target| targets::is_descendant_of(target.pid, game.id()))
        {
            return Ok(Some(new_targets.swap_remove(index)));
        }
        // A short-lived intermediate wrapper may have exited and reparented
        // Java. Selecting a sole new Minecraft JVM remains unambiguous.
        if new_targets.len() == 1 {
            return Ok(new_targets.pop());
        }

        if let Ok(Some(status)) = game.try_wait() {
            return Err(status);
        }
        if Instant::now() >= deadline {
            return Ok(None);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn is_world_ready_log(text: &str) -> bool {
    text.lines().any(|line| {
        line.contains("[Render thread/INFO]: Loaded ") && line.contains(" advancements")
    })
}

/// Minecraft 26.1 and later only accept injection once a world has loaded.
/// Prism/Fjord expose the instance name, which conventionally carries the
/// game version (e.g. "26.3 Fabric").
fn needs_world_gate(instance: &str) -> bool {
    instance
        .split(|c: char| !(c.is_ascii_digit() || c == '.'))
        .filter_map(|token| {
            let mut parts = token.split('.');
            let major: u32 = parts.next()?.parse().ok()?;
            let minor: u32 = parts.next()?.parse().ok()?;
            Some((major, minor))
        })
        .any(|(major, minor)| major > 26 || (major == 26 && minor >= 1))
}

struct WorldReadinessGate {
    path: PathBuf,
    identity: Option<(u64, u64)>,
    offset: u64,
    pending: String,
}

impl WorldReadinessGate {
    fn for_environment() -> Option<Self> {
        let instance = std::env::var("INST_ID")
            .ok()
            .or_else(|| std::env::var("INST_NAME").ok())
            .unwrap_or_default();
        if !needs_world_gate(&instance) {
            return None;
        }
        let game_dir = std::env::var_os("INST_MC_DIR")?;
        Some(Self::new(PathBuf::from(game_dir).join("logs/latest.log")))
    }

    fn new(path: PathBuf) -> Self {
        let (identity, offset) = log_position(&path).unwrap_or((None, 0));
        Self {
            path,
            identity,
            offset,
            pending: String::new(),
        }
    }

    fn poll(&mut self) -> bool {
        let Some((identity, length)) = log_position(&self.path) else {
            return false;
        };
        if identity != self.identity || length < self.offset {
            self.identity = identity;
            self.offset = 0;
            self.pending.clear();
        }

        let Ok(mut file) = File::open(&self.path) else {
            return false;
        };
        if file.seek(SeekFrom::Start(self.offset)).is_err() {
            return false;
        }
        let mut added = String::new();
        if file.read_to_string(&mut added).is_err() {
            return false;
        }
        self.offset += added.len() as u64;
        self.pending.push_str(&added);
        if is_world_ready_log(&self.pending) {
            return true;
        }
        false
    }
}

#[cfg(unix)]
fn log_position(path: &std::path::Path) -> Option<(Option<(u64, u64)>, u64)> {
    use std::os::unix::fs::MetadataExt;
    let metadata = path.metadata().ok()?;
    Some((Some((metadata.dev(), metadata.ino())), metadata.len()))
}

#[cfg(not(unix))]
fn log_position(path: &std::path::Path) -> Option<(Option<(u64, u64)>, u64)> {
    let metadata = path.metadata().ok()?;
    Some((None, metadata.len()))
}

fn wait_for_world_ready(
    game: &mut Child,
    gate: Option<&mut WorldReadinessGate>,
) -> Option<ExitStatus> {
    let gate = gate?;
    println!("Minecraft 26.1+ detected; waiting for a world to finish loading before injection…");

    loop {
        if let Ok(Some(status)) = game.try_wait() {
            return Some(status);
        }
        if gate.poll() {
            println!("Minecraft world is ready.");
            return None;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// How one injection attempt of a wrapper session ended.
enum WrappedInjection {
    Exited(ExitStatus),
    /// The payload refused because no world is open yet.
    NeedsWorld,
    Finished,
}

/// Injects into the wrapped game, trying again while it has no world open.
fn inject_wrapped_target(
    game: &mut Child,
    target: &Target,
    force: bool,
    log: &LogBuffer,
    printed: &mut usize,
) -> Option<ExitStatus> {
    loop {
        match try_inject_wrapped_target(game, target, force, log, printed) {
            WrappedInjection::Exited(status) => return Some(status),
            WrappedInjection::Finished => return None,
            WrappedInjection::NeedsWorld => {}
        }
        // Every elevated attempt would ask for the password again.
        if force && util::ptrace_needs_root(target.pid) {
            eprintln!("openvape: {WORLD_REQUIRED_REASON}");
            return None;
        }
        println!("No world is open yet; trying again in 10 seconds…");
        let retry_at = Instant::now() + Duration::from_secs(10);
        while Instant::now() < retry_at {
            if let Ok(Some(status)) = game.try_wait() {
                return Some(status);
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn try_inject_wrapped_target(
    game: &mut Child,
    target: &Target,
    force: bool,
    log: &LogBuffer,
    printed: &mut usize,
) -> WrappedInjection {
    // `/proc` exposes the Java command line immediately after exec. Give
    // HotSpot a brief moment to install its attach signal machinery, while
    // still noticing a game that exits during startup.
    let attach_at = Instant::now() + Duration::from_secs(2);
    while Instant::now() < attach_at {
        if let Ok(Some(status)) = game.try_wait() {
            return WrappedInjection::Exited(status);
        }
        std::thread::sleep(Duration::from_millis(50));
    }

    let mode = if force {
        InjectMode::Force
    } else {
        InjectMode::Attach
    };
    let Some(artifacts) = inject::find_artifacts(util::repo_root().as_deref()) else {
        eprintln!("openvape: the injection bundle was not found (build/injection)");
        return WrappedInjection::Finished;
    };
    let Some(java) = java::discover_java(17, None) else {
        eprintln!("openvape: no Java 17+ runtime found for the injector");
        return WrappedInjection::Finished;
    };
    let bootstrap_logs = artifacts.log_offsets(target.pid);
    let mut injector = match inject::launch(target, &artifacts, mode, &java, owner_uid(), log) {
        Ok(job) => job,
        Err(error) => {
            flush(log, printed);
            eprintln!("openvape: {error}");
            return WrappedInjection::Finished;
        }
    };

    println!("Injecting into game PID {} ({})…", target.pid, target.kind);
    let deadline = Instant::now() + Duration::from_secs(180);
    loop {
        flush(log, printed);
        if let Ok(Some(status)) = game.try_wait() {
            injector.terminate();
            return WrappedInjection::Exited(status);
        }
        if injector.poll().is_some() {
            break;
        }
        if Instant::now() >= deadline {
            injector.terminate();
            eprintln!("openvape: the injector timed out");
            return WrappedInjection::Finished;
        }
        std::thread::sleep(Duration::from_millis(80));
    }
    std::thread::sleep(Duration::from_millis(120));
    flush(log, printed);
    match inject::interpret(mode, &injector) {
        Ok(message) => println!("{message}"),
        Err(error) => {
            eprintln!("openvape: {error}");
            return WrappedInjection::Finished;
        }
    }

    println!("Waiting for the payload to confirm (up to 95s)…");
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = CancelToken::new();
    inject::watch_bootstrap(bootstrap_logs, tx, cancel.clone());
    let deadline = Instant::now() + Duration::from_secs(100);
    loop {
        if let Ok(Some(status)) = game.try_wait() {
            cancel.cancel();
            return WrappedInjection::Exited(status);
        }
        match rx.try_recv() {
            Ok(Msg::Bootstrap(Ok(_))) => {
                println!("Verified: the agent is active in PID {}.", target.pid);
                return WrappedInjection::Finished;
            }
            Ok(Msg::Bootstrap(Err(reason))) if reason == WORLD_REQUIRED_REASON => {
                return WrappedInjection::NeedsWorld;
            }
            Ok(Msg::Bootstrap(Err(reason))) => {
                eprintln!("openvape: {reason}");
                if let Some(tail) = inject::bootstrap_tail(target.pid, &artifacts, 8) {
                    eprintln!("--- native bootstrap log ---\n{tail}");
                }
                return WrappedInjection::Finished;
            }
            Ok(_) | Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                eprintln!("openvape: the payload verification worker stopped");
                return WrappedInjection::Finished;
            }
        }
        if Instant::now() >= deadline {
            cancel.cancel();
            eprintln!("openvape: no payload confirmation was received");
            return WrappedInjection::Finished;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or_else(|| {
        #[cfg(unix)]
        {
            use std::os::unix::process::ExitStatusExt;
            128 + status.signal().unwrap_or(1)
        }
        #[cfg(not(unix))]
        {
            1
        }
    })
}

fn wrap_game(command: &[String]) -> i32 {
    if command.is_empty() {
        eprintln!("openvape: --wrap needs the game command supplied by Prism/Fjord");
        return 2;
    }

    let log = LogBuffer::new();
    let mut printed = 0usize;
    let service = match start_wrapper_service(&log, &mut printed) {
        Ok(service) => Some(service),
        Err(error) => {
            eprintln!("openvape: {error}");
            eprintln!("openvape: starting the game without automatic injection");
            None
        }
    };
    let service_ready = service.is_some();
    // Capture the old latest.log before Java starts. The 26.1+ readiness gate
    // must only accept bytes written by this launch.
    let mut world_gate = WorldReadinessGate::for_environment();
    let existing: HashSet<u32> = targets::scan(owner_uid())
        .into_iter()
        .map(|target| target.pid)
        .collect();
    let mut game = match spawn_game(command) {
        Ok(game) => game,
        Err(error) => {
            eprintln!("openvape: {error}");
            return 1;
        }
    };
    println!("Game command started (pid {}).", game.id());

    let early_status = if service_ready {
        match wait_for_wrapped_target(&mut game, &existing) {
            Ok(Some(target)) => match wait_for_world_ready(&mut game, world_gate.as_mut()) {
                Some(status) => Some(status),
                None => {
                    let force = Settings::load().force_attach;
                    inject_wrapped_target(&mut game, &target, force, &log, &mut printed)
                }
            },
            Ok(None) => {
                eprintln!("openvape: no new Minecraft JVM appeared within 45 seconds");
                None
            }
            Err(status) => Some(status),
        }
    } else {
        None
    };

    let status = match early_status {
        Some(status) => status,
        None => match game.wait() {
            Ok(status) => status,
            Err(error) => {
                eprintln!("openvape: could not wait for the game: {error}");
                return 1;
            }
        },
    };
    println!("Game exited; cleaning up the OpenVape session.");
    drop(service);
    exit_code(status)
}

/// Repairs the service store so the injected payload can authenticate.
fn provision_service(data_file: &std::path::Path) -> i32 {
    let log = LogBuffer::new();
    match service::provision_bridge_account(data_file, &log) {
        Ok(true) => {
            println!(
                "Provisioned access token \"{}\" in {}",
                service::BRIDGE_TOKEN,
                data_file.display()
            );
            println!("Restart the service for the change to take effect.");
            0
        }
        Ok(false) => {
            println!(
                "{} already has an account for access token \"{}\"",
                data_file.display(),
                service::BRIDGE_TOKEN
            );
            0
        }
        Err(error) => {
            eprintln!("openvape: {error}");
            1
        }
    }
}

fn owner_uid() -> u32 {
    util::target_owner_uid()
}

/// Prints the Lunar Client attach setting and, when asked, repairs it.
///
/// Lunar 3.8 rewrote `launcher.json` without `settings.enableAttach`, so every
/// game launch carries `-XX:+DisableAttachMechanism` and the Attach strategy
/// fails. Unblocking it needs one stored flag and a fresh game launch.
fn lunar_settings(repair: bool) -> i32 {
    let path = lunar::settings_path();
    println!("Lunar Client settings: {}", path.display());

    let current = match lunar::attach_enabled(&path) {
        Ok(current) => current,
        Err(error) => {
            eprintln!("openvape: {error}");
            return 1;
        }
    };
    match current {
        Some(true) => println!("settings.enableAttach: true"),
        Some(false) => println!("settings.enableAttach: false (game starts with attach disabled)"),
        None => println!(
            "settings.enableAttach: missing (game starts with attach disabled; this is the \
             post-migration Lunar 3.8 default)"
        ),
    }
    if lunar::launcher_running() {
        println!(
            "The Lunar Client launcher is running. Quit it completely before injecting so it \
             cannot rewrite the file."
        );
    }

    if !repair {
        if current == Some(true) {
            return 0;
        }
        println!("Run `openvape --lunar-attach` to allow Attach on the next launch.");
        return 0;
    }

    match lunar::enable_attach(&path) {
        Ok(outcome) => {
            println!("{}", outcome.message());
            if outcome.wrote() {
                println!(
                    "Quit the Lunar Client launcher and the game completely, relaunch, then \
                     inject with Attach (or the GUI's default mode)."
                );
                if lunar::launcher_running() {
                    println!(
                        "The launcher was still running while the file was written; its own save \
                         on exit can drop the entry. Re-run `openvape --lunar-status` after quitting \
                         it to confirm, and run `openvape --lunar-attach` again if it is gone."
                    );
                }
            }
            0
        }
        Err(error) => {
            eprintln!("openvape: {error}");
            1
        }
    }
}

fn list_targets() -> i32 {
    let found = targets::scan(owner_uid());
    if found.is_empty() {
        println!("No Minecraft JVM found for uid {}.", owner_uid());
        return 1;
    }
    println!("{:<10} {:<16} {:<9} EXECUTABLE", "PID", "KIND", "ATTACH");
    for target in &found {
        println!(
            "{:<10} {:<16} {:<9} {}",
            target.pid,
            target.kind,
            if target.attach_disabled {
                "disabled"
            } else {
                "ok"
            },
            target.exe.display()
        );
    }
    0
}

fn inject(pid: u32, force: bool, wait: bool) -> i32 {
    let mode = if force {
        InjectMode::Force
    } else {
        InjectMode::Attach
    };

    let target: Target = match targets::inspect(pid, owner_uid()) {
        Ok(target) => target,
        Err(error) => {
            eprintln!("openvape: {error}");
            return 2;
        }
    };
    println!(
        "Target: PID {} ({}) · {}",
        target.pid,
        target.kind,
        target.exe.display()
    );

    let artifacts: Artifacts = match inject::find_artifacts(util::repo_root().as_deref()) {
        Some(artifacts) => artifacts,
        None => {
            eprintln!("openvape: the injection bundle was not found (build/injection)");
            return 2;
        }
    };
    let java = match java::discover_java(17, None) {
        Some(java) => java,
        None => {
            eprintln!("openvape: no Java 17+ runtime found");
            return 2;
        }
    };

    let log = LogBuffer::new();
    let bootstrap_logs = artifacts.log_offsets(target.pid);
    let job = match inject::launch(&target, &artifacts, mode, &java, owner_uid(), &log) {
        Ok(job) => job,
        Err(error) => {
            flush(&log, &mut 0);
            eprintln!("openvape: {error}");
            return 1;
        }
    };

    let mut job = job;
    let mut printed = 0usize;
    let started = Instant::now();
    let _finished = loop {
        flush(&log, &mut printed);
        if let Some(done) = job.poll() {
            break done;
        }
        if started.elapsed() > Duration::from_secs(180) {
            job.terminate();
            eprintln!("openvape: the injector timed out");
            return 1;
        }
        std::thread::sleep(Duration::from_millis(80));
    };
    std::thread::sleep(Duration::from_millis(120));
    flush(&log, &mut printed);

    let outcome = inject::interpret(mode, &job);
    match outcome {
        Ok(message) => println!("{message}"),
        Err(error) => {
            eprintln!("openvape: {error}");
            return 1;
        }
    }

    if !wait {
        return 0;
    }

    println!("Waiting for the payload to confirm (up to 95s)…");
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = CancelToken::new();
    inject::watch_bootstrap(bootstrap_logs, tx, cancel);
    match rx.recv_timeout(Duration::from_secs(100)) {
        Ok(Msg::Bootstrap(Ok(_))) => {
            println!("Verified: the agent is active in PID {}", target.pid);
            0
        }
        Ok(Msg::Bootstrap(Err(reason))) => {
            eprintln!("openvape: {reason}");
            if let Some(tail) = inject::bootstrap_tail(target.pid, &artifacts, 8) {
                eprintln!("--- native bootstrap log ---\n{tail}");
            }
            1
        }
        Ok(_) => {
            eprintln!("openvape: unexpected verification message");
            1
        }
        Err(_) => {
            eprintln!("openvape: no confirmation was received");
            1
        }
    }
}

/// Prints log lines the UI would have shown, so CLI output matches the window.
fn flush(log: &LogBuffer, printed: &mut usize) {
    let lines = log.snapshot();
    if lines.len() <= *printed {
        return;
    }
    for line in &lines[*printed..] {
        let prefix = match line.kind {
            LogKind::Error => "!",
            LogKind::Warn => "!",
            LogKind::Good => "+",
            _ => " ",
        };
        println!("{prefix} [{}] {}", line.tag, line.text);
    }
    *printed = lines.len();
}

#[cfg(test)]
mod tests {
    use super::{exit_code, is_world_ready_log, needs_world_gate, spawn_game, wrapper_command, WorldReadinessGate};
    use std::fs::{self, OpenOptions};
    use std::io::Write;

    #[test]
    fn wrapper_command_accepts_prism_arguments_with_or_without_separator() {
        let direct = vec!["java".to_string(), "-jar".to_string()];
        assert_eq!(wrapper_command(&direct), direct.as_slice());

        let separated = vec!["--".to_string(), "java".to_string(), "-jar".to_string()];
        assert_eq!(wrapper_command(&separated), &separated[1..]);
    }

    #[test]
    fn wrapped_command_preserves_the_game_exit_code() {
        let command = vec![
            "/bin/sh".to_string(),
            "-c".to_string(),
            "exit 23".to_string(),
        ];
        let status = spawn_game(&command).unwrap().wait().unwrap();
        assert_eq!(exit_code(status), 23);
    }

    #[test]
    fn world_gate_applies_from_minecraft_26_1() {
        assert!(needs_world_gate("26.2 Meteor"));
        assert!(needs_world_gate("Fabric-26.3"));
        assert!(needs_world_gate("27.1"));
        assert!(needs_world_gate("NeoForge 26.1.2"));
        assert!(needs_world_gate("26.1"));
        assert!(!needs_world_gate("1.21.11"));
        assert!(!needs_world_gate("FO 1.21.11 NoN"));
        assert!(!needs_world_gate(""));
    }

    #[test]
    fn minecraft_26_2_world_readiness_uses_the_advancement_milestone() {
        assert!(is_world_ready_log(
            "[20:41:27] [Render thread/INFO]: Loaded 480 advancements"
        ));
        assert!(!is_world_ready_log(
            "[20:41:16] [Render thread/INFO]: Overlay is removed!"
        ));
    }

    #[test]
    fn world_gate_ignores_a_previous_sessions_readiness_marker() {
        let path = std::env::temp_dir().join(format!(
            "openvape-world-gate-{}-{}.log",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        fs::write(
            &path,
            "[20:41:27] [Render thread/INFO]: Loaded 480 advancements\n",
        )
        .unwrap();
        let mut gate = WorldReadinessGate::new(path.clone());
        assert!(!gate.poll());

        fs::write(&path, "[21:00:00] [Render thread/INFO]: Starting game\n").unwrap();
        assert!(!gate.poll());
        let mut file = OpenOptions::new().append(true).open(&path).unwrap();
        writeln!(
            file,
            "[21:02:55] [Render thread/INFO]: Loaded 480 advancements"
        )
        .unwrap();
        assert!(gate.poll());
        fs::remove_file(path).unwrap();
    }
}
