# Indicators

Java: `module/render/Indicators.java`, `module/render/proj/*.java`
Category: render
Wave: 1 (rendering) with simulation in pure Rust

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Alert Type` | none | mode | `Threat` | `Always`, `Threat`, `Hit Only` (option order Always, Threat, Hit Only; default Threat) | always |
| `Uncommon Projectile Color` | none | colour | (255, 0, 0) | RGBA | always |
| `Show Arrows` | none | boolean | `true` | | always |
| `Show Pearls` | none | boolean | `false` | | always |
| `Show Potions` | none | boolean | `false` | | always |
| `Show Eggs` | none | boolean | `true` | | always |
| `Show Snowballs` | none | boolean | `true` | | always |
| `Show Fireballs` | none | boolean | `true` | | always |
| `Radius Scale` | none | number | 0.15 | 0..1, step 0.05, `#.##` `x` | always |
| `Show Distance` | none | boolean | `false` | "Renders the distance next to the arrow." | always |

Module name `Indicators`, colour `(int)68822152240924204` = `0x00FF862C`. Description "Draws arrows on screen when projectiles are nearby/hitting you."

## Behaviour

Projectile kinds (colour used for the on-screen arrow, collision size `radius x height`; default `0.125 x 0.25`):

| kind | entity | colour | size |
| --- | --- | --- | --- |
| arrow | arrow (`F`) | (255,0,0) | 0.25 x 0.5 |
| potion | thrown potion (`Zf`) | (255,66,249) | default |
| pearl | ender pearl (`Zg`) | (173,12,255) | default |
| egg | egg (`l2`) | (255,238,154) | default |
| snowball | snowball (`YZ`) | (255,255,255) | default |
| fireball | fireball (`qZ`) | (255,0,0) | default |

Indicator item icon: arrow, ender pearl, potion, egg, snowball, else fire charge (fireball). Arrow colour: tracked projectile colour above; `uf` entity (orange (255,109,0)); anything else `Uncommon Projectile Color`.

`EventRender3D`: for each entity decide `track(entity)` and, if tracked, store projected screen position (same method as Arrows). `track`:
```
skip offscreen rendering
if entity is a fireball && Show Fireballs:
    skip if player distance > 1000
    d = simulate_arrow(entity)                   // closest approach to the player; 0 for a direct hit
    return Hit Only ? d == 0 : d != -1
if entity is a thrown projectile (base class lv: arrows, pearls, eggs, ...):
    kind = findProjectileType(entity)            // see below
    if kind: d = simulate_thrown(entity, kind); return Hit Only ? d == 0 : d != -1
false
```
`findProjectileType`: reject if the entity is stuck/in ground (`b$src$Z` = inGround); reject non-fireballs whose x and z equal the previous tick's (not moving); then the first enabled kind whose entity class matches.

Simulation (`simulate_thrown`; `simulate_arrow` is identical except it runs at most 100 steps and uses the arrow's own size, the fireball uses fixed arrow step):
```
pos, motion = entity pos, entity velocity;  closest = 1000
loop:
    box = AABB(pos.x - r, pos.y, pos.z - r, pos.x + r, pos.y + h, pos.z + r)
    start = pos; end = pos + motion
    hit = raytrace_blocks(start, end, include_liquids=false, ignore_no_collision=entity is arrow, ...)
    if hit: end = hit.pos
    for each entity e in box.expand(motion).grow(1): if e is the local player (only the local player is considered):
        eb = e.bounding_box grown 0.3; ehit = eb.intercept(start, end); closer one wins -> hit = ehit(entity=player)
    pos += motion; closest = min(closest, distance(player, pos))
    if hit: pos = hit.pos; if hit has entity: return 0 (hit player) else break
    if pos.y < -128: break
    drag = entity in water ? 0.8 : 0.99;  motion *= drag;  motion.y -= 0.05
return closest         // -1 only if the entity is not a valid projectile
```
(The 1.16.5+ branch only treats `miss` hit types as no hit; use "hit.type != miss".) Gravity 0.05 and drag are applied to arrows and thrown items alike in this module; fireballs are simulated as arrows.

`EventRender2D`: for each stored entity:
```
direct = (Alert Type == Hit Only)
closest = 0; threat = 0
if !direct:
    thrown: closest = simulate_thrown; direct = closest == 0; threat = 5.0
    fireball: closest = simulate_arrow;  direct = closest < 3.0; threat = 12.0
if Alert Type == Threat && closest > threat: skip
same on-screen test, angle, ellipse placement as Arrows (radius = centre * Radius Scale)
fade = (!direct && Alert Type == Threat) ? min(200, int(player.distanceTo(entity) * 2)) : 0
draw: translate (ox + cx, oy + cy); if direct scale 1.5
    item icon rotated (angle - 90) at (-8, -20)
    if Show Distance && fade < 200: text int(dist) + "m" (bold "§l" if direct) scale 0.5, red (255,0,0) if direct else white alpha 255 - fade
    arrow sprite "exo" rotated (angle - 90), scale (0.375, 0.5), at (-16, 0), colour kind colour with alpha 255 - fade
```
Note the Java `return`s from the loop if no item resolves; treat as `continue`.

Open question: Java never uses `Always` differently than a bare tracked list: with `Always`, `track` returns true for any simulated projectile (`d != -1`), no threat filter.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` + `EventRender2D` | project in `gui_layer_draw` with `ClientHost::project` | unconfirmed |
| entity/velocity/ray trace queries | `ClientHost` entity + block raycast | unconfirmed |
| item icon | `DrawContext::item_stack` | unconfirmed |

## Native route

None expected; the block raycast must be exposed (`world.K` = `clip`). Open question: whether `ClientHost` offers a block raycast.

## Original names

`EntityEnderPearl`/`EnderPearlProjectileBridge` = generic thrown projectile wrappers; `MappedClasses.lv` = base projectile (throwable/arrow), `qZ` = fireball, `F` = arrow, `Zg` pearl, `Zf` potion, `l2` egg, `YZ` snowball, `zm` = living entity, `uz`, `z5` = local player class; `collisionProbe` = a dummy player entity used to query nearby entities.
