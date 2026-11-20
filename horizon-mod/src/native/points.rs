//! `[[inject]]` listeners, one per row of `horizon-mod.toml`. Each reads the state in `native` and
//! edits the point's record; none takes the registry. Both-sided points also run for a local world's
//! own server: only the client's call is changed.

use mod_api::HostSide;

/// `horizon_client::game::hand::Game<'_>::interaction_range` (return): Reach and HitBoxes.
pub fn reach_range(host: HostSide<'_>, args: &mut mod_points::InteractionRangeArgs<'_>) {
    if !matches!(host, HostSide::Client(_)) {
        return;
    }
    if let Some(range) = args.result.as_mut() {
        *range = super::entity_range(&args.attribute, *range);
    }
}

/// `horizon_client::game::enchant_effects::Game<'_>::stop_sprint_after_extra_knockback` (head):
/// KeepSprint keeps the sprint an attack would stop.
pub fn keep_sprint(host: HostSide<'_>, args: &mut mod_points::StopSprintAfterExtraKnockbackArgs) {
    if matches!(host, HostSide::Client(_)) && super::KEEP_SPRINT.get() {
        args.cancel = true;
    }
}
