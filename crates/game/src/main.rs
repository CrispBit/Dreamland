// No black window with text behind the game on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
mod arena;
mod binds;
mod boxes;
mod camera;
mod controls;
mod fx;
mod handler;
mod hud;
mod lessons;
mod menu;
mod music;
mod online;
mod pace;
mod pads;
mod part;
mod pause;
mod rig;
mod roam;
mod save;
mod select;
mod shoot;
mod soft;
mod sound;
mod store;
mod story;
mod training;
mod walk;

use bevy::prelude::*;
use dreamland_engine::EnginePlugin;
use dreamland_engine::place::{Place, Places};
use dreamland_engine::view::Retro;
use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::{Arena, Event, Input, Kind, Replay, World as Fight};
use select::Device;

#[derive(States, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum Screen {
    #[default]
    Menu,
    Fight,
    Story,
    /// Walking about in a level by itself.
    Roam,
}

/// Who controls each fighter. `None` is the player.
#[derive(Resource)]
pub struct Match {
    pub fight: Fight,
    pub bots: [Option<Bot>; 2],
    /// What each plays with, when there are two players.
    pub seats: Option<[Device; 2]>,
    pub replay: Replay,
    pub paused: bool,
    /// Moves the first fighter by script, for films.
    pub lead: Option<Input>,
    /// Moves the opponent instead of its bot, for the lessons.
    pub puppet: Option<Input>,
    /// Slow motion, to see how something is done.
    pub slow: bool,
    /// Ignore the player for now.
    pub hold: bool,
    /// No gloves yet.
    pub bare: bool,
    /// People who are there but not fighting.
    pub extra: Vec<rig::Actor>,
    /// Whether to keep a replay.
    pub record: bool,
    /// Ticks left before anyone may move. The count is on screen.
    pub intro: u32,
    /// Ticks until the player can move, while the camera comes over from walking.
    pub settle: u32,
    /// Whether the last hit each fighter took was electric.
    pub shocked: [bool; 2],
    /// Ticks since somebody won.
    pub over: u32,
    saved: bool,
    /// Somebody else plays the other fighter, on another machine.
    pub net: Option<Net>,
    /// Use the player's camera even though a bot is playing. For screenshots.
    pub as_player: bool,
}

/// What is different when the fight is online. See [`online`].
#[derive(Clone, Default)]
pub struct Net {
    /// Which fighter is played here.
    pub me: usize,
    /// How many of the last frames were just played again, and may have changed.
    pub back: u32,
    /// The fight did not move on in this tick.
    pub wait: bool,
    /// The other side is gone, or the two games came apart.
    pub ended: bool,
    /// The last line of the result.
    pub foot: String,
}

impl Match {
    /// Nothing moves in this tick.
    pub fn still(&self) -> bool {
        self.paused || self.net.as_ref().is_some_and(|n| n.wait)
    }

    /// Frames that were just played again.
    pub fn back(&self) -> u32 {
        self.net.as_ref().map_or(0, |n| n.back)
    }

    pub fn new(kinds: [Kind; 2], bots: [Option<Bot>; 2]) -> Self {
        Self::at(Arena::floating(), kinds, bots)
    }

    pub fn at(arena: Arena, kinds: [Kind; 2], bots: [Option<Bot>; 2]) -> Self {
        Self {
            fight: Fight::at(arena.clone(), kinds),
            bots,
            seats: None,
            replay: Replay::new(arena, kinds),
            paused: false,
            lead: None,
            puppet: None,
            slow: false,
            hold: false,
            bare: false,
            extra: vec![],
            record: true,
            intro: 0,
            settle: 0,
            shocked: [false; 2],
            over: 0,
            saved: false,
            net: None,
            as_player: false,
        }
    }

    /// The fighter the camera follows, if a person is playing.
    pub fn human(&self) -> Option<usize> {
        if let Some(n) = &self.net {
            return Some(n.me);
        }
        self.bots.iter().position(Option::is_none).or(self.as_player.then_some(0))
    }
}

/// Three beats and GO.
pub const COUNT: u32 = 150;

/// What the menu picked, kept for rematches.
/// Where the camera stands while you play.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    /// Both fighters across the screen.
    Side,
    /// Over your shoulder.
    Behind,
}

#[derive(Resource, Clone, Copy)]
pub struct Setup {
    pub view: View,
    pub kinds: [Kind; 2],
    /// How good the computer is.
    pub level: Level,
    /// The first player, and the second if there is one.
    pub host: Device,
    pub guest: Option<Device>,
    /// The computer plays both.
    pub watch: bool,
    /// Which of [`arena::Stages`] to fight on.
    pub stage: usize,
    /// How loud the music is, 0 to 1.
    pub music: f32,
    pub frames: pace::Frames,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            view: View::Side,
            kinds: [Kind::Third, Kind::Robot],
            level: Level::Normal,
            host: Device::Desk,
            guest: None,
            watch: false,
            stage: 0,
            music: 1.0,
            frames: default(),
        }
    }
}

impl Setup {
    pub fn build(&self, arena: Arena) -> Match {
        let seed = store::now().subsec_nanos();
        let guest = self.guest.filter(|_| !self.watch);
        let bots = [
            self.watch.then(|| Bot::new(self.level, seed.rotate_left(9))),
            guest.is_none().then(|| Bot::new(self.level, seed)),
        ];
        let mut m = Match::at(arena, self.kinds, bots);
        m.seats = guest.map(|g| [self.host, g]);
        m.intro = COUNT;
        m
    }
}

/// Everything that follows the fight runs after it, in the same fixed tick.
#[derive(SystemSet, Clone, PartialEq, Eq, Hash, Debug)]
pub struct Tick;

/// The events of the last tick, for effects and the camera.
#[derive(Message, Clone, Copy)]
pub struct Happened(pub Event);

/// Online only: this was shown a moment ago, and now it turns out that it never happened.
#[derive(Message, Clone, Copy)]
pub struct Undone(pub Event);

#[cfg(not(target_arch = "wasm32"))]
/// The list of parts for Blender and how each starts out, in the form Skein reads: `--registry tools/level`.
fn registry(path: &str) {
    use bevy::remote::{builtin_methods::export_registry_types, schemas::SchemaTypesMetadata};
    let mut app = App::new();
    app.add_plugins((dreamland_engine::level::part::plugin, part::plugin))
        .init_resource::<SchemaTypesMetadata>()
        .register_type::<Vec3>();
    let all = app
        .world_mut()
        .run_system_cached_with(export_registry_types, None)
        .unwrap()
        .unwrap();
    // Ours, and what they are made of. Bevy has a thousand more that a level has no use for.
    let mut keep = std::collections::BTreeMap::new();
    let mut wanted: Vec<String> = all
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| k.starts_with("dreamland") && k.contains("::part::"))
        .cloned()
        .collect();
    while let Some(name) = wanted.pop() {
        let Some(t) = all.get(&name).filter(|_| !keep.contains_key(&name)) else {
            continue;
        };
        let text = t.to_string();
        wanted.extend(text.split("#/$defs/").skip(1).map(|r| r.split('"').next().unwrap().to_string()));
        keep.insert(name, t);
    }
    let types = app.world().resource::<AppTypeRegistry>().read();
    let defaults: std::collections::BTreeMap<_, _> = keep
        .keys()
        .filter_map(|name| {
            let r = types.get_with_type_path(name)?;
            r.data::<ReflectComponent>()?;
            let value = r.data::<ReflectDefault>()?.default();
            let whole = serde_json::to_value(bevy::reflect::serde::ReflectSerializer::new(value.as_partial_reflect(), &types)).ok()?;
            Some((name, serde_json::json!({ "default": whole[name] })))
        })
        .collect();
    let write = |file: &str, text: String| std::fs::write(format!("{path}/{file}.json"), text + "\n").unwrap();
    write("registry", serde_json::to_string_pretty(&keep).unwrap());
    write("presets", serde_json::to_string_pretty(&defaults).unwrap());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    #[cfg(not(target_arch = "wasm32"))]
    if args.get(1).is_some_and(|a| a == "--registry") {
        return registry(&args[2]);
    }
    if args.get(1).is_some_and(|a| a == "--check-levels") {
        std::process::exit(check(&args[2..]).into());
    }
    let mut app = App::new();
    let shoot = shoot::Plan::from_args();
    let window = Window {
        title: "Dreamland".into(),
        // On a web page: this one, as large as the page lets it be.
        canvas: Some("#dreamland".into()),
        fit_canvas_to_parent: true,
        // No queue of finished pictures: each would be another sixtieth of a second late.
        desired_maximum_frame_latency: std::num::NonZero::new(1),
        ..default()
    };
    if let Some(plan) = shoot {
        plan.install(&mut app);
    } else {
        let plugins = DefaultPlugins.build();
        // Drawing on the side is worth a little speed, and costs a whole picture of delay.
        #[cfg(not(target_arch = "wasm32"))]
        let plugins = plugins.disable::<bevy::render::pipelined_rendering::PipelinedRenderingPlugin>();
        app.add_plugins(
            plugins
                .set(WindowPlugin {
                    primary_window: Some(window),
                    ..default()
                })
                .set(AssetPlugin {
                    // Nothing here has settings of its own, and asking a server for each takes time.
                    meta_check: bevy::asset::AssetMetaCheck::Never,
                    ..default()
                }),
        );
    }
    if std::env::args().any(|a| a == "--fps") {
        app.add_plugins((
            bevy::diagnostic::FrameTimeDiagnosticsPlugin::default(),
            bevy::diagnostic::LogDiagnosticsPlugin::default(),
        ));
    }
    app.insert_resource(Time::<Fixed>::from_hz(60.0))
        .init_resource::<Setup>()
        .insert_resource(Retro(args.iter().any(|a| a == "--retro")))
        .init_state::<Screen>()
        .add_message::<Happened>()
        .add_message::<Undone>()
        .configure_sets(FixedUpdate, Tick.run_if(resource_exists::<Match>))
        .add_plugins((
            EnginePlugin,
            part::plugin,
            (arena::plugin, boxes::plugin),
            (sound::plugin, music::plugin),
            rig::plugin,
            camera::plugin,
            (
                binds::plugin,
                controls::plugin,
                pads::plugin,
                pace::plugin,
                pause::plugin,
                save::plugin,
                select::plugin,
            ),
            fx::plugin,
            handler::plugin,
            hud::plugin,
            (menu::plugin, online::plugin),
            story::plugin,
            training::plugin,
            roam::plugin,
        ))
        .add_systems(FixedUpdate, tick.in_set(Tick))
        .add_systems(OnExit(Screen::Fight), leave)
        .add_systems(OnExit(Screen::Story), leave)
        .add_systems(OnExit(Screen::Roam), leave)
        .add_systems(Startup, hang)
        .add_systems(Update, curtain);
    if let Some(name) = args.iter().skip_while(|a| *a != "--level").nth(1) {
        app.insert_resource(roam::Wanted(name.clone())).add_systems(Startup, start);
    }
    dreamland_engine::run(app)
}

#[derive(Component)]
struct Curtain;

fn hang(mut commands: Commands) {
    commands.spawn((
        Curtain,
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
        BackgroundColor(Color::BLACK),
        GlobalZIndex(50),
    ));
}

/// Dark until everything can be seen at once. The story has its own way of doing that.
fn curtain(
    places: Res<Places>,
    screen: Res<State<Screen>>,
    mut it: Single<&mut Visibility, With<Curtain>>,
    stage: Query<(), With<arena::Deck>>,
    mut up: Local<bool>,
) {
    // The floating stage is there from the start, so only wait for it once.
    *up |= places.here() == Place::HOME && places.drawn() && !stage.is_empty();
    let wait = if places.here() == Place::HOME { !*up } else { !places.drawn() };
    let wait = wait && *screen.get() != Screen::Story;
    it.set_if_neq(if wait { Visibility::Inherited } else { Visibility::Hidden });
}

/// Straight into a level: onto it, if it is a stage to fight on.
fn start(
    wanted: Res<roam::Wanted>,
    stages: Res<arena::Stages>,
    shoot: Option<Res<shoot::Plan>>,
    mut setup: ResMut<Setup>,
    mut places: ResMut<Places>,
    mut next: ResMut<NextState<Screen>>,
    mut commands: Commands,
) {
    let Some(i) = stages.0.iter().position(|s| *s == wanted.0) else {
        return next.set(Screen::Roam);
    };
    setup.stage = i;
    setup.watch |= shoot.is_some();
    match arena::enter(&mut places, &wanted.0) {
        Ok(a) => {
            commands.insert_resource(setup.build(a));
            next.set(Screen::Fight);
        }
        Err(e) => error!("{}: {e}", wanted.0),
    }
}

/// What is wrong with some levels, or all of them. Whether any of it is serious.
fn check(names: &[String]) -> bool {
    let all = dreamland_engine::level::load::all();
    if names.is_empty() && all.is_empty() {
        println!("no levels in {}", dreamland_engine::level::load::assets().join("levels").display());
        return true;
    }
    let mut bad = false;
    for name in if names.is_empty() { &all } else { names } {
        let (mut wrong, mut hints) = (vec![], vec![]);
        match dreamland_engine::level::Level::read(name) {
            Ok(l) => {
                wrong = l.check();
                hints = l.notes();
                if l.stage().is_some() {
                    wrong.extend(arena::of(&l).err());
                }
            }
            Err(e) => wrong.push(e),
        }
        println!("{name}: {}", if wrong.is_empty() { "ok" } else { "has mistakes" });
        wrong.iter().for_each(|w| println!("  ! {w}"));
        hints.iter().for_each(|h| println!("  note: {h}"));
        bad |= !wrong.is_empty();
    }
    bad
}

fn tick(
    mut m: ResMut<Match>,
    places: Res<Places>,
    mut pad: ResMut<controls::Controls>,
    mut second: ResMut<controls::Second>,
    mut happened: MessageWriter<Happened>,
    mut clock: ResMut<Time<Virtual>>,
) {
    let m = &mut *m;
    if m.net.is_some() {
        return; // see `online::fight`
    }
    let people = [pad.take(), second.0.take()]; // while paused too, or it would all happen on resuming
    if m.paused {
        return;
    }
    let mut inputs = [Input::default(); 2];
    for (i, input) in inputs.iter_mut().enumerate() {
        *input = match &mut m.bots[i] {
            Some(bot) => bot.act(&m.fight, i),
            None => people[i],
        };
    }
    if let Some(p) = m.lead {
        inputs[0] = p;
    }
    if let Some(p) = m.puppet {
        inputs[1] = p;
    }
    if m.hold {
        inputs[0] = Input::default();
    }
    if m.settle > 0 {
        m.settle -= 1;
        inputs = default();
    }
    if m.intro > 0 {
        // Not before there is something to see.
        let ready = m.intro < COUNT || places.here() == Place::HOME || places.drawn();
        m.intro -= u32::from(ready);
        inputs = default();
    }
    if m.fight.winner.is_some() {
        m.over += 1;
        inputs = default();
    } else {
        m.replay.frames.push(inputs);
    }
    m.fight.step(inputs);
    for e in &m.fight.events {
        if let Event::Hit { who, electric, .. } = e {
            m.shocked[*who] = *electric;
        }
    }
    // The last blow is worth watching.
    let speed = match () {
        _ if m.fight.winner.is_some() && m.over < 16 => 0.22,
        _ if m.slow => 0.25,
        _ => 1.0,
    };
    if clock.relative_speed() != speed {
        clock.set_relative_speed(speed);
    }
    happened.write_batch(m.fight.events.iter().copied().map(Happened));
    if m.over == 1 {
        save(m);
    }
}

/// Matches a person played are kept: they are what an agent will learn from.
fn save(m: &mut Match) {
    if m.saved || !m.record || m.human().is_none() || m.replay.frames.len() < 60 * 10 {
        return;
    }
    m.saved = true;
    store::keep_replay(&m.replay.to_bytes());
}

fn leave(mut commands: Commands, m: Option<ResMut<Match>>, mut clock: ResMut<Time<Virtual>>, mut places: ResMut<Places>) {
    places.keep(&[]);
    clock.set_relative_speed(1.0);
    if let Some(mut m) = m {
        save(&mut m);
    }
    commands.remove_resource::<Match>();
}
