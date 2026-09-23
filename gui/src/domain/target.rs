//! What counts as an injectable Minecraft JVM.
//!
//! Classification is pure string work over an already lower-cased command
//! line; reading /proc lives in crate::services::discovery.

use std::path::PathBuf;

/// A Java process that looks like a Minecraft client.
#[derive(Clone, Debug)]
pub struct Target {
    pub pid: u32,
    pub exe: PathBuf,
    pub kind: &'static str,
    pub attach_disabled: bool,
}

/// Markers taken verbatim from tools/inject.sh.
const MARKERS: &[&str] = &[
    "net.minecraft.client",
    "knotclient",
    "clientlaunchhandler",
    "forgeclient",
    "neoforgeclient",
    "lunarclient",
    "org.prismlauncher.entrypoint",
    "newlaunch.jar",
    "--gamedir",
    "--assetsdir",
];

/// *minecraft-*client.jar* is a glob in the shell script.
fn matches_minecraft_client_jar(lowercase: &str) -> bool {
    let mut search = lowercase;
    while let Some(index) = search.find("minecraft-") {
        let rest = &search[index + "minecraft-".len()..];
        if rest.contains("client.jar") {
            return true;
        }
        search = rest;
    }
    false
}

/// Whether a lower-cased command line looks like a Minecraft client.
pub fn is_candidate(lowercase: &str) -> bool {
    MARKERS.iter().any(|marker| lowercase.contains(marker))
        || matches_minecraft_client_jar(lowercase)
}

/// Best-effort label for a lower-cased command line.
pub fn classify(lowercase: &str) -> Option<&'static str> {
    if lowercase.contains("lunarclient") {
        Some("Lunar Client")
    } else if lowercase.contains("org.prismlauncher.entrypoint") {
        Some("Prism Launcher")
    } else if lowercase.contains("neoforgeclient") {
        Some("NeoForge")
    } else if lowercase.contains("forgeclient") {
        Some("Forge")
    } else if lowercase.contains("knotclient") {
        Some("Fabric")
    } else if lowercase.contains("clientlaunchhandler") {
        Some("Modded")
    } else if lowercase.contains("net.minecraft.client") {
        Some("Minecraft")
    } else if lowercase.contains("newlaunch.jar") {
        Some("Legacy launcher")
    } else if matches_minecraft_client_jar(lowercase)
        || lowercase.contains("--gamedir")
        || lowercase.contains("--assetsdir")
    {
        // Both the client-jar glob and the launcher directory flags describe a
        // plain Minecraft client, so they share one branch.
        Some("Minecraft")
    } else {
        None
    }
}

/// A JVM started with this flag rules out the Attach strategy.
pub fn attach_disabled(lowercase: &str) -> bool {
    lowercase.contains("-xx:+disableattachmechanism")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_lunar_before_generic_minecraft() {
        assert_eq!(
            classify("lunarclient net.minecraft.client.main.main"),
            Some("Lunar Client")
        );
    }

    #[test]
    fn detects_the_attach_disabled_flag() {
        assert!(attach_disabled("-xx:+disableattachmechanism"));
        assert!(!attach_disabled("-xx:+useperfdata"));
    }

    #[test]
    fn recognises_the_client_jar_glob() {
        assert!(is_candidate("minecraft-mojang-client.jar"));
        assert!(!is_candidate("net.minecraft.server.main"));
    }
}
