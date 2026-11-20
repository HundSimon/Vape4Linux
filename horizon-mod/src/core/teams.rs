//! Team colours from TargetFilter, read by the target checks and the visuals that recolour by team.
//! TargetFilter rewrites this every tick while it runs and clears it when it stops.

use std::collections::HashMap;
use std::sync::Mutex;

#[derive(Default)]
pub struct Teams {
    /// "Teams by color" is on.
    pub by_color: bool,
    /// "Recolor visuals" is on.
    pub recolor: bool,
    /// The local player's team colour, when the player list gives one.
    pub mine: Option<u32>,
    /// Listed players' team colours (RGB) by profile name.
    pub colors: HashMap<String, u32>,
}

static TEAMS: Mutex<Option<Teams>> = Mutex::new(None);

pub fn set(teams: Teams) {
    if let Ok(mut t) = TEAMS.lock() {
        *t = Some(teams);
    }
}

/// `AntiBot.isTeammate` (colour half): both players have a team colour and it is the same.
pub fn is_teammate(name: &str) -> bool {
    let Ok(t) = TEAMS.lock() else { return false };
    let Some(t) = t.as_ref() else { return false };
    t.by_color && t.mine.is_some() && t.colors.get(name).copied() == t.mine
}

/// `AntiBot.getEntityTeamColor`: the player's team colour (RGB) while "Recolor visuals" is on.
pub fn visual_color(name: &str) -> Option<u32> {
    let t = TEAMS.lock().ok()?;
    let t = t.as_ref()?;
    if !(t.by_color && t.recolor) {
        return None;
    }
    t.colors.get(name).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn same_colour_is_a_teammate() {
        let colors = HashMap::from([("Me".to_owned(), 1), ("Ally".to_owned(), 1), ("Foe".to_owned(), 2)]);
        set(Teams { by_color: true, recolor: true, mine: Some(1), colors });
        assert!(is_teammate("Ally"));
        assert!(!is_teammate("Foe"));
        assert!(!is_teammate("Nobody"));
        assert_eq!(visual_color("Foe"), Some(2));
        set(Teams::default());
        assert!(!is_teammate("Ally"));
        assert_eq!(visual_color("Foe"), None);
    }
}
