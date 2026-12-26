# Dreamland

3D fighter in Rust and Bevy. Before any story, character or level work, read `story/dreamland.typ` and `story/storyboard.typ`.

## Story

- `story/dreamland.typ` is the author's living novel and the canon. When they give new text, add it where it belongs, verbatim. Keep their wording, bracketed notes and `//` comments. Escape Typst markup (`#`, `$`, `*`, `_`, `@`, `<`) if the text has any. Suggest fixes in chat, never silently.
- `story/storyboard.typ` is how the game adapts the novel. Keep it in step with what the game does. The game's past is the novel's start, and the player finds it out: show traces, never explain early.
- `story/i-am-synthetic/` is the original design. Don't edit it.
- Don't invent lore or dialogue. If the game needs an undecided fact, ask or leave it open.
- Build both PDFs with `./dev nix build .#story`.

## Models

- Python scripts in `art/` are the source; `assets/models/*.glb` is output. Never edit a `.glb`.
- Rebuild with `art/build.sh`. It also renders `art/previews/`. Characters and the floating stage go to `assets/models/`, pieces for levels to `.cache/pieces/`.
- `art/nature.py` has the ground, bark and leaf pictures, the plants, and the weathering on concrete and wood. `outside.py` keeps its finished bakes in `.cache/bakes`, so changing plants is quick. For a draft: `BAKE_SAMPLES=4 BAKE_SCALE=.5`.
- `art/ground.py` paints the ground layers (`assets/ground/`), `art/kit.py` the wall and rock pieces for levels, `nature.Timber` cuts boards from one sheet of wood. `art/lab.py` has the wall bays.
- A plant's tint alpha says how loose a point is, and the vertex shader bends it by that in the wind and around feet.
- `skirt_*` and `hair_*` bones are cloth and hair. `characters.py` adds them, `soft.rs` swings them. They are only for show.
- Retro mode has its own plain plants. A mesh's simpler shape for it hangs on the mesh as `plain`, and the level exporter uses that. 0 leaves the mesh out.
- Metres. Characters stand at the origin facing Blender +Y, which is Bevy's forward (-Z).

## Levels

- Levels are Blender files in `levels/`, made with `./level` (`new`, `edit`, `build`, `check`, `play`). The guide is `tools/level/README.md`. `assets/levels/*.glb` and `retro/` are exports: never edit them.
- What a level is made of are Rust components, put on objects with Skein: `crates/engine/src/level/part.rs`, and the game's own in `crates/game/src/part.rs`. After changing them run `./dev cargo run -- --registry tools/level`, so Blender knows them.
- `--level NAME` plays any level by itself, or fights on it if it has a `Stage`. It is read again when it is exported. `--check-levels` finds mistakes, and the tests check every level too. `--shoot DIR level NAME 60,240` takes pictures of one.
- When a part gets a new field, levels made before get its default when they are opened or exported (`parts.complete` in the add-on), so choose one that suits them.
- Edges can be hung from unless their `Solid`, `Platform` or `Stage` has `ledge` off. In `outside` that is the crate under the key, which is there to teach the second jump, and the walls around it all.
- The story's places are `levels/lab.blend` and `levels/outside.blend`. `story.rs` finds things in them by the names of their spots, and opens doors by saying what they wait for (`machine`, `lab`, `house`).
- Never give a level a story of its own: `playground` and `practice` are examples, not places in Dreamland.

## Art direction

Realistic proportions and a serious tone, with slight toon shading like modern stylised games. Not cartoonish. The original drawings define who the characters are and what they wear, not their proportions.

## Code

- `crates/engine` is what any game could use, on Bevy: levels (`level/`), showing them (`place.rs`), the look (`toon`, `retro`, `sky`, `mips`) and effects in one mesh (`fx/`). It must not know the fight or the story.
- `crates/fight` is the whole fight: 60 Hz, deterministic, no Bevy. What it is fought on is data too (`stage.rs`): a radius, platforms, and how far away you are out. Character numbers are in `data.rs`. Frame data, skeletons, hitboxes and hurtboxes are in `crates/fight/data/*.ron`, one file for each fighter, built into the program. Raise `replay::RULES` when a change would make old replays play out differently.
- As in Melee, hitboxes and hurtboxes are spherocylinders that ride on bones. Hitboxes are swept from the last frame and never stretch. Hurtboxes stretch with their bone. So the pose is part of the fight: `pose.rs` says where hands and feet go, `skeleton.rs` bends the bones, `body.rs` keeps them from frame to frame, all in the fight crate. Changing a pose changes what hits. If a model's skeleton changes, change `bones` in its `.ron`.
- A fighter meets the stage with a diamond (`ecb.rs`), as in Melee: its bottom follows the feet. Unlike Melee's it has no memory: it depends only on the action and its frame, so a ledgedash works the same however the ledge was grabbed. Keep it that way; tests compare whole ledgedashes after different grabs. The main floor is grabbed by itself, platforms only by pushing toward them.
- Use `num::Trig` for sines and powers in the fight crate, never `f32::sin`: replays must agree on every machine.
- `--boxes`, or F3 in the game, draws what the fight sees: also the diamonds and the ledges, in green. `cargo run --release -p dreamland-fight --example balance` plays bots against each other in a few seconds: run it after changing frame data, stats or `bot.rs`. Even levels should lose about as many stocks as each other. It also prints how many swings hit, and how much of a match is dull: over 5 s since anybody was touched.
- Movement follows Melee in feel, not to the letter. Everyone is a fastfaller: no floaty jumps, and anyone can be comboed. After changing gravity, jumps, launches or frame data, run `cargo run --release -p dreamland-fight --example combos`: it searches for follow-ups and prints air times.
- Combos follow Melee and Ultimate: throws down and up, up air, neutral air, jabs, tilts and dash attacks lead on, smashes and forward throws finish. In the `.ron`, `stun` adds hitstun without distance, `after_hit` is an earlier end for a move that landed, and `drag` carries whoever is caught along to the next hit of the same move. Moves wear out when repeated (Melee's table of nine), and grabs catch people in hitstun, but not again right after a throw.
- `combos` prints what the third's moves lead to on each opponent (the first word of a row is who gets hit), `combos robot` the robot's, and `strings` adds whole strings. It assumes the best stick for whoever is being hit, so a `*` is a true combo. In `balance`, watch "up to": much over 12 hits means some move loops into itself.
- Being hit, the stick does four things. A flick during the freeze pushes the body (smash DI, `PUSHES`: two count for each hit). Held at the end of the freeze it adds half a push outside that limit (ASDI). It bends the launch by up to 18 degrees (DI). And two clean pushes on one hit of a `drag` move slip out of it (`Cue::Slip`), which only works for someone who saw it coming: a first flick just before the hit counts, mashing wears off. Tests pin all of this down.
- Nothing in `World::step` may depend on who is fighter 0. Work both sides out first, then apply. A test trades hits, and the mirror match should come out even.
- Energy: fists, feet and throws earn it, everything electric and flying spends it and never earns. A new `electric: true` hit needs an `energy` cost. Only specials can black him out, never being hit.
- The flyer borrows moves from the robot, which borrows some from itself (`same` in the `.ron`), so a change to the robot changes both. The flying robot tires (`Flight::time`, `rest`): then it lands and fights on foot with the walking robot's moves. `Flight::ceiling` keeps it in reach of a double jump, which a test checks.
- `controls.rs` turns keys, the mouse and sticks into an `Input`. A controller gives any angle and strength (a round dead zone, not Bevy's on each axis). The direction keys turn a little with the fight, so that one always points straight at the opponent (`target`): the camera leaves them up to 22 degrees off, and bots held to what keys can do lost far more often for it. There are two keyboards. With a mouse (the default), the direction keys say whether there is a direction, and the mouse says which, for attacks, specials, grabs and the rise (`aimed`), never for moving. A smash with `button::AIM` always goes there. Keyboard only can veer (`veer`): the way you go, turned 22.5 degrees to its own left or right, at full strength, which makes sixteen even directions. MX and MY as on box controllers were tried there: made for a flat game, they turn the other way in every other quarter. Walk holds back in both. Keep full strength on diagonals: runs, dodges and DI need it.
- What each key and button does is in `binds.rs` (`Act`): two sets for the keyboard, with mouse and keyboard only (WASD, and the right hand after the B0XX), and two for the controller, standard and GameCube (jump on Z). Each is changed and kept by itself. The controls page is `pads.rs`. A new `Act` needs a name, a short name, a colour and a key in every set that uses it (`Binds::acts`). Text for the player never names a key: write `{Attack}` and `Binds::fill` puts in theirs. Of two opposite direction keys the later one counts.
- `store.rs` keeps small files (controls, lessons done, replays), or uses the browser's store on the web page.
- Training: `lessons.rs` is what is taught, without Bevy, and `training.rs` shows it. As in Street Fighter, a lesson is first played for you, then it is your turn, and a step is a short name and a row of symbols (`symbols`), never a sentence. Every step has `done`, which knows when it was done, and `show`, which presses the keys for it. Tests play every lesson with `show`, so after changing how something feels, run them: a lesson that cannot be finished any more fails. A new mechanic should get a lesson. Lessons differ a little between the two keyboards (`all`), and the tests play both.
- A grab in the air (`World::grabs`) only catches somebody who is in the air too. Both hang there for `HANG` ticks, and the stick picks the throw: any way along the ground, up, or down. Down always knocks them flat, for a tech chase, and is what happens if nothing is picked.
- The web page (`web/`) has the fight and training, no story or levels: `./dev nix develop .#web -c web/build.sh` makes `target/page`. `.github/workflows/page.yml` publishes it with every push to main. It is built twice, for WebGPU (feature `webgpu`; Vulkan, Direct3D 12 or Metal underneath) and for WebGL 2, and the page picks; `?webgl` or `?webgpu` decides by hand. WebGL has one directional light with one shadow cascade and no compute shaders (`engine::WEBGL`), so there `sky.rs` works out the light of the sky on the CPU, the other lights with it. It halves the pictures of its own copies of the models. The page has one thread, so nothing may wait for another, and files cannot be read with `std::fs`. `wasm-bindgen` is pinned in `crates/game/Cargo.toml`, and `flake.nix` has to have the same version.
- `crates/game` is Dreamland: it shows the fight and tells the story. There are no animation clips.
- Run things through `./dev` (`./dev cargo run --release`, `./dev cargo test -p dreamland-fight`, `./dev nix flake check`).
- Look at changes without opening a window: `./dev cargo run -- --shoot DIR play 200,900`, or `moves robot`, `menu`, or `story 1500,4000`, which plays the opening by itself.
- `gait` or `gait robot` shoots walking, running and stopping from the side, `tour 150,560` a scripted run through every way of moving, `sky 150,660` the electric rise and the attacks out of flight. `--fps` prints frame times in a normal window.
- `ledge 150,410` shoots hanging, a ledgedash and climbing a platform.
- `hits` shoots the frames around each hit, and `film A,B` every other tick, for a video. `film A,B flyer seed=946` is another match: each seed plays out its own way (`robot`, `flyer` or `third` to fight).
- `training 21,30` shoots lessons being shown: ten times the lesson, plus the step. `training 11 alone` is for the keyboard only.
- Textures get their mips and are packed for the GPU (BC5, BC7) in the background when a level loads (`mips.rs`), and a new place is drawn once whole before it is shown (`Unseen` in `place.rs`), so nothing pops in.
- The binary needs `./dev` too, or it finds no GPU. Blender must run without it.
- The game's `fx/` is every effect, in the engine's two batched meshes, drawn from one sheet made in code. The engine's `sky.rs` is the sky and the light it throws, and picks the colour grade for the place (`view::grade`). `art/stage.py` makes the stage and the rocks that float around it.
- Retro mode (`retro.rs`, `retro_*.wesl`, `video.wesl`) draws the game as a GameCube might have: `--retro`, or Look in the menu. It works with `--shoot` too. Its models in `assets/models/retro/` are made from the finished ones by `art/retro.py`, so rebuild them after changing a model. Its lamps are worked out from the level's lights (`lamps` in `place.rs`), except for the floating stage, where they are placed by eye (`arena.rs`).
- `assets/sounds/` is output of `art/sound/make.py`: `./dev nix develop .#sound -c python art/sound/make.py [names]`.
- `music.rs` picks the music and the air of each place. The fight theme, lab and jungle loops are output of `art/sound/music.py`. A level names its own music in its Air. The menu song is Luis Kim's: don't touch the file, and keep the credit. Its lossless original is `art/sound/main-menu.flac`.
- Every `--shoot` run writes `sounds.txt`. `art/sound/mixdown.py DIR OUT.wav` turns it into what you would have heard and reports loudness and distortion. Use it to give videos sound.
- `story.rs` is the opening, beat by beat. In the lessons the robot is a puppet: `drill` attacks, `aside` keeps it out of the shot. The engine's `level/walk.rs` is walking outside fights, `roam.rs` is a level by itself.
