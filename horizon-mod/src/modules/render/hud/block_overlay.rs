//! Block Overlay (`BlockOverlayHudModule`, spec `render/hud/BlockOverlay.md`): a coloured fill and
//! outline on the block under the crosshair.

use mod_api::{ClientHost, CrosshairTarget, RenderLevelStage, WorldDepth, WorldDrawContext, WorldRenderView};

use crate::core::registry::{Category, Cx, Module, ModuleInfo};
use crate::core::value::{ColorValue, ValueRef};
use crate::render::world::{self, Aabb};

static INFO: ModuleInfo = ModuleInfo {
    name: "Block Overlay",
    category: Category::Render,
    description: "Highlights the block you're hovering by the specified color",
    default_key: None,
    visible_by_default: false,
    color: 0,
};

pub struct BlockOverlayHudModule {
    overlay: ColorValue,
    outline: ColorValue,
}

impl Default for BlockOverlayHudModule {
    fn default() -> Self {
        Self {
            // Color(255, 0, 0, 95) and Color(255, 0, 0, 200)
            overlay: ColorValue::new("Overlay Color", "Overlay Color", 0.0, 1.0, 1.0, 95.0 / 255.0),
            outline: ColorValue::new("Outline Color", "Outline Color", 0.0, 1.0, 1.0, 200.0 / 255.0),
        }
    }
}

/// The bounding box of block-local collision boxes (`[x0, y0, z0, x1, y1, z1]`) at `pos`.
pub fn bounds(pos: [i32; 3], boxes: &[[f64; 6]]) -> Option<Aabb> {
    let mut it = boxes.iter();
    let first = it.next()?;
    let mut lo = [first[0], first[1], first[2]];
    let mut hi = [first[3], first[4], first[5]];
    for b in it {
        for i in 0..3 {
            lo[i] = lo[i].min(b[i]);
            hi[i] = hi[i].max(b[i + 3]);
        }
    }
    let p = [f64::from(pos[0]), f64::from(pos[1]), f64::from(pos[2])];
    Some(world::expand(world::offset([lo, hi], p), 0.002))
}

impl Module for BlockOverlayHudModule {
    fn info(&self) -> &'static ModuleInfo {
        &INFO
    }

    fn values(&mut self) -> Vec<ValueRef<'_>> {
        vec![ValueRef::Color(&mut self.overlay), ValueRef::Color(&mut self.outline)]
    }

    fn world(
        &mut self,
        host: &dyn ClientHost,
        stage: RenderLevelStage,
        _view: &WorldRenderView,
        draw: &mut dyn WorldDrawContext,
        cx: &mut Cx,
    ) {
        if stage != RenderLevelStage::AfterLevel {
            return;
        }
        let Some(CrosshairTarget::Block { pos, .. }) = host.crosshair_target() else { return };
        let pos = [pos.x, pos.y, pos.z];
        let Some(aabb) = bounds(pos, &host.block_collision(pos)) else { return };
        let mut quads = Vec::new();
        let mut lines = Vec::new();
        world::box_quads(aabb, self.overlay.argb(cx.now), WorldDepth::Tested, &mut quads);
        world::box_lines(aabb, self.outline.argb(cx.now), 2.0, WorldDepth::Tested, &mut lines);
        world::flush(draw, &lines, &quads);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_union_and_offset() {
        assert!(bounds([0, 0, 0], &[]).is_none());
        let b = bounds([1, 2, 3], &[[0.0, 0.0, 0.0, 1.0, 0.5, 1.0], [0.0, 0.5, 0.0, 0.5, 1.0, 0.5]]).unwrap();
        assert!((b[0][0] - 0.998).abs() < 1e-9);
        assert!((b[1][1] - 3.002).abs() < 1e-9);
    }
}
