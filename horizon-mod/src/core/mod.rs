pub mod actions;
pub mod bind;
pub mod clicks;
pub mod command;
pub mod control;
pub mod inventory;
pub mod items;
pub mod keys;
pub mod local;
pub mod movement;
pub mod notify;
pub mod profile;
pub mod ray;
pub mod registry;
pub mod rng;
pub mod rotation;
pub mod social;
pub mod sounds;
pub mod targets;
pub mod teams;
pub mod track;
pub mod value;
pub mod world;

use mod_api::ClientHost;

use actions::Actions;
use control::Claims;
use notify::Notifications;
use registry::{Cx, Registry};
use rng::Rng;
use social::Social;

pub const MOD_ID: &str = "openvape";

/// Everything the mod keeps between hooks, behind one lock in `lib.rs`.
pub struct State {
    /// `key.attack` and `key.use` held, read each tick and frame.
    pub mapped: [bool; 2],
    pub registry: Registry,
    pub actions: Actions,
    pub notify: Notifications,
    pub claims: Claims,
    pub social: Social,
    pub rng: Rng,
    /// Physical mouse buttons (GLFW 0..7), from `mouse_button_pre`; set mappings do not change it.
    pub mouse: [bool; 8],
    pub positions: track::Positions,
    pub frames: crate::ui::frame::Frames,
    /// The world partial tick of the frame being rendered (`render_frame_pre`).
    pub partial: f32,
    pub profile: String,
    /// The first client tick with a world loads the active profile.
    pub loaded: bool,
    /// Autosave when something changed and this many ms passed.
    pub dirty_since: Option<u64>,
    pub gui: crate::ui::clickgui::ClickGui,
    pub list_anim: crate::ui::hud::ListAnimation,
}

impl State {
    pub fn new() -> Self {
        let mut registry = Registry::default();
        crate::modules::register_all(&mut registry);
        Self {
            mapped: [false; 2],
            registry,
            actions: Actions::default(),
            notify: Notifications::new(),
            claims: Claims::default(),
            social: Social::default(),
            rng: Rng::default(),
            mouse: [false; 8],
            positions: Default::default(),
            frames: Default::default(),
            partial: 1.0,
            profile: "default".into(),
            loaded: false,
            dirty_since: None,
            gui: Default::default(),
            list_anim: Default::default(),
        }
    }

    pub fn read_mapped(&mut self, host: &dyn ClientHost) {
        let down = |k| host.mapping(k).ok().flatten().is_some_and(|m| m.down);
        self.mapped = [down("key.attack"), down("key.use")];
    }

    pub fn cx(&mut self, now: u64) -> (&mut Registry, Cx<'_>) {
        let (mut mouse, partial) = (self.mouse, self.partial);
        // A press the raw mouse hook did not see (a rebound key, an automation tool) still
        // counts while the attack or use mapping is down.
        mouse[0] |= self.mapped[0];
        mouse[1] |= self.mapped[1];
        let State { registry, actions, notify, claims, social, rng, positions, frames, .. } = self;
        (registry, Cx { actions, notify, claims, social, rng, positions, frames, mouse, partial, now })
    }

    pub fn load_profile(&mut self, host: &dyn ClientHost, name: &str) -> Result<(), String> {
        let files = host.data_files();
        let json = profile::load(files, name)?;
        let now = host.millis();
        let (registry, mut cx) = self.cx(now);
        registry.disable_all(host, &mut cx);
        let enable = profile::profile_from_json(registry, &json);
        cx.notify.toggles = false;
        for (slot, on) in registry.slots.iter_mut().zip(enable) {
            if on {
                Registry::set_enabled(slot, true, host, &mut cx);
            }
        }
        cx.notify.toggles = true;
        cx.notify.push("Profile", format!("Loaded {name}"), 0xFF55_FFFF, now, 2000);
        self.profile = name.to_owned();
        profile::set_active_name(files, name);
        Ok(())
    }

    /// Loads the active profile once; a missing one is written from the defaults.
    pub fn first_load(&mut self, host: &dyn ClientHost) {
        if self.loaded {
            return;
        }
        self.loaded = true;
        self.rng = Rng::seeded(host.millis() ^ 0x5EED);
        self.social.load(host.data_files());
        self.frames.load(host.data_files());
        let name = profile::active_name(host.data_files());
        if self.load_profile(host, &name).is_err() {
            self.profile = name.clone();
            let _ = profile::save(host.data_files(), &name, &mut self.registry);
        }
    }

    pub fn save(&mut self, host: &dyn ClientHost) {
        let name = self.profile.clone();
        let _ = profile::save(host.data_files(), &name, &mut self.registry);
        self.social.save(host.data_files());
        self.frames.save(host.data_files());
        self.dirty_since = None;
    }
}
