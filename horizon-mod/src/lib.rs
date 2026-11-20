//! OpenVape for Horizon. This file only forwards hooks to the registry: modules live in
//! `modules/`, the framework in `core/`. See `CLAUDE.md` and `../docs/horizon-rewrite-guide.md`.

mod core;
pub mod native;
// `[[inject]]` listeners must sit at the crate root.
#[cfg(not(debug_assertions))]
pub use native::points::*;
mod modules;
mod render;
mod ui;

use std::sync::Mutex;

use mod_api::{
    CameraPoseEvent, ClientAttackTargetEvent, ClientChatEvent, ClientHost, ClientLevelLoadEvent,
    ClientLevelUnloadEvent, ClientPacketEvent, ClientPacketSendEvent, ClientTickPostEvent, ClientTickPreEvent,
    ComputeFovEvent, EntityOutlineEvent, Flow, GuiLayer, GuiLayerDrawEvent, GuiLayerPlacement, Hooks,
    InputKeyEvent, InteractionKeyMappingTriggeredEvent, LoopContext, PlaySoundEvent, PlayerStaysOnGroundSurfaceEvent, TickTargetMillisEvent, MenuBackgroundEvent, KeyAction, MouseButtonPreEvent, MovementInputEvent,
    RegisterGuiLayersEvent, Registrar, RegistrationContext, RenderFogEvent, RenderLevelStageEvent, RenderLivingPreEvent,
    RenderFramePreEvent, RenderNameTagEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, ScreenMouseButtonPressedPreEvent,
    ScreenMouseButtonReleasedPreEvent, ScreenMouseDraggedPreEvent, ScreenMouseScrolledPreEvent,
    ScreenRenderPostEvent,
};

use crate::core::registry::Registry;
use crate::core::{MOD_ID, State, actions, command, keys};

const HUD_LAYER: &str = "openvape:hud";
const AUTOSAVE_MS: u64 = 3000;

#[derive(Default)]
pub struct OpenVape {
    state: Mutex<Option<State>>,
}

impl OpenVape {
    fn with<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(guard.get_or_insert_with(State::new))
    }

    /// Runs `f` under the lock, then the actions it queued with the lock released.
    fn with_writes<R>(&self, host: &mut dyn ClientHost, f: impl FnOnce(&mut State, &dyn ClientHost) -> R) -> R {
        let (result, queued) = self.with(|state| {
            let result = f(state, &*host);
            (result, state.actions.take())
        });
        if !queued.is_empty() {
            actions::run(host, MOD_ID, queued);
        }
        result
    }
}

fn any_cancel(flows: impl Iterator<Item = Flow>) -> Flow {
    let mut out = Flow::Continue;
    for f in flows {
        if matches!(f, Flow::Cancel) {
            out = Flow::Cancel;
        }
    }
    out
}

#[mod_api::horizon_mod]
impl Hooks for OpenVape {
    fn register(&self, r: &mut dyn Registrar, _: &RegistrationContext) {
        for tag in modules::world::x_ray::TAGS {
            r.block_part_tag(tag, modules::world::x_ray::XRayPart);
        }
    }

    fn register_gui_layers(&self, _: &RegistrationContext, event: &mut RegisterGuiLayersEvent<'_>) {
        event.layers.push(GuiLayer { id: HUD_LAYER.into(), placement: GuiLayerPlacement::AboveAll });
    }

    fn client_tick_pre(&self, host: &mut dyn ClientHost, _: &mut ClientTickPreEvent) {
        self.with_writes(host, |state, host| {
            if host.local_player().is_none() {
                return;
            }
            state.first_load(host);
            core::local::tick(host);
            state.read_mapped(host);
            let now = host.millis();
            ui::clickgui::tick(state, host);
            let (registry, mut cx) = state.cx(now);
            for m in registry.enabled() {
                m.tick_pre(host, &mut cx);
            }
            registry.disable_requested(host, &mut cx);
            if state.dirty_since.is_some_and(|t| now.saturating_sub(t) > AUTOSAVE_MS) {
                state.save(host);
            }
        });
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _: &mut ClientTickPostEvent) {
        self.with_writes(host, |state, host| {
            if host.local_player().is_none() {
                return;
            }
            state.positions.update(host);
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.tick_post(host, &mut cx);
            }
        });
    }

    fn render_frame_pre(&self, host: &mut dyn ClientHost, event: &mut RenderFramePreEvent) {
        let partial = event.world_partial_tick;
        self.with_writes(host, |state, host| {
            state.partial = partial;
            state.read_mapped(host);
            if !state.loaded || host.local_player().is_none() {
                return;
            }
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.frame(host, &mut cx);
            }
        });
    }

    fn menu_background(&self, host: &dyn ClientHost, event: &mut MenuBackgroundEvent<'_>) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.menu_background(host, &mut *event.radius);
            }
        });
    }

    fn client_level_load(&self, host: &mut dyn ClientHost, _: &mut ClientLevelLoadEvent<'_>) {
        self.with_writes(host, |state, host| {
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.level_load(host, &mut cx);
            }
        });
    }

    fn client_level_unload(&self, host: &mut dyn ClientHost, _: &mut ClientLevelUnloadEvent<'_>) {
        core::local::clear();
        self.with_writes(host, |state, host| {
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.level_unload(host, &mut cx);
            }
            cx.actions.release_all();
            state.positions.clear();
            if state.loaded {
                state.save(host);
            }
        });
    }

    fn input_key(&self, host: &mut dyn ClientHost, event: &mut InputKeyEvent<'_>) {
        let (key, action) = (event.key, event.action);
        self.with_writes(host, |state, host| {
            if !host.playing() {
                return;
            }
            let down = !matches!(action, KeyAction::Release);
            let repeat = matches!(action, KeyAction::Repeat);
            if down && !repeat && ui::clickgui::is_open_key(state, key) {
                ui::clickgui::open(state);
                return;
            }
            let (registry, mut cx) = state.cx(host.millis());
            registry.key(key, down, repeat, host, &mut cx);
            state.dirty_since.get_or_insert(host.millis());
        });
    }

    fn mouse_button_pre(&self, host: &mut dyn ClientHost, event: &mut MouseButtonPreEvent) -> Flow {
        self.with_writes(host, |state, host| {
            if let Some(b) = usize::try_from(event.button).ok().and_then(|b| state.mouse.get_mut(b)) {
                *b = event.pressed;
            }
            if !host.playing() {
                return Flow::Continue;
            }
            if event.button == 0 && event.pressed {
                core::local::reset_attack();
            }
            let now = host.millis();
            let (registry, mut cx) = state.cx(now);
            if let Some(name) = keys::mouse_button_name(event.button) {
                registry.key(name, event.pressed, false, host, &mut cx);
            }
            any_cancel(registry.enabled().map(|m| m.mouse_button(host, event, &mut cx)).collect::<Vec<_>>().into_iter())
        })
    }

    fn gui_layer_draw(&self, host: &dyn ClientHost, event: &mut GuiLayerDrawEvent<'_>) {
        if event.layer != HUD_LAYER {
            return;
        }
        self.with(|state| ui::hud::draw(state, host, &mut *event.draw));
    }

    fn render_level_stage(&self, host: &dyn ClientHost, event: &mut RenderLevelStageEvent<'_>) {
        self.with(|state| {
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.world(host, event.stage, event.view, &mut *event.draw, &mut cx);
            }
        });
    }

    fn entity_outline(&self, host: &dyn ClientHost, event: &mut EntityOutlineEvent<'_>) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.entity_outline(host, event);
            }
        });
    }

    fn render_name_tag(&self, host: &dyn ClientHost, event: &mut RenderNameTagEvent<'_>) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.name_tag(host, event);
            }
        });
    }

    fn play_sound(&self, _: &dyn LoopContext, event: &mut PlaySoundEvent<'_>) {
        if event.starting {
            core::sounds::record(&event.original.identifier, event.original.position);
        }
    }

    fn render_living_pre(&self, host: &dyn ClientHost, event: &mut RenderLivingPreEvent<'_>) -> Flow {
        core::local::record(event.entity);
        self.with(|state| {
            any_cancel(state.registry.enabled().map(|m| m.render_living_pre(host, event)).collect::<Vec<_>>().into_iter())
        })
    }

    fn camera_pose(&self, host: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.camera_pose(host, event);
            }
        });
    }

    fn compute_fov(&self, host: &dyn ClientHost, event: &mut ComputeFovEvent) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.compute_fov(host, event);
            }
        });
    }

    fn tick_target_millis(&self, _: &dyn ClientHost, event: &mut TickTargetMillisEvent) {
        // Timer: the knob is set by its module, so the registry is not taken once a frame.
        let speed = native::TIMER.get();
        if speed > 0.0 && speed != 1.0 {
            event.millis = (f64::from(event.millis) / speed) as f32;
        }
    }

    fn player_stays_on_ground_surface(&self, _: &dyn LoopContext, event: &mut PlayerStaysOnGroundSurfaceEvent) {
        // SafeWalk: no host here, only the knob holding the local player's id.
        if native::safe_walk(event.entity) {
            event.staying = true;
        }
    }

    fn render_fog(&self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.render_fog(host, event);
            }
        });
    }

    fn movement_input(&self, host: &dyn ClientHost, event: &mut MovementInputEvent) {
        self.with(|state| {
            for m in state.registry.enabled() {
                m.movement_input(host, event);
            }
            // WTap and HitFlick force the forward key for a tick (`forward_movement_override`).
            match state.claims.forward.map(|(_, f)| f) {
                Some(core::control::Forward::Release) => {
                    event.forward_key = false;
                    event.forward = event.forward.min(0.0);
                    event.sprint = false;
                }
                Some(core::control::Forward::Press) => {
                    event.forward_key = true;
                    event.forward = 1.0;
                }
                None => {}
            }
        });
    }

    fn client_packet_send(&self, host: &dyn ClientHost, event: &mut ClientPacketSendEvent<'_>) -> Flow {
        // Read-only host: queued actions run on the next client tick.
        self.with(|state| {
            let (registry, mut cx) = state.cx(host.millis());
            any_cancel(registry.enabled().map(|m| m.packet_send(host, event, &mut cx)).collect::<Vec<_>>().into_iter())
        })
    }

    fn client_packet(&self, host: &mut dyn ClientHost, event: &mut ClientPacketEvent<'_>) {
        native::note_packet(&event.packet.id.to_string());
        self.with_writes(host, |state, host| {
            let (registry, mut cx) = state.cx(host.millis());
            for m in registry.enabled() {
                m.packet_receive(host, event, &mut cx);
            }
        });
    }

    fn client_attack_target(&self, host: &mut dyn ClientHost, event: &mut ClientAttackTargetEvent<'_>) -> Flow {
        core::local::reset_attack();
        self.with_writes(host, |state, host| {
            let (registry, mut cx) = state.cx(host.millis());
            any_cancel(registry.enabled().map(|m| m.attack_target(host, event, &mut cx)).collect::<Vec<_>>().into_iter())
        })
    }

    fn interaction_key_mapping_triggered(
        &self,
        host: &mut dyn ClientHost,
        event: &mut InteractionKeyMappingTriggeredEvent,
    ) -> Flow {
        self.with_writes(host, |state, host| {
            let (registry, mut cx) = state.cx(host.millis());
            any_cancel(registry.enabled().map(|m| m.interaction(host, event, &mut cx)).collect::<Vec<_>>().into_iter())
        })
    }

    fn client_chat(&self, host: &mut dyn ClientHost, event: &mut ClientChatEvent<'_>) -> Flow {
        let Some(line) = event.message.strip_prefix(command::PREFIX).map(str::to_owned) else {
            return Flow::Continue;
        };
        self.with_writes(host, |state, host| {
            command::run(state, host, &line);
            state.dirty_since.get_or_insert(host.millis());
        });
        Flow::Cancel
    }

    // The click GUI is the mod's own screen; these feed it input and draw it.
    fn screen_render_post(&self, host: &dyn ClientHost, event: &mut ScreenRenderPostEvent<'_>) {
        if host.mod_screen() != Some(MOD_ID) {
            return;
        }
        self.with(|state| ui::clickgui::draw(state, host, event));
    }

    fn screen_mouse_button_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::mouse_pressed(state, host, event.screen.mouse, event.button))
    }

    fn screen_mouse_button_released_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseButtonReleasedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::mouse_released(state, event.button))
    }

    fn screen_mouse_dragged_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseDraggedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::mouse_dragged(state, event.screen.mouse))
    }

    fn screen_mouse_scrolled_pre(&self, host: &dyn ClientHost, event: &mut ScreenMouseScrolledPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::mouse_scrolled(state, event.screen.mouse, event.scroll[1]))
    }

    fn screen_key_pressed_pre(&self, host: &dyn ClientHost, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::key_pressed(state, host, event.key))
    }

    fn screen_char_typed_pre(&self, host: &dyn ClientHost, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some(MOD_ID) {
            return Flow::Continue;
        }
        self.with(|state| ui::clickgui::char_typed(state, event.c))
    }
}

#[allow(dead_code)]
fn _registry_is_send(r: Registry) -> impl Send {
    r
}

