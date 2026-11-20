# Native route targets

Game functions OpenVape listens at through `[[inject]]` (see `horizon-mod.toml`). Re-read each one at
every pin move: a change in its body is not reported.

| inject id | kind | function | file at the pin | why |
| --- | --- | --- | --- | --- |
| `reach_range` | return | `horizon_client::game::hand::Game<'_>::interaction_range` | `crates/horizon-client/src/game/items/hand.rs` | Reach and HitBoxes raise the entity interaction range the client picks and attacks with. |
| `keep_sprint` | head | `horizon_client::game::enchant_effects::Game<'_>::stop_sprint_after_extra_knockback` | `crates/horizon-client/src/game/...enchant_effects` | KeepSprint cancels the sprint stop after a hit on a player. |

Not used, and why (pin 5ef7734):

- `[[native.mixin]]` on `horizon_client_lib::motion::MotionWorld::controlled_simulation_tick_with_sprint_window`
  (the local player's tick) and on `horizon_client::game::remote::Game::apply_packet` /
  `remote_player_attack`: the patched copies keep their files' `use` lines, which import private items
  (`living_attributes::attribute_error`, `api_values::TryIntoApi`), so they do not compile; `apply_packet`
  also uses a macro the tool calls ambiguous. Velocity, KeepSprint and Fly use `ClientHost::push_player`.
- `mob_hit` (the entity pick) returns an index into the game's private mob list: HitBoxes uses
  `set_targeting` instead.
