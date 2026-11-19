//! Friends and enemies (`FriendManager`, `EnemyManager`; spec `core.md` section 8), local only.
//! Saved in `social.json`: `{"friends": [{"name_2": b64, "alias_2": b64, "target": bool}],
//! "enemies": [{"name", "alias", "exclusive"}]}` (the Java's entry formats; base64 without prefix).

use mod_api::serde_json::{self, Value as Json, json};
use mod_api::{ConfigFiles, ConfigPath};

use super::value::{base64_decode, base64_encode};

#[derive(Clone, Debug, PartialEq)]
pub struct Friend {
    pub name: String,
    pub alias: String,
    /// Off: still a friend for visuals, but combat modules may target them.
    pub targeted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Enemy {
    pub name: String,
    pub alias: String,
}

pub struct Social {
    pub use_friends: bool,
    pub use_enemies: bool,
    pub friend_color: u32,
    pub enemy_color: u32,
    pub friends: Vec<Friend>,
    pub enemies: Vec<Enemy>,
}

impl Default for Social {
    fn default() -> Self {
        Self {
            use_friends: true,
            use_enemies: true,
            friend_color: 0xFF42_F489,
            enemy_color: 0xFFF4_4242,
            friends: Vec::new(),
            enemies: Vec::new(),
        }
    }
}

const FILE: &str = "social.json";
/// The Java stops reading after this many friends.
const MAX_FRIENDS: usize = 100;

fn b64_str(v: Option<&Json>) -> Option<String> {
    base64_decode(v?.as_str()?).and_then(|b| String::from_utf8(b).ok())
}

impl Social {
    /// Combat modules skip friends that are targeted (`FriendManager.is_friend`).
    pub fn is_friend(&self, name: &str) -> bool {
        self.use_friends && self.friends.iter().any(|f| f.targeted && f.name.eq_ignore_ascii_case(name))
    }

    pub fn is_enemy(&self, name: &str) -> bool {
        self.use_enemies && self.enemies.iter().any(|e| e.name.eq_ignore_ascii_case(name))
    }

    /// Visual colour for a player: friend, then enemy, else none (`resolveEntityColor` without teams).
    pub fn color_for(&self, name: &str) -> Option<u32> {
        if self.is_friend(name) {
            Some(self.friend_color)
        } else if self.is_enemy(name) {
            Some(self.enemy_color)
        } else {
            None
        }
    }

    /// Adds or removes; returns true when the name is a friend afterwards.
    pub fn toggle_friend(&mut self, name: &str) -> bool {
        let before = self.friends.len();
        self.friends.retain(|f| !f.name.eq_ignore_ascii_case(name));
        if self.friends.len() == before {
            self.friends.push(Friend { name: name.to_owned(), alias: String::new(), targeted: true });
            true
        } else {
            false
        }
    }

    pub fn toggle_enemy(&mut self, name: &str) -> bool {
        let before = self.enemies.len();
        self.enemies.retain(|e| !e.name.eq_ignore_ascii_case(name));
        if self.enemies.len() == before {
            self.enemies.push(Enemy { name: name.to_owned(), alias: String::new() });
            true
        } else {
            false
        }
    }

    pub fn to_json(&self) -> Json {
        let friends: Vec<Json> = self
            .friends
            .iter()
            .map(|f| {
                json!({
                    "name_2": base64_encode(f.name.as_bytes()),
                    "alias_2": base64_encode(f.alias.as_bytes()),
                    "target": f.targeted,
                })
            })
            .collect();
        let enemies: Vec<Json> =
            self.enemies.iter().map(|e| json!({ "name": e.name, "alias": e.alias, "exclusive": true })).collect();
        json!({ "friends": friends, "enemies": enemies })
    }

    pub fn load_json(&mut self, j: &Json) {
        if let Some(list) = j.get("friends").and_then(Json::as_array) {
            self.friends = list
                .iter()
                .take(MAX_FRIENDS)
                .filter_map(|e| {
                    let name = b64_str(e.get("name_2")).or_else(|| Some(e.get("name")?.as_str()?.to_owned()))?;
                    let alias = b64_str(e.get("alias_2"))
                        .or_else(|| e.get("alias").and_then(Json::as_str).map(str::to_owned))
                        .unwrap_or_default();
                    let targeted = e.get("target").and_then(Json::as_bool).unwrap_or(true);
                    (!name.is_empty()).then_some(Friend { name, alias, targeted })
                })
                .collect();
        }
        if let Some(list) = j.get("enemies").and_then(Json::as_array) {
            self.enemies = list
                .iter()
                .filter_map(|e| {
                    let name = e.get("name")?.as_str()?.to_owned();
                    let alias = e.get("alias").and_then(Json::as_str).unwrap_or_default().to_owned();
                    (!name.is_empty()).then_some(Enemy { name, alias })
                })
                .collect();
        }
    }

    pub fn load(&mut self, files: &dyn ConfigFiles) {
        let Ok(path) = ConfigPath::new(FILE) else { return };
        if let Some(j) = files.read(&path).ok().and_then(|b| serde_json::from_slice::<Json>(&b).ok()) {
            self.load_json(&j);
        }
    }

    pub fn save(&self, files: &dyn ConfigFiles) {
        let Ok(path) = ConfigPath::new(FILE) else { return };
        if let Ok(text) = serde_json::to_vec_pretty(&self.to_json()) {
            let _ = files.write(&path, &text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_and_queries() {
        let mut s = Social::default();
        assert!(s.toggle_friend("Notch"));
        assert!(s.toggle_enemy("Herobrine"));
        let mut t = Social::default();
        t.load_json(&s.to_json());
        assert!(t.is_friend("notch") && t.is_enemy("HEROBRINE"));
        assert_eq!(t.friends[0].name, "Notch");
        assert!(!t.toggle_friend("NOTCH"));
        assert!(!t.is_friend("Notch"));
    }
}
