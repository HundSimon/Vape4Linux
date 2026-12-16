//! Item lists (`LimitValue` / `ItemLimitData`): entries are item groups (`swords`, `blocks`),
//! `slotN` (hotbar slot N, 1-based), or an item id or name. The Java's `ItemHelper` alias table
//! was not recovered in full; the groups below cover what the module defaults use.

use mod_api::{ClientHost, Hand, Host, ItemStack};

use super::targets::Me;
use super::value::ListValue;

/// `minecraft:diamond_sword` → `diamond_sword`.
fn path(id: &str) -> &str {
    id.rsplit_once(':').map_or(id, |(_, p)| p)
}

/// Whether the item `id` belongs to the group `group` (lower case). `is_block` answers "places a block".
pub fn in_group(group: &str, id: &str, is_block: bool) -> bool {
    let p = path(id);
    let tool = |suffix: &str| p.ends_with(suffix);
    match group {
        "swords" | "sword" => tool("_sword"),
        "axes" | "axe" => tool("_axe"),
        "pickaxes" | "pickaxe" => tool("_pickaxe"),
        "shovels" | "shovel" => tool("_shovel"),
        "hoes" | "hoe" => tool("_hoe"),
        "tools" => tool("_pickaxe") || tool("_axe") || tool("_shovel") || tool("_hoe") || p == "shears",
        "weapons" => tool("_sword") || tool("_axe") || matches!(p, "mace" | "trident"),
        "bows" | "bow" => matches!(p, "bow" | "crossbow"),
        "rods" | "fishingrods" => p == "fishing_rod",
        "blocks" | "block" => is_block,
        "projectiles" => matches!(p, "snowball" | "egg" | "ender_pearl" | "wind_charge" | "splash_potion" | "lingering_potion"),
        "potions" => p.ends_with("potion"),
        "food" | "foods" => is_food(id),
        _ => false,
    }
}

/// Edible items (there is no host read for an item's food component).
pub fn is_food(id: &str) -> bool {
    let p = id.rsplit_once(':').map_or(id, |(_, p)| p);
    const EXACT: &[&str] = &[
        "apple", "golden_apple", "enchanted_golden_apple", "bread", "carrot", "golden_carrot", "potato", "baked_potato",
        "poisonous_potato", "beetroot", "beetroot_soup", "melon_slice", "sweet_berries", "glow_berries", "cookie",
        "pumpkin_pie", "dried_kelp", "mushroom_stew", "rabbit_stew", "suspicious_stew", "honey_bottle", "milk_bucket",
        "chorus_fruit", "rotten_flesh", "spider_eye", "tropical_fish", "pufferfish", "beef", "porkchop", "mutton",
        "chicken", "rabbit", "cod", "salmon", "cake",
    ];
    EXACT.contains(&p) || p.starts_with("cooked_")
}

/// One entry against a stack (`ItemLimitData.matches` without `:meta`, which 26.x has no use for).
pub fn entry_matches(entry: &str, host: &dyn ClientHost, stack: Option<&ItemStack>, selected_slot: Option<usize>) -> bool {
    let e = entry.trim().to_ascii_lowercase();
    if let Some(n) = e.strip_prefix("slot").and_then(|n| n.parse::<usize>().ok()) {
        if n >= 1 && selected_slot.is_some_and(|s| s + 1 == n) {
            return true;
        }
    }
    let Some(stack) = stack else { return false };
    let h: &dyn Host = host;
    let id = stack.item().id(h);
    let is_block = host.item_block(stack.item()).is_some();
    in_group(&e, &id, is_block) || id.eq_ignore_ascii_case(&e) || path(&id).eq_ignore_ascii_case(&e) || name_matches(&e, path(&id))
}

/// A display name from the Java's lists (`Note Block`, `Monster Spawner`) against an item path.
/// Names are lower case; spaces stand for underscores, and the old names that changed are mapped.
pub fn name_matches(name: &str, path: &str) -> bool {
    let n = name.replace(' ', "_");
    let renamed = match n.as_str() {
        "monster_spawner" => "spawner",
        "enchantment_table" => "enchanting_table",
        "block_of_redstone" => "redstone_block",
        "lapis_lazuli_ore" => "lapis_ore",
        "acacia_wood_stairs" => "acacia_stairs",
        "wooden_pressure_plate" => "oak_pressure_plate",
        "wooden_trapdoor" => "oak_trapdoor",
        "shrub" => "short_grass",
        "carpet" => return path.ends_with("_carpet"),
        "button" => return path.ends_with("_button"),
        "mushroom" => return path.ends_with("_mushroom"),
        "snow" => return path == "snow" || path == "snow_block",
        other => other,
    };
    path == renamed
}

/// `LimitValue.matches` for the held item: an empty list matches everything; otherwise any
/// enabled entry matching the main hand (or the off hand when `include_offhand`).
pub fn held_matches(list: &ListValue, host: &dyn ClientHost, me: &Me, include_offhand: bool) -> bool {
    if list.items.is_empty() {
        return true;
    }
    let h: &dyn Host = host;
    let slot = host.local_player().and_then(|p| p.selected_slot(h));
    let main = me.living.hand_item(h, Hand::Main);
    let off = if include_offhand { me.living.hand_item(h, Hand::Off) } else { None };
    list.items.iter().filter(|i| i.enabled).any(|i| {
        entry_matches(&i.text, host, main.as_ref(), slot) || (off.is_some() && entry_matches(&i.text, host, off.as_ref(), None))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups() {
        assert!(in_group("swords", "minecraft:netherite_sword", false));
        assert!(in_group("pickaxes", "minecraft:wooden_pickaxe", false));
        assert!(!in_group("axes", "minecraft:wooden_pickaxe", false));
        assert!(in_group("blocks", "minecraft:stone", true));
    }
}
