//! Freelook (`FreeLookHudModule`, spec `render/hud/FreeLook.md`): the camera turns with the mouse while the
//! player's own view stays put.
//!
//! Hold/Toggle is the bind's mode (`core::bind`), so the module is "on" exactly while freelook is active.
//! Horizon cannot stop the mouse turning the player, so each frame the player's rotation is put back to the
//! original (`Action::Rotate`) and the camera (`camera_pose`) is that rotation plus the mouse offset.

use mod_api::{CameraPoseEvent, CameraType, ClientHost};

use crate::core::actions::Action;
use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ModeValue, NumberValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "Freelook",
    category: Category::Render,
    description: "Freely rotates your perspective",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct FreeLookHudModule {
    activate: ModeValue,
    start: ModeValue,
    custom_sensitivity: BoolValue,
    sensitivity: NumberValue,
    active: bool,
    orig: (f32, f32),
    offset: (f32, f32),
    last_cursor: [f32; 2],
    saved_camera: Option<CameraType>,
}

impl Default for FreeLookHudModule {
    fn default() -> Self {
        Self {
            activate: ModeValue::new("Activate Freelook", "Activate Freelook", &["Hold", "Toggle"], 0),
            start: ModeValue::new("Starting Position", "Starting Position", &["Forward", "Backward"], 0),
            custom_sensitivity: BoolValue::new("Use Custom Sensitivity", "Use Custom Sensitivity", false),
            sensitivity: NumberValue::new("Sensitivity", "Sensitivity", 0.5, 0.001, 1.0, 0.001),
            active: false,
            orig: (0.0, 0.0),
            offset: (0.0, 0.0),
            last_cursor: [0.0; 2],
            saved_camera: None,
        }
    }
}

/// Degrees of camera turn per cursor pixel for the options' sensitivity (vanilla's curve) or a custom one.
pub fn degrees_per_pixel(custom: Option<f64>, option_sensitivity: f32) -> f32 {
    let s = custom.map_or_else(
        || {
            let f = f64::from(option_sensitivity) * 0.6 + 0.2;
            f * f * f * 8.0
        },
        |c| c,
    );
    (s * 0.15) as f32
}

/// The camera's `(yaw, pitch)` for the original rotation and the accumulated offset.
pub fn camera_rotation(orig: (f32, f32), offset: (f32, f32)) -> (f32, f32) {
    (orig.0 + offset.0, (orig.1 + offset.1).clamp(-90.0, 90.0))
}

/// Add a mouse movement to the offset, keeping the camera pitch within +-90.
pub fn apply_delta(orig: (f32, f32), offset: (f32, f32), dx: f32, dy: f32, per_pixel: f32) -> (f32, f32) {
    let yaw = offset.0 + dx * per_pixel;
    let pitch = (orig.1 + offset.1 + dy * per_pixel).clamp(-90.0, 90.0) - orig.1;
    (yaw, pitch)
}

impl Module for FreeLookHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Mode(&mut self.activate),
            ValueRef::Mode(&mut self.start),
            ValueRef::Bool(&mut self.custom_sensitivity),
            ValueRef::Number(&mut self.sensitivity),
        ]
    }

    fn value_visible(&self, id: &str) -> bool {
        id != "Sensitivity" || self.custom_sensitivity.get()
    }

    fn on_disable(&mut self, host: &dyn ClientHost, _: &mut Cx) {
        if let Some(camera) = self.saved_camera.take() {
            host.set_camera_type(camera);
        }
        self.active = false;
    }

    fn frame(&mut self, host: &dyn ClientHost, cx: &mut Cx) {
        let Some(me) = Me::read(host) else { return };
        let cursor = host.cursor();
        if !self.active {
            self.orig = me.rotation;
            let yaw = if self.start.is("Backward") { 180.0 } else { 0.0 };
            self.offset = (yaw, 0.0);
            self.last_cursor = cursor;
            self.saved_camera = Some(host.camera_type());
            host.set_camera_type(CameraType::ThirdPersonBack);
            self.active = true;
            return;
        }
        if host.playing() {
            let custom = self.custom_sensitivity.get().then(|| self.sensitivity.get());
            let per_pixel = degrees_per_pixel(custom, host.input_options().sensitivity);
            self.offset = apply_delta(
                self.orig,
                self.offset,
                cursor[0] - self.last_cursor[0],
                cursor[1] - self.last_cursor[1],
                per_pixel,
            );
        }
        self.last_cursor = cursor;
        // The mouse turned the real view too: put it back.
        cx.actions.push(Action::Rotate { yaw: self.orig.0, pitch: self.orig.1 });
    }

    fn camera_pose(&mut self, _: &dyn ClientHost, event: &mut CameraPoseEvent<'_>) {
        if self.active {
            let (yaw, pitch) = camera_rotation(self.orig, self.offset);
            event.yaw = yaw;
            event.pitch = pitch;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pitch_stays_in_range() {
        let off = apply_delta((80.0, 80.0), (0.0, 0.0), 0.0, 1000.0, 0.15);
        assert_eq!(camera_rotation((80.0, 80.0), off).1, 90.0);
        let off = apply_delta((0.0, 0.0), (0.0, 0.0), 10.0, 0.0, 0.15);
        assert!((camera_rotation((10.0, 0.0), off).0 - 11.5).abs() < 1e-5);
    }

    #[test]
    fn sensitivity() {
        assert!((degrees_per_pixel(Some(0.5), 1.0) - 0.075).abs() < 1e-6);
        // vanilla default 0.5: (0.5 * 0.6 + 0.2)^3 * 8 = 1.0
        assert!((degrees_per_pixel(None, 0.5) - 0.15).abs() < 1e-6);
    }
}
