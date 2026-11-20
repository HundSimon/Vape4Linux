//! The module trait, the registry that owns every module, and dispatch.

use mod_api::{
    CameraPoseEvent, ClientAttackTargetEvent, ClientHost, ClientPacketEvent, ClientPacketSendEvent,
    ComputeFovEvent, DrawContext, EntityOutlineEvent, Flow, InteractionKeyMappingTriggeredEvent,
    MouseButtonPreEvent, MovementInputEvent, RenderFogEvent, RenderLevelStage, RenderLivingPreEvent,
    RenderNameTagEvent, WorldDrawContext, WorldRenderView,
};

use super::actions::Actions;
use super::bind::{Bind, BindMode};
use super::control::Claims;
use super::notify::Notifications;
use super::rng::Rng;
use super::social::Social;
use super::value::ValueRef;

/// Vape's categories (`module/Category.java`), in GUI order. `None` holds internal settings modules
/// (the GUI, the text GUI): never toggled, never in the array list, but saved with the profile.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Category {
    Combat,
    Render,
    Utility,
    World,
    Inventory,
    Other,
    /// HUD and game tweaks (`HudModule`): listed in the HUD editor, not in a category frame.
    Hud,
    /// Modules the Java builds only for Minecraft 1.16.5 and older (Chams, XRay, Explosions,
    /// AntiDebuff): kept for profiles and binds, never shown in the GUI.
    Hidden,
    None,
}

impl Category {
    /// The category frames of the click GUI, in the main panel's order. `Other` has a frame only
    /// in the Java's feature-disabled build, so it is left out.
    pub const GUI: [Category; 5] =
        [Category::Combat, Category::Render, Category::Utility, Category::World, Category::Inventory];

    pub fn name(self) -> &'static str {
        match self {
            Category::Combat => "Combat",
            Category::Render => "Render",
            Category::Utility => "Utility",
            Category::World => "World",
            Category::Inventory => "Inventory",
            Category::Other => "Other",
            Category::Hud => "HUD",
            Category::Hidden => "Hidden",
            Category::None => "None",
        }
    }

    pub fn color(self) -> u32 {
        match self {
            Category::Combat => 0xFFD6_1B06,
            Category::Render => 0xFF87_0EA5,
            Category::Utility => 0xFF1B_9144,
            Category::World | Category::Inventory => 0xFF46_4910,
            Category::Other | Category::Hud | Category::Hidden => 0xFFDB_1585,
            Category::None => 0xFFD3_881F,
        }
    }
}

pub struct ModuleInfo {
    /// The name Vape profiles use (`"name"` in the module's JSON object).
    pub name: &'static str,
    pub category: Category,
    pub description: &'static str,
    /// The key bound when a profile says nothing, as an input name (`key.keyboard.r`).
    pub default_key: Option<&'static str>,
    /// Shown in the array list when enabled.
    pub visible_by_default: bool,
    /// The module's array-list colour (the `Mod` constructor's int); 0 keeps it out of the list.
    pub color: u32,
}

/// What a module may use while it handles a hook.
pub struct Cx<'a> {
    pub actions: &'a mut Actions,
    pub notify: &'a mut Notifications,
    /// Rotation, attack and movement claims: see `core::control`.
    pub claims: &'a mut Claims,
    pub social: &'a mut Social,
    pub rng: &'a mut Rng,
    /// Old and current entity positions, for drawing at the frame's partial tick.
    pub positions: &'a super::track::Positions,
    /// HUD frame positions, background and alpha rule: see `ui::frame`.
    pub frames: &'a mut crate::ui::frame::Frames,
    /// Physical mouse buttons (GLFW numbering: 0 left, 1 right, 2 middle).
    pub mouse: [bool; 8],
    /// The world partial tick of the frame being rendered: interpolate entity positions with it.
    pub partial: f32,
    /// The game's clock in ms (`ClientHost::millis`).
    pub now: u64,
}

/// One feature. Every hook method has an empty default, so a module writes only the ones it needs.
/// The host is read-only here: writes go through `cx.actions`.
#[allow(unused_variables)]
pub trait Module: Send {
    fn info(&self) -> &'static ModuleInfo;

    /// Every value, in GUI order.
    fn values(&mut self) -> Vec<ValueRef<'_>> {
        Vec::new()
    }
    /// Whether the value with `id` is shown in the GUI now (Vape's `ConditionalValue`).
    fn value_visible(&self, id: &str) -> bool {
        true
    }
    /// Extra text after the name in the array list (the mode, a CPS range).
    fn suffix(&self) -> Option<String> {
        None
    }
    /// The longer suffix for the array list's "Extended" mode; the short one when absent.
    fn detailed_suffix(&self) -> Option<String> {
        self.suffix()
    }
    /// Settings modules answer these so the HUD and the GUI can read them.
    fn as_text_gui(&self) -> Option<&crate::ui::hud::TextGui> {
        None
    }
    fn as_gui_settings(&self) -> Option<&crate::ui::clickgui::GuiSettings> {
        None
    }

    fn on_enable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}
    /// Asked after each `tick_pre`: true turns the module off (Vape's `setEnabled(false)` from
    /// inside a module, for one-shot modules).
    fn wants_disable(&self) -> bool {
        false
    }
    fn on_disable(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}

    fn tick_pre(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}
    /// Once a rendered frame, before it is drawn (`render_frame_pre`), in a world with no screen
    /// check: clickers and smooth aim run here so their timing is not bound to 20 ticks a second.
    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}
    fn tick_post(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}
    fn level_load(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}
    fn level_unload(&mut self, host: &dyn ClientHost, cx: &mut Cx) {}

    /// The HUD layer, drawn after vanilla's HUD.
    fn hud(&mut self, host: &dyn ClientHost, draw: &mut dyn DrawContext, cx: &mut Cx) {}
    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
    }
    fn entity_outline(&mut self, host: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {}
    fn name_tag(&mut self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {}
    fn render_living_pre(&mut self, host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        Flow::Continue
    }
    fn camera_pose(&mut self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {}
    fn compute_fov(&mut self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {}
    fn render_fog(&mut self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {}
    /// The blur behind a screen (`menu_background`): `None` draws none.
    fn menu_background(&mut self, host: &dyn ClientHost, radius: &mut Option<f32>) {}

    /// Diagnostics for `.debug <module>`.
    fn debug(&self) -> String {
        String::new()
    }

    /// Profile data that is not a value (Search's block list), read from the profile object.
    fn profile_load(&mut self, profile: &mod_api::serde_json::Value) {}
    /// Adds this module's top-level keys to the profile object being saved.
    fn profile_save(&mut self, out: &mut mod_api::serde_json::Map<String, mod_api::serde_json::Value>) {}

    fn movement_input(&mut self, host: &dyn ClientHost, event: &mut MovementInputEvent) {}
    fn mouse_button(&mut self, host: &dyn ClientHost, event: &mut MouseButtonPreEvent, cx: &mut Cx) -> Flow {
        Flow::Continue
    }
    fn interaction(
        &mut self,
        host: &dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
        cx: &mut Cx,
    ) -> Flow {
        Flow::Continue
    }
    fn attack_target(&mut self, host: &dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>, cx: &mut Cx) -> Flow {
        Flow::Continue
    }
    fn packet_send(&mut self, host: &dyn ClientHost, event: &mut ClientPacketSendEvent<'_>, cx: &mut Cx) -> Flow {
        Flow::Continue
    }
    fn packet_receive(&mut self, host: &dyn ClientHost, event: &mut ClientPacketEvent<'_>, cx: &mut Cx) {}
}

pub struct Slot {
    pub module: Box<dyn Module>,
    pub enabled: bool,
    pub bind: Bind,
    /// Shown in the array list.
    pub visible: bool,
    pub favorite: bool,
}

impl Slot {
    pub fn info(&self) -> &'static ModuleInfo {
        self.module.info()
    }
}

#[derive(Default)]
pub struct Registry {
    pub slots: Vec<Slot>,
}

impl Registry {
    pub fn register(&mut self, module: Box<dyn Module>) {
        let info = module.info();
        self.slots.push(Slot {
            bind: Bind::with_default(info.default_key),
            visible: info.visible_by_default,
            favorite: false,
            enabled: false,
            module,
        });
    }

    pub fn find(&mut self, name: &str) -> Option<&mut Slot> {
        let needle = name.replace([' ', '_', '-'], "");
        self.slots.iter_mut().find(|s| s.info().name.replace([' ', '_', '-'], "").eq_ignore_ascii_case(&needle))
    }

    pub fn set_enabled(index: &mut Slot, on: bool, host: &dyn ClientHost, cx: &mut Cx) {
        if index.enabled == on || index.info().category == Category::None {
            return;
        }
        index.enabled = on;
        if on {
            index.module.on_enable(host, cx);
        } else {
            index.module.on_disable(host, cx);
            cx.claims.release_all(index.info().name);
        }
        cx.notify.toggled(index.info().name, on, cx.now);
    }

    pub fn enabled(&mut self) -> impl Iterator<Item = &mut Box<dyn Module>> {
        self.slots.iter_mut().filter(|s| s.enabled).map(|s| &mut s.module)
    }

    /// A key went down or up: toggle or hold the modules bound to it.
    pub fn key(&mut self, key: &str, down: bool, repeat: bool, host: &dyn ClientHost, cx: &mut Cx) {
        if repeat {
            return;
        }
        for slot in &mut self.slots {
            if !slot.bind.keys.iter().any(|k| k == key) {
                continue;
            }
            match slot.bind.mode {
                BindMode::Toggle if down => {
                    let on = !slot.enabled;
                    Self::set_enabled(slot, on, host, cx);
                }
                BindMode::Held => Self::set_enabled(slot, down, host, cx),
                BindMode::Toggle => {}
            }
        }
    }

    pub fn text_gui(&self) -> Option<&crate::ui::hud::TextGui> {
        self.slots.iter().find_map(|s| s.module.as_text_gui())
    }

    pub fn gui_settings(&self) -> Option<&crate::ui::clickgui::GuiSettings> {
        self.slots.iter().find_map(|s| s.module.as_gui_settings())
    }

    /// Turns off the modules that asked to be (`Module::wants_disable`).
    pub fn disable_requested(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        for slot in self.slots.iter_mut().filter(|s| s.enabled && s.module.wants_disable()) {
            Self::set_enabled(slot, false, host, cx);
        }
    }

    pub fn disable_all(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        for slot in &mut self.slots {
            Self::set_enabled(slot, false, host, cx);
        }
    }
}
