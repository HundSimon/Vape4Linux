//! AntiDebuff (`module/render/AntiDebuff.java`; spec `render/AntiDebuff.md`). The Java removes
//! nausea, blindness and slowness from the local player's effect map. Horizon's effect removal is
//! server-side only, so what is possible here is the render-time half of blindness: the fog it
//! closes in is replaced by the normal atmospheric fog. The other three switches are kept for the
//! profile and do nothing yet (see the report).

use mod_api::{ClientHost, FogType, Host, RenderFogEvent};

use crate::core::registry::{Category, Module, ModuleInfo};
use crate::core::targets::Me;
use crate::core::value::{BoolValue, ValueRef};

static INFO: ModuleInfo = ModuleInfo {
    name: "AntiDebuff",
    category: Category::Hidden,
    description: "Removes negative visual potion effects",
    default_key: None,
    // setDefaultVisibility(false)
    visible_by_default: false,
    color: 0xFFFF_FF00,
};

pub struct AntiDebuff {
    nausea: BoolValue,
    blindness: BoolValue,
    slowness: BoolValue,
    effects: BoolValue,
}

impl Default for AntiDebuff {
    fn default() -> Self {
        Self {
            nausea: BoolValue::new("Remove Nausea", "Remove Nausea", true),
            blindness: BoolValue::new("Remove Blindness", "Remove Blindness", true),
            slowness: BoolValue::new("Remove Slowness", "Remove Slowness", true),
            effects: BoolValue::new("Remove Effects", "Remove Effects", false),
        }
    }
}

/// Vanilla's atmospheric environmental fog: it starts behind the camera and ends at the render
/// distance. Blindness pulls both in to a few blocks.
pub fn clear_environment(fog: &mut mod_api::FogData) {
    fog.environmental_start = -8.0;
    fog.environmental_end = fog.render_distance_end.max(fog.environmental_end);
}

impl Module for AntiDebuff {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![
            ValueRef::Bool(&mut self.nausea),
            ValueRef::Bool(&mut self.blindness),
            ValueRef::Bool(&mut self.slowness),
            ValueRef::Bool(&mut self.effects),
        ]
    }

    fn render_fog(&mut self, host: &dyn ClientHost, event: &mut RenderFogEvent<'_>) {
        if !self.blindness.get() || event.fog_type != FogType::Atmospheric {
            return;
        }
        let Some(blindness) = host.effect_key("minecraft:blindness") else { return };
        let Some(me) = Me::read(host) else { return };
        let h: &dyn Host = host;
        if me.living.effect(h, blindness).is_some() {
            clear_environment(event.fog);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blindness_fog_is_replaced() {
        let mut fog = mod_api::FogData {
            color: [0.0; 4],
            environmental_start: 0.0,
            environmental_end: 5.0,
            render_distance_start: 0.0,
            render_distance_end: 192.0,
            sky_end: 192.0,
            cloud_end: 192.0,
        };
        clear_environment(&mut fog);
        assert_eq!((fog.environmental_start, fog.environmental_end), (-8.0, 192.0));
    }
}
