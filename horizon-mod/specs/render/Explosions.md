# Explosions

Java: `module/render/Explosions.java`, `module/render/pearl/PearlEspEnderPearlEntityWrapper.java`
Category: render
Wave: 1

## Values

| id | aliases | type | default | range or options | shown when |
| --- | --- | --- | --- | --- | --- |
| `Blast ring` | none | boolean | `true` | "Shows the blast radius where blocks will be broken" | always |

Module name `Explosions`, colour `11534100` = `0x00AFFF14` (RGB 175,255,20). Description "Shows the explosion radius of TNT".

## Behaviour

On `EventRender3D`, for every loaded entity that is an instance of mapped class `qM` (the primed-TNT entity; the wrapper class name "Pearl" is a leftover):

```
partial = event.partial_ticks
pos = lerp(prev_pos, pos, partial)              // render position, camera-relative: pos - camera
dist = distance(player eye? pos, pos)           // player.getDistance(x, y, z)
age = tnt.fuse  (ticks, "getAgeTicks")
pulse_p = ((age % 5) - partial + 1) / 5
pulse = (age / 5) % 2 == 0 ? 1.0 : pulse_p * pulse_p        // integer division: flashes between full alpha and a fade, every 5 ticks
alpha = clamp(int(255 * pulse), 0, 255)
state: blend (src alpha, 1-src alpha), textures off, translate to pos - camera
if Blast ring:
    colour (255, 255, 0, int(alpha * 0.75))                        // note the call passes 0..255 channels as floats
    wireframe sphere radius 4.0, 24 slices, 24 stacks              // block damage radius
colour (255, 0, 0, int(alpha * 0.4))
filled sphere radius 8.0, 32 x 32; normals inside if dist < 8 else outside      // entity damage radius
```
Radii: 4 blocks (blocks broken) and 8 blocks (entity damage). `GluSphere` is the GLU quadric sphere: stacks along Z, `slices` around.
Unusual: the colour is given to the backend as `(255, 255, 0, alpha)` raw numbers (0..255 floats) in the Java; treat as RGBA bytes.

The spheres are drawn with the depth state of the caller (no change made). On 26.x draw as a triangle/line mesh through `WorldDrawContext`; a UV sphere with the same slices/stacks is equivalent.

## Effects on the game

None.

## Horizon mapping

| Vape event or call | Horizon hook or host call | confirmed with `hooks` |
| --- | --- | --- |
| `EventRender3D` | `render_level_stage` + `WorldDrawContext::lines`/`quads` | unconfirmed |
| TNT entity list, positions, fuse | `ClientHost` entity queries | unconfirmed |

## Native route

None.

## Original names

`PearlEspEnderPearlEntityWrapper.getAgeTicks` = `fuse` of the TNT entity (`entityEnderPearl.getFuse`); `MappedClasses.qM` = `EntityTNTPrimed`.
