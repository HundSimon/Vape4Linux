# SpawnerFinder

Java: `module/render/SpawnerFinder.java` (no sibling package)
Category: render
Wave: 1

Shared helpers: [_shared.md](_shared.md) section 4 (billboard label), section 1 (string list value).

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Scale` | none | number | 1.0 | 0.1..1.5 step 0.1, format `#.#` | always |
| `Show distance` | none | bool | true | | always |
| `Spawner names-whitelist` | none | string list | `Zombie`, `Skeleton`, `Creeper`, `Spider` (all enabled) | display name "Spawners", description "List of Names/Strings"; JSON array in `_shared.md` | always |

Registration order: Scale, Show distance, Spawner names-whitelist.

## Behaviour

Each frame (`EventRender3D`), for every loaded block entity that is a mob spawner:

```
name = spawner.getSpawnerBaseLogic().getEntityName()      // on 26.x: the display entity's localized name, e.g. "Zombie"; "" when the spawner has no display entity
if !whitelist.matches(name, defaultWhenEmpty = true): continue    // empty list shows all; names compare case-insensitively against enabled entries
text  = (Show distance ? "§a[§f" + (int)viewer.distanceTo(blockX, blockY, blockZ) + "§a]§r " : "") + name + " spawner"
dist  = distance from viewer to the block position (block corner coordinates, original RotationUtil.p(player, x, y, z))
anchor = (x + 0.5, y - 1.0 + 0.25 + 0.5, z + 0.5) - cameraPos           // i.e. y - 0.25
draw billboard label: text colour white, background (20,20,20,128), border 0, always auto-scale:
    tagScale = 0.016666668 * max(2.0, dist / 5) * Scale
```
The label layout is `RenderUtil.U`: half-width = `fontWidth/2`, background x `-halfW - 2` .. `halfW + 2`, y `-(fontHeight - 1)` .. `2`, text at `x = -halfW`, `y = -fontHeight + 3`.
A spawner with an empty name is only shown when the whitelist is empty; the label then reads " spawner" with a leading space only if distance is on.
(Unlike NameTags, no `Auto Scale` toggle: always scaled.)

Dropped branches: pre-1.12.2 `getEntityName` read from the logic's name string.

## Effects on the game

Draw only.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` | `render_level_stage`, or project and draw in `gui_layer_draw` | unconfirmed |
| loaded block entities of type spawner, display entity name | host block entity iteration + read of the spawner's spawn data | unconfirmed |
| `project` | `ClientHost::project` | unconfirmed |

## Native route

None expected. The spawner display entity (`BaseSpawner.getOrCreateDisplayEntity`) is created lazily on the client; if the host cannot reach it, read the
entity id from the block entity's NBT (`SpawnData.entity.id`) and translate the registry id to the display name (`entity.minecraft.zombie` -> "Zombie").

## Original names

`MappedClasses.MOB_SPAWNER_TILE_ENTITY` = `SpawnerBlockEntity`; `TileEntityMobSpawner.getSpawnerBaseLogic()` = `BaseSpawner`;
`RenderUtil.U(text, x, y, z, userScale, distance, colour, background, border?, matrixStack)` = billboard label (the `1.4` argument is unused).
