//! Every module, registered in Vape's order (`manager/ModManager.java`): the array list's Length
//! sort keeps that order on ties, and the GUI lists modules in it. Module tasks only add
//! `pub mod <module>;` to their category's `mod.rs`; the register line here is added at merge.
//! Commented lines are Java modules not ported yet, kept to show where they go.

pub mod combat;
pub mod inventory;
pub mod other;
pub mod render;
pub mod utility;
pub mod world;

use crate::core::registry::{Module, Registry};

pub fn register_all(registry: &mut Registry) {
    let mut r = |m: Box<dyn Module>| registry.register(m);
    use render::hud;
    // ClientSettings is the "GUI" settings module.
    r(Box::new(crate::ui::clickgui::GuiSettings::default()));
    r(Box::new(combat::left_clicker::LeftClicker::default()));
    r(Box::new(combat::right_clicker::RightClicker::default()));
    r(Box::new(utility::velocity::Velocity::default()));
    r(Box::new(combat::jump_reset::JumpReset::default()));
    r(Box::new(combat::reach::Reach::default()));
    r(Box::new(inventory::throwpot::Throwpot::default()));
    r(Box::new(inventory::refill::Refill::default()));
    r(Box::new(render::tracers::Tracers::default()));
    r(Box::new(render::name_tags::NameTags::default()));
    r(Box::new(render::search::Search::default()));
    r(Box::new(render::esp::Esp::default()));
    r(Box::new(world::chest_steal::ChestSteal::default()));
    r(Box::new(other::keep_sprint::KeepSprint::default()));
    r(Box::new(world::fast_place::FastPlace::default()));
    r(Box::new(other::hit_boxes::HitBoxes::default()));
    r(Box::new(render::spawner_finder::SpawnerFinder::default()));
    r(Box::new(render::storage_esp::StorageEsp::default()));
    r(Box::new(render::fullbright::Fullbright::default()));
    r(Box::new(combat::w_tap::WTap::default()));
    r(Box::new(inventory::auto_armor::AutoArmor::default()));
    r(Box::new(inventory::inv_cleaner::InvCleaner::default()));
    r(Box::new(inventory::throw_debuff::ThrowDebuff::default()));
    r(Box::new(world::auto_tool::AutoTool::default()));
    r(Box::new(combat::aim_assist::AimAssist::default()));
    r(Box::new(render::trajectories::Trajectories::default()));
    r(Box::new(render::anti_debuff::AntiDebuff::default()));
    r(Box::new(world::safe_walk::SafeWalk::default()));
    r(Box::new(render::projectiles::Projectiles::default()));
    r(Box::new(other::fly::Fly::default()));
    r(Box::new(other::killaura::Killaura::default()));
    r(Box::new(render::arrows::Arrows::default()));
    r(Box::new(utility::auto_pearl::AutoPearl::default()));
    r(Box::new(world::anti_afk::AntiAfk::default()));
    r(Box::new(inventory::armor_switch::ArmorSwitch::default()));
    r(Box::new(render::item_esp::ItemEsp::default()));
    r(Box::new(world::mlg::Mlg::default()));
    r(Box::new(utility::auto_heal::AutoHeal::default()));
    r(Box::new(utility::scaffold::Scaffold::default()));
    r(Box::new(render::prop_hunt::PropHunt::default()));
    r(Box::new(world::parkour::Parkour::default()));
    r(Box::new(world::murder_finder::MurderFinder::default()));
    r(Box::new(render::indicators::Indicators::default()));
    r(Box::new(combat::sprint::Sprint::default()));
    r(Box::new(render::health::Health::default()));
    r(Box::new(combat::hit_select::HitSelect::default()));
    r(Box::new(combat::block_hit::BlockHitMod::default()));
    r(Box::new(combat::silent_aura::SilentAura::default()));
    r(Box::new(combat::hit_flick::HitFlick::default()));
    r(Box::new(combat::no_item_release::NoItemRelease::default()));
    r(Box::new(other::timer::Timer::default()));
    r(Box::new(render::bed_plates::BedPlates::default()));
    r(Box::new(render::explosions::Explosions::default()));
    r(Box::new(render::chams::Chams::default()));
    r(Box::new(world::x_ray::XRay::default()));
    r(Box::new(render::freecam::Freecam::default()));
    r(Box::new(world::auto_fish::AutoFish::default()));
    r(Box::new(utility::target_filter::TargetFilter::default()));
    r(Box::new(combat::triggerbot::Triggerbot::default()));
    r(Box::new(combat::hit_swap::HitSwap::default()));
    r(Box::new(combat::auto_mace::AutoMace::default()));
    r(Box::new(utility::auto_anchor::AutoAnchor::default()));
    r(Box::new(utility::wind_charge::WindCharge::default()));
    r(Box::new(combat::crystal_aura::CrystalAura::default()));
    r(Box::new(inventory::auto_totem::AutoTotem::default()));
    r(Box::new(combat::shield_breaker::ShieldBreaker::default()));
    r(Box::new(utility::pearl_catch::PearlCatch::default()));
    r(Box::new(crate::ui::hud::TextGui::default()));
    r(Box::new(hud::free_look::FreeLookHudModule::default()));
    r(Box::new(hud::no_click_delay::NoClickDelayHudModule::default()));
    r(Box::new(hud::keystrokes::KeystrokesHud::default()));
    r(Box::new(hud::clock::ClockHud::default()));
    r(Box::new(hud::potion_effects::PotionEffectsHud::default()));
    r(Box::new(hud::blockhit_animation::BlockhitAnimationHudModule::default()));
    r(Box::new(hud::no_hurt_delay::NoHurtDelayHudModule::default()));
    r(Box::new(hud::armor_status::ArmorStatusHud::default()));
    r(Box::new(hud::compass::CompassHud::default()));
    r(Box::new(hud::weather_changer::WeatherChangerHudModule::default()));
    r(Box::new(hud::no_hurt_camera::NoHurtCameraHudModule::default()));
    r(Box::new(hud::time_changer::TimeChangerHudModule::default()));
    r(Box::new(hud::coordinates::CoordinatesHud::default()));
    r(Box::new(hud::fps_display::FpsDisplayHud::default()));
    r(Box::new(hud::reach_display::ReachDisplayHud::default()));
    r(Box::new(hud::no_fog::NoFogHudModule::default()));
    r(Box::new(hud::block_overlay::BlockOverlayHudModule::default()));
    r(Box::new(hud::block_render_color_override::BlockRenderColorOverrideHudModule::default()));
    r(Box::new(hud::scoreboard::ScoreboardHud::default()));
    r(Box::new(hud::inventory_blur::InventoryBlurHudModule::default()));
    // Not in ModManager's list.
    r(Box::new(hud::cooldown::CooldownHud::default()));
    r(Box::new(hud::toggle_sprint::HudModuleVisibilityEntry::default()));
}
