//! Writes to the game, queued by modules inside hooks and run by the dispatcher once the registry
//! lock is released, in a hook whose host allows writes.

use mod_api::{ClientHost, MenuClick, ServerboundPlayPacket, Text};

pub enum Action {
    /// Turn the local player's view; the tick's own player sync sends it.
    Rotate { yaw: f32, pitch: f32 },
    /// One click of a vanilla gameplay mapping (`key.attack`, `key.use`, `key.hotbar.3`...).
    Click(&'static str),
    /// Hold or release a vanilla gameplay mapping.
    Hold { key: &'static str, down: bool },
    SelectSlot(u8),
    /// Clicks on the local player's open menu (the inventory menu when no container is open),
    /// as one batch; refused when the menu changed since they were planned.
    MenuClick(Vec<MenuClick>),
    SendPacket(ServerboundPlayPacket),
    CloseScreen,
    /// Open the player inventory screen (Vape presses the inventory key).
    OpenInventory,
    OpenModScreen,
    CloseModScreen,
    /// A line in this client's chat only.
    Chat(String),
    /// A chat message (or `/command`) sent to the server.
    SendChat(String),
    /// Add to the local player's velocity, in blocks a tick (`push_player`, each axis clamped to 4).
    Push([f64; 3]),
    /// Prefer this entity for the crosshair and attacks (`set_targeting`), None for the ray again.
    Target(Option<mod_api::EntityRef>),
    /// Ask `block_render_visibility` again and remesh (XRay toggled or its list changed).
    RefreshRenderVisibility,
}

#[derive(Default)]
pub struct Actions {
    queue: Vec<Action>,
    /// Mappings a module holds down, so they can all be let go of at once.
    held: Vec<&'static str>,
}

impl Actions {
    pub fn push(&mut self, action: Action) {
        if let Action::Hold { key, down } = action {
            self.held.retain(|k| *k != key);
            if down {
                self.held.push(key);
            }
        }
        self.queue.push(action);
    }

    pub fn chat(&mut self, line: impl Into<String>) {
        self.push(Action::Chat(line.into()));
    }

    /// Queue a release of every mapping a module is holding.
    pub fn release_all(&mut self) {
        for key in std::mem::take(&mut self.held) {
            self.queue.push(Action::Hold { key, down: false });
        }
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    pub fn take(&mut self) -> Vec<Action> {
        std::mem::take(&mut self.queue)
    }
}

/// Runs queued actions. Errors are dropped: a refused write (no world, a screen open) is what a
/// player's own press would get too.
pub fn run(host: &mut dyn ClientHost, mod_id: &str, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::Rotate { yaw, pitch } => {
                let _ = host.set_local_rotation(yaw, pitch);
            }
            Action::Click(key) => {
                if key == "key.attack" {
                    super::local::reset_attack();
                }
                let _ = host.click_mapping(key);
            }
            Action::Hold { key, down } => {
                let _ = host.set_mapping_down(key, down);
            }
            Action::SelectSlot(slot) => {
                let _ = host.select_hotbar_slot(slot);
            }
            Action::OpenInventory => {
                let _ = host.open_inventory();
            }
            Action::MenuClick(clicks) => {
                let h: &dyn mod_api::Host = host;
                if let Some(menu) = host.local_player().and_then(|p| p.container_menu(h)) {
                    let _ = menu.click(host, &clicks);
                }
            }
            Action::SendPacket(packet) => {
                let _ = host.send_packet(packet);
            }
            Action::CloseScreen => {
                host.close_screen();
            }
            Action::OpenModScreen => {
                host.mod_screen_open(mod_id);
            }
            Action::CloseModScreen => {
                host.mod_screen_close(mod_id);
            }
            Action::Chat(line) => {
                let _ = host.chat_line(Text::literal(line));
            }
            Action::SendChat(line) => {
                let _ = host.send_chat(&line);
            }
            Action::Push(kick) => {
                if kick.iter().any(|k| *k != 0.0) {
                    host.push_player(kick.map(|k| k as f32));
                }
            }
            Action::Target(entity) => {
                let mut t = host.targeting();
                if t.entity != entity {
                    t.entity = entity;
                    let _ = host.set_targeting(t);
                }
            }
            Action::RefreshRenderVisibility => {
                host.refresh_render_visibility();
            }
        }
    }
}
