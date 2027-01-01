# Making levels

Levels are Blender files in `levels/`. You build one out of ready pieces and your own meshes, say what each
thing is with the **Dreamland** tab, and save. Saving makes the files the game reads, and a game that is
running shows the change by itself.

Everything comes from the flake: `./level` fetches its own Blender and add-ons the first time. Your own
Blender and its settings are not touched.

## From nothing to playing

```sh
./level new my_place          # makes levels/my_place.blend and opens it (--stage for a battle stage)
```

1. **Add pieces.** Drag them from the shelf along the bottom (Asset Browser, library *Dreamland*). They bring
   their collision with them. A piece stays tied to the library: change it there and every level has the new one.
   To change one here alone, select it and press **Unpack piece**.
2. **Add your own meshes.** Model as usual, and use the materials under *Surfaces* (2 m to a picture). Then select
   it and press **Make what is selected**: *Solid* if you bump into it, *Ground* if you walk over it.
3. **Say where to begin.** A new level has a spot called `start`. You face the way it points (+Y).
4. **Light it.** Add a Sun or Lamps, and set the sky, fog and music under *Light and air*.
5. **Press Play.** It saves, exports and starts the game there. Leave the game open: each save updates it.

`./level play my_place` does the same from a terminal, and `./level edit my_place` opens the level again.

## What things can be

| Part | Put it on | What it does |
|---|---|---|
| Solid | cube empty, or a convex mesh | Cannot be walked through. Can be turned any way. *Wall jump*: you can jump off it. *Ledge*: you can hang from its top edge and climb up |
| Ground | mesh | Walked on, seen from above: hills, ramps, stairs. One height for each point, so no caves |
| Spot | empty | A named place. `start` is where you begin |
| Zone | cube empty | Sends its event when you walk in. *Once*: only the first time |
| Exit | cube empty | Leads to a spot in another level |
| Reset | cube empty | Puts you back at a spot: water, a pit |
| Door | mesh, its origin at the hinge | Opens on its event. With no event it opens when you come near. A Solid parented to it goes away while it is open |
| Item | mesh, or an empty with a mesh in it | Turns in the air until taken, then sends its event |
| Ring | empty | A flat round place where a fight breaks out. *Foe* on the same object says against whom |
| Stage | empty at the origin | Makes the level a battle stage: a round floor, and how far out a fighter is lost. *Ledge*: its edge can be grabbed |
| Platform | empty, at the middle of the top | A round platform over a stage, to jump up through. A fight goes along Blender's Y through the middle, so put platforms there: beside that line they are only scenery. *Ledge*: its edge can be grabbed by pushing toward it |
| Air | the scene | Sky, fog, surrounding light and music |

Events are just names. A key is an Item with the event `key`, and its door is a Door that opens on `key`.
The story listens for some too.

## Good to know

- Blender's metres are the game's. You are about 1.8 m tall. 1.2 m is an easy jump.
- Every edge can be hung from until you turn *Ledge* off. One jump and a hang gets you up about 3.5 m, so turn it
  off where that would skip something, on trees, and where the solid is higher than what you see. There has to be
  room to stand on top. The edges of Ground cannot be hung from: put a Solid there.
- Two walls that face each other can be climbed for ever by jumping between them. One wall, or a corner, cannot.
- A mesh shown as wire (**Hide or show**) is collision only. Something hidden from renders is not exported.
- Copy with Alt D rather than Shift D: the copies share one mesh, which is much cheaper.
- Material names matter: `leaf...` sways in the wind, and `ground` is the painted ground, which goes by a colour
  attribute called `mix` (red dirt, green fallen leaves, blue stones, black grass). Meshes called `turf...` throw no shadow.
- `start`, and the spots Exits and Resets lead to, must be free to stand on.
- On a battle stage, a mesh inside a Platform's circle and up to 2.5 m under it fades with it when it hides a fighter.
  Stages also show up in the menu, under Stage.

## Light and air

- Select a sun or lamp to set its colour and strength (W/m² for a sun, W for a lamp). Lamps throw no shadow
  unless you tick *Shadow*. Shadows are dear: one sun and a lamp or two. *Custom Distance* sets a lamp's
  reach in metres. Turn it off to let the game choose by power.
- Click *Ambient* for the light from all sides, or *Backdrop* for the plain sky and the colour fog fades to.
  Both use sRGB, from `0` to `1` per channel. For more light, raise *Brightness*, not the colour.
  *Reflections* sets how strongly the sky lights surfaces and shows in metal. Both strengths are in cd/m² for white.
- *Fog* is how far you can see in metres. Set it to `0` for clear air. *Reset below* is the height in metres
  below which you return to the last spot.
- With ray tracing on, *Ray fill* sets how much ambient light stays when light bounces off surfaces.
  *Ray fill follows sky* uses Plain `0.4`, Storm `0.55` or Day `0.75`. Untick it to adjust from there:
  `0` keeps none, `1` keeps it all. Tick it again to follow the sky.
- **Check** points out bad colours, negative brightness or fog distances, and lamps with no reach.
  If a lamp's temperature pushes a colour channel above `1`, lower the colour and raise the power instead.
  You can still save the Blender file. The game keeps the last export until you fix those values and save again.

## Commands

```
./level new NAME [--stage]    ./level edit NAME     ./level play NAME
./level build [NAME...]       export                ./level list
./level check [NAME...]       look for mistakes the way the game reads it
```

If an export fails, the reason is in `.cache/logs/level-NAME.log`.

## What is here

- `levels/`: `lab` and `outside` are the story. `playground` has one of every part to walk about with, and
  `practice` is a battle stage. `library_*.blend` hold the pieces.
- `assets/levels/`: what the game reads. Made by exporting, never edited.
- `make.sh`: makes the library and those four levels from the scripts in `art/`. They are only starting points, so it
  refuses to overwrite one unless you say `--force`, which **throws away changes made in Blender**.
  After changing a piece in `art/`: `tools/level/make.sh pieces library --force`, then `./level build`.
- `dreamland_level/`: the add-on. `registry.json` and `presets.json`: the parts, written by the game.
