//! The opening, as in `story/storyboard.typ`. Every spoken line is the author's own.

use crate::camera::{Eye, Orbit};
use crate::controls::Controls;
use crate::hud::{self, text};
use crate::rig::{Actor, Cast, Look};
use crate::save::{READY, Reached, Saves};
use crate::sound::Play;
use crate::{Happened, Match, Screen, walk};
use bevy::prelude::*;
use dreamland_engine::level::live::News;
use dreamland_engine::level::load;
use dreamland_engine::level::walk::Walker;
use dreamland_engine::place::{Feet, Place, Places};
use dreamland_engine::view::Retro;
use dreamland_fight::bot::{Bot, Level as Skill, Policy};
use dreamland_fight::pose::Manner;
use dreamland_fight::{Action, Arena, Event, Fighter, Input, Kind, Move, button as b};
use std::collections::VecDeque;

/// Levels come over the network, and there is one thread for everything.
const WEB: bool = cfg!(target_arch = "wasm32");

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Story), curtain)
        .add_systems(Update, begin.run_if(resource_exists::<Coming>))
        .add_systems(OnExit(Screen::Story), end)
        .add_systems(FixedUpdate, direct.run_if(resource_exists::<Story>).before(crate::tick))
        .add_systems(FixedUpdate, keep.run_if(resource_exists::<Story>).after(direct))
        .add_systems(Update, ((show, slate).chain(), pause).run_if(resource_exists::<Story>));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Beat {
    Wake,
    Lab,
    Recording,
    LabOpen,
    Outside,
    House,
    Intro,
    Jabs,
    Shield,
    Blackout,
    Gloves,
    Walker,
    Flyer,
    End,
}

const RECORDING: &str = "\u{201c}After many years, I've finally replicated the experiment successfully. Today I will release all information regarding it, as it is necessary to further the evolution of technology.\u{201d}";

#[derive(Resource)]
pub struct Story {
    pub beat: Beat,
    pub t: u32,
    pub clock: u32,
    pub walker: Walker,
    /// Where the second half happens, once it is there.
    outside: Option<Place>,
    pub key: bool,
    lines: VecDeque<&'static str>,
    line_age: u32,
    prompt: String,
    goal: String,
    /// 0 clear, 1 black.
    fade: f32,
    fade_to: f32,
    pub paused: bool,
    /// Seconds played before, and ticks left to say that it was saved.
    before: u64,
    saved: u32,
    /// How long the dark has gone on for the sake of loading.
    wait: u32,
    last: Input,
    /// Where the camera has settled for a close shot.
    side: Option<Vec2>,
    orbit: Orbit,
    blocked: u32,
    /// Jabs landed in the first lesson.
    jabs: u32,
    /// Lost the last round.
    again: bool,
    done: bool,
    /// Play itself, for testing.
    auto: bool,
    pilot: Bot,
    /// Everyone who comes later, loaded from the start so nobody turns up late.
    #[allow(dead_code)]
    cast: Vec<Handle<bevy::world_serialization::WorldAsset>>,
}

fn flat(v: Vec3) -> Vec2 {
    Vec2::new(v.x, v.z)
}

/// Out of the machine's open side.
const OUT: Vec2 = Vec2::new(-0.707, 0.707);
/// How wide the ring in the yard is, from the middle.
pub const YARD: f32 = 10.5;
const SECOND_AT: Vec3 = Vec3::new(-5.2, 0.0, -11.9);

impl Story {
    fn new(auto: bool, walker: Walker, outside: Option<Place>) -> Self {
        Self {
            beat: Beat::Wake,
            t: 0,
            clock: 0,
            walker,
            outside,
            key: false,
            lines: default(),
            line_age: 0,
            prompt: String::new(),
            goal: String::new(),
            fade: 1.0,
            fade_to: 0.0,
            paused: false,
            before: 0,
            saved: 0,
            wait: 0,
            last: default(),
            side: None,
            orbit: Orbit { pitch: 0.18, ..default() },
            blocked: 0,
            again: false,
            jabs: 0,
            done: false,
            auto,
            pilot: Bot::new(Skill::Hard, 41),
            cast: vec![],
        }
    }

    /// A real fight, not a lesson.
    pub fn serious(&self) -> bool {
        matches!(self.beat, Beat::Walker | Beat::Flyer)
    }

    /// How far the screen has gone black.
    pub fn dark(&self) -> f32 {
        self.fade
    }

    /// Begin where a save left off.
    fn resume(&mut self, at: Reached, places: &mut Places, commands: &mut Commands, art: &hud::Art) {
        places.keep(&[places.here()]);
        self.orbit = Orbit::behind(Vec2::NEG_Y);
        let (beat, foe) = match at {
            Reached::Lab | Reached::Outside => (Beat::Outside, None),
            Reached::Lessons => (Beat::Intro, Some((Kind::Robot, None))),
            Reached::Robot => (Beat::Walker, Some((Kind::Robot, Some(Skill::Easy)))),
            // After the last of it there is only the last of it again.
            Reached::Flyer | Reached::Done => (Beat::Flyer, Some((Kind::Flyer, Some(Skill::Easy)))),
        };
        self.go(beat);
        if beat == Beat::Intro {
            self.fade_to = 1.0;
        }
        if let Some((kind, skill)) = foe {
            let mut m = yard(kind, skill, 1);
            // Until the place is there.
            m.paused = true;
            m.settle = 40;
            commands.insert_resource(m);
            if skill.is_some() {
                hud::spawn(commands, art, Screen::Story);
            }
        }
    }

    fn go(&mut self, beat: Beat) {
        info!("story: {beat:?}");
        self.beat = beat;
        self.t = 0;
        self.done = false;
        self.goal.clear();
        self.side = None;
    }

    fn say(&mut self, lines: &[&'static str]) {
        self.lines.extend(lines);
        self.line_age = 0;
    }

    fn quiet(&self) -> bool {
        self.lines.is_empty()
    }

    /// Lines stay long enough to read. A press moves on, once it has had a moment.
    fn talk(&mut self, press: bool) {
        let Some(line) = self.lines.front() else { return };
        self.line_age += 1;
        let long = 80 + line.chars().count() as u32 * 3;
        if self.line_age > long || (press && self.line_age > 25 && self.beat != Beat::Shield) {
            self.lines.pop_front();
            self.line_age = 0;
        }
    }
}

/// The story is about to begin, but its first place may still be on its way. Counts frames.
#[derive(Resource, Default)]
struct Coming(u32);

/// `--auto`, or `?auto` on the page: the story plays itself, to see whether it can be finished there.
fn by_itself() -> bool {
    #[cfg(target_arch = "wasm32")]
    return web_sys::window()
        .and_then(|w| w.location().search().ok())
        .is_some_and(|s| s.contains("auto"));
    #[cfg(not(target_arch = "wasm32"))]
    std::env::args().any(|a| a == "--auto")
}

/// Everyone who comes later.
fn others(assets: &AssetServer, retro: bool) -> Vec<Handle<bevy::world_serialization::WorldAsset>> {
    ["second", "robot", "flyer"]
        .map(|n| assets.load(GltfAssetLabel::Scene(0).from_asset(dreamland_engine::retro::model(n, retro))))
        .into()
}

#[allow(clippy::too_many_arguments)]
fn begin(
    mut coming: ResMut<Coming>,
    mut commands: Commands,
    auto: Option<Res<crate::shoot::Plan>>,
    mut places: ResMut<Places>,
    assets: Res<AssetServer>,
    retro: Res<Retro>,
    mut next: ResMut<NextState<Screen>>,
    saves: Res<Saves>,
    art: Res<hud::Art>,
    mut eye: ResMut<Eye>,
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut said: Single<&mut Text, With<Said>>,
) {
    let save = saves.current().filter(|s| s.at != Reached::Lab);
    let (first, spot, look) = match save {
        None => ("lab", "machine", OUT),
        Some(_) => ("outside", "start", Vec2::NEG_Y),
    };
    let ready = load::fetch(first, &assets);
    if ready == Ok(false) {
        coming.0 += 1;
        said.set_if_neq(Text(if coming.0 > 30 { "Loading" } else { "" }.into()));
        if crate::menu::pressed(&keys, &pads).4 {
            next.set(Screen::Menu);
        }
        return;
    }
    commands.remove_resource::<Coming>();
    // With a disk, both at once: then going outside takes no time.
    let later = if save.is_none() && !WEB { Some("outside") } else { None };
    let open = ready
        .and_then(|_| places.open(first))
        .and_then(|a| Ok((a, later.map(|n| places.open(n)).transpose()?)));
    let (here, outside) = match open {
        Ok(p) => p,
        Err(e) => {
            error!("no story without its levels: {e}");
            next.set(Screen::Menu);
            return;
        }
    };
    places.go(here);
    let walker = Walker::new(places.level().spot(spot), look);
    let mut story = Story::new(auto.is_some() || by_itself(), walker, outside);
    if !WEB || save.is_some() {
        story.cast = others(&assets, retro.0);
    }
    if let Some(save) = save {
        story.before = save.played;
        story.resume(save.at, &mut places, &mut commands, &art);
    }
    eye.cut();
    eye.hold = false;
    commands.insert_resource(story);
}

/// The dark, and room for words.
fn curtain(mut commands: Commands) {
    commands.insert_resource(Coming::default());
    commands.insert_resource(Cast::default());
    let layer = |z| (DespawnOnExit(Screen::Story), GlobalZIndex(z));
    commands.spawn((
        layer(5),
        Black,
        BackgroundColor(Color::BLACK),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
    let line = |bottom: Val, z| {
        (
            layer(z),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                bottom,
                justify_content: JustifyContent::Center,
                padding: UiRect::horizontal(vw(16)),
                ..default()
            },
        )
    };
    commands
        .spawn(line(vh(20), 6))
        .with_child((Said, plate(), text("", 3.3, Color::WHITE), TextLayout::justify(Justify::Center)));
    commands.spawn(line(vh(13), 4)).with_child((
        Prompt,
        plate(),
        text("", 2.6, Color::srgb(0.6, 0.84, 1.0)),
        TextLayout::justify(Justify::Center).with_no_wrap(),
    ));
    commands
        .spawn((
            layer(4),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: vh(6),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            Goal,
            plate(),
            text("", 2.8, Color::srgb(1.0, 0.93, 0.8)),
            TextLayout::justify(Justify::Center).with_no_wrap(),
        ));
    commands
        .spawn((
            layer(7),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: percent(40),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((Centre, text("", 7.0, Color::WHITE), TextLayout::justify(Justify::Center)));
    commands
        .spawn((
            layer(7),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                top: percent(52),
                justify_content: JustifyContent::Center,
                ..default()
            },
        ))
        .with_child((
            Below,
            text("", 3.0, Color::srgb(0.7, 0.86, 1.0)),
            TextLayout::justify(Justify::Center),
        ));
    commands
        .spawn((
            layer(7),
            Node {
                position_type: PositionType::Absolute,
                right: vh(4),
                top: vh(4),
                ..default()
            },
        ))
        .with_child((Kept, plate(), text("", 2.2, Color::srgb(0.7, 0.86, 1.0))));
}

/// Words in the story stand on a dark patch: the yard behind them can be any brightness.
fn plate() -> impl Bundle {
    (
        Slate,
        BackgroundColor(Color::NONE),
        Node {
            padding: UiRect::axes(vh(1.8), vh(0.7)),
            border_radius: BorderRadius::all(vh(0.9)),
            ..default()
        },
    )
}

/// Only while there is something to read.
fn slate(mut q: Query<(&Text, &mut BackgroundColor), With<Slate>>) {
    for (text, mut back) in &mut q {
        let a = if text.0.is_empty() { 0.0 } else { 0.5 };
        back.set_if_neq(BackgroundColor(Color::srgba(0.01, 0.015, 0.03, a)));
    }
}

fn end(mut commands: Commands, mut places: ResMut<Places>, mut feet: ResMut<Feet>) {
    commands.remove_resource::<Story>();
    commands.remove_resource::<Coming>();
    commands.insert_resource(Cast::default());
    feet.0.clear();
    places.keep(&[]);
}

#[derive(Component)]
struct Black;
#[derive(Component)]
struct Slate;
#[derive(Component)]
struct Said;
#[derive(Component)]
struct Prompt;
#[derive(Component)]
struct Goal;
#[derive(Component)]
struct Centre;
/// Under it, smaller.
#[derive(Component)]
struct Below;
#[derive(Component)]
struct Kept;

fn second(at: Vec3, look: Vec2) -> Actor {
    Actor::calm(Look::Second, Fighter::new(Kind::Third, at, look))
}

fn yard(foe: Kind, bot: Option<Skill>, seed: u32) -> Match {
    let mut m = Match::at(
        Arena::ring(YARD),
        [Kind::Third, foe],
        [None, Some(Bot::new(bot.unwrap_or(Skill::Dummy), seed | 1))],
    );
    m.record = bot.is_some();
    // There from the first frame, or the model would be put away and fetched again.
    m.extra = vec![second(SECOND_AT, Vec2::Y)];
    m
}

/// What the robot does during the lessons: walk up, wind up the big one, miss or be blocked, repeat.
fn drill(m: &Match) -> Input {
    let (robot, you) = (&m.fight.fighters[1], &m.fight.fighters[0]);
    let to = flat(you.pos - robot.pos);
    if robot.action != Action::Idle && robot.action != Action::Walk {
        return Input::default();
    }
    if to.length() > 1.9 {
        return Input::new(to.normalize() * 0.6, Vec2::ZERO, 0);
    }
    // A moment to get ready, then the big one. Counted from when it stands still, so being hit only
    // puts it off.
    if robot.action == Action::Idle && robot.frame > 32 {
        return Input::new(Vec2::ZERO, Vec2::X, 0);
    }
    Input::default()
}

/// Where the robot waits while the second talks: out of the way, on the far side of him.
fn aside(m: &Match) -> Input {
    let (robot, you) = (&m.fight.fighters[1], &m.fight.fighters[0]);
    let toward = flat(SECOND_AT - you.pos).normalize_or(Vec2::NEG_Y);
    let spot = flat(you.pos) + toward * 1.9 + Vec2::new(toward.y, -toward.x) * 2.7;
    let (go, look) = (spot - flat(robot.pos), flat(you.pos - robot.pos));
    if !matches!(robot.action, Action::Idle | Action::Walk) {
        Input::default()
    } else if go.length() > 0.5 {
        // Round him, not over him.
        let past = if look.length() < 1.3 && go.dot(look) > 0.0 {
            -look.normalize_or_zero() * 1.5
        } else {
            Vec2::ZERO
        };
        Input::new((go.normalize() + past).normalize_or_zero() * 0.6, Vec2::ZERO, 0)
    } else if robot.facing.dot(look.normalize_or_zero()) < 0.8 {
        Input::new(look.normalize_or_zero() * 0.3, Vec2::ZERO, 0)
    } else {
        Input::default()
    }
}

/// A place to film someone from the front that `other` does not stand in the way of.
fn front(f: &Fighter, other: Vec3, held: Option<Vec2>) -> Vec2 {
    let clear = |from: Vec2| {
        let (d, o) = (from.normalize(), flat(other - f.pos));
        let along = o.dot(d);
        along < 0.0 || o.distance(d * along) > 1.1
    };
    if let Some(v) = held.filter(|v| clear(*v)) {
        return v;
    }
    let r = f.right();
    [0.35, -0.35, 0.9, -0.9, 1.6]
        .map(|a: f32| (f.facing * a.cos() + r * a.sin()) * 2.0)
        .into_iter()
        .find(|v| clear(*v))
        .unwrap_or(f.facing * 2.0)
}

#[allow(clippy::too_many_arguments)]
fn direct(
    mut s: ResMut<Story>,
    mut pad: ResMut<Controls>,
    mut eye: ResMut<Eye>,
    mut cast: ResMut<Cast>,
    mut places: ResMut<Places>,
    mut feet: ResMut<Feet>,
    mut m: Option<ResMut<Match>>,
    (assets, retro): (Res<AssetServer>, Res<Retro>),
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut happened: MessageReader<Happened>,
    huds: Query<Entity, With<hud::Hud>>,
    art: Res<hud::Art>,
    mut sounds: MessageWriter<Play>,
) {
    let s = &mut *s;
    if s.paused {
        // What is pressed now is not meant for later.
        s.last = pad.peek();
        pad.take();
        happened.clear();
        eye.still();
        cast.still = true;
        return;
    }
    cast.still = false;
    s.wait += 1;
    // On a page the way outside is fetched while they look round the lab, and opened in the dark: that
    // stops everything for a moment.
    if WEB && s.outside.is_none() && matches!(s.beat, Beat::Wake | Beat::Lab | Beat::Recording | Beat::LabOpen) {
        if s.clock == 1 && s.wait == 1 {
            load::warm(&dreamland_engine::retro::model("second", retro.0), &assets);
        }
        let dark = s.fade >= 1.0 && s.fade_to == 1.0;
        // Now and then, also to try again.
        let ask = if dark { s.wait % 30 == 1 } else { s.clock % 60 == 1 };
        let ready = ask && load::fetch("outside", &assets) == Ok(true);
        if dark {
            if ready {
                s.outside = places.open("outside").inspect_err(|e| error!("{e}")).ok();
                s.cast = others(&assets, retro.0);
            }
            return;
        }
    }
    let met = |all: &[Handle<_>]| !all.iter().any(|h| assets.recursive_dependency_load_state(h).is_loading());
    // Stay dark while it loads, and until the place can be drawn whole.
    if (s.clock == 0 && !places.loaded()) || (s.fade >= 1.0 && s.fade_to == 0.0 && s.t > 3 && !(places.drawn() && met(&s.cast))) {
        // Nobody fights in the dark.
        if let Some(m) = &mut m {
            m.paused = true;
        }
        return;
    }
    s.wait = 0;
    if s.auto {
        let input = autopilot(s, m.as_deref());
        pad.play(input);
    }
    s.t += 1;
    s.clock += 1;
    let input = pad.peek();
    let look = pad.looked();
    let hit = |bit: u8, s: &Story| input.held(bit) && !s.last.held(bit);
    let (act, jump) = (hit(b::ATTACK, s), hit(b::JUMP, s));
    s.last = input;
    s.talk(act);
    if s.fade < 1.0 || s.fade_to > 0.0 || places.drawn() {
        s.fade += (s.fade_to - s.fade).clamp(-0.025, 0.025);
    }
    s.prompt.clear();
    let events: Vec<Event> = happened.read().map(|h| h.0).collect();

    feet.0 = cast.actors.iter().map(|a| a.f.pos).collect();

    // --- on foot ---------------------------------------------------------
    if m.is_none() {
        pad.take();
        let free = matches!(s.beat, Beat::Lab | Beat::Recording | Beat::LabOpen | Beat::Outside) && s.fade_to == 0.0;
        let w = &mut s.walker;
        if free {
            w.step(places.level(), input.stick(), jump, input.held(b::JUMP));
        } else if s.beat == Beat::LabOpen {
            // On into the light.
            w.step(places.level(), Vec2::NEG_X * 0.6, false, false);
        } else if s.beat == Beat::Wake {
            // Step down out of the machine, through its open side.
            if (150..250).contains(&s.t) {
                let k = (s.t - 150) as f32 / 100.0;
                let from = places.level().spot("machine");
                let old = w.pos;
                w.pos = from + Vec3::new(OUT.x, 0.0, OUT.y) * 2.3 * k;
                w.pos.y = if k < 0.36 {
                    0.24
                } else if k < 0.56 {
                    0.13
                } else {
                    0.0
                };
                w.vel = (w.pos - old) * 60.0 * Vec3::new(1.0, 0.0, 1.0);
            } else {
                w.vel = Vec3::ZERO;
            }
        } else {
            w.step(places.level(), Vec2::ZERO, false, false);
        }
        let mut you = Actor {
            slope: if s.walker.grounded {
                places.level().slope(s.walker.pos)
            } else {
                Vec2::ZERO
            },
            ..Actor::calm(Look::Third { gloves: false }, walk::fighter(&s.walker, s.clock))
        };
        if s.walker.grounded {
            you.f.action = if you.f.action == Action::Air { Action::Idle } else { you.f.action };
        }
        let mut actors = vec![you];
        if s.beat == Beat::House {
            actors.push(second(Vec3::new(0.0, 0.28, places.level().spot("house_door").z - 0.75), Vec2::Y));
            actors[1].manner = if s.quiet() { Manner::Calm } else { Manner::Talk };
        }
        cast.actors = actors;
        cast.time = s.clock;
        if free {
            s.orbit.follow(&mut eye, &s.walker, places.level(), input, look);
        }
    }

    let p = s.walker.pos;
    for n in places.live_mut().step(p) {
        match n {
            // A fall puts him back at the end of where he had got to.
            News::Reset(_) => s.walker = Walker::new(places.level().spot("top"), Vec2::NEG_Y),
            News::Event(e) if e == "key" => {
                s.key = true;
                s.t = 0;
            }
            News::Taken(_) => drop(sounds.write(Play::new("key"))),
            _ => {}
        }
    }
    match s.beat {
        Beat::Wake => {
            s.fade_to = 0.0;
            if s.t == 70 {
                places.live_mut().tell("machine");
            }
            let k = (s.t as f32 / 290.0).min(1.0);
            let k = k * k * (3.0 - 2.0 * k);
            eye.aim(
                Vec3::new(0.7, 1.35, 1.0).lerp(Vec3::new(-1.3, 1.75, 2.3), k),
                Vec3::new(3.4, 1.45, -1.4).lerp(p + Vec3::Y * 1.2, k),
                1.0,
            );
            if s.t > 290 {
                s.orbit.yaw = eye.forward_to(p);
                s.go(Beat::Lab);
            }
        }
        Beat::Lab => {
            s.goal = "Move: {move}      Look: {look}".into();
            if flat(p - places.level().spot("recorder")).length() < 1.5 {
                s.prompt = "Listen: {Attack}".into();
                if act {
                    s.say(&[RECORDING]);
                    s.go(Beat::Recording);
                }
            }
        }
        Beat::Recording => {
            if s.quiet() {
                s.go(Beat::LabOpen);
            }
        }
        Beat::LabOpen => {
            if s.t == 1 {
                places.live_mut().tell("lab");
                // Show the way out.
                s.orbit.show(Vec2::NEG_X);
            }
            if p.x < -5.6 && s.fade_to == 0.0 {
                s.fade_to = 1.0;
            }
            if s.fade_to == 1.0 && s.fade >= 1.0 {
                let Some(outside) = s.outside else { return };
                places.go(outside);
                places.keep(&[outside]);
                s.walker = Walker::new(places.level().spot("start"), Vec2::NEG_Y);
                s.orbit = Orbit::behind(Vec2::NEG_Y);
                eye.cut();
                s.fade_to = 0.0;
                s.go(Beat::Outside);
            }
        }
        Beat::Outside => {
            let near = |n: &str, r: f32| flat(p - places.level().spot(n)).length() < r;
            s.goal = if s.key && s.t < 150 {
                "You have a key".into()
            } else if !s.key && near("boxes", 6.0) {
                "Jump: {Jump}      Press it again in the air to jump higher".into()
            } else if near("shaft", 3.4) && p.y < -0.5 {
                "Jump at a wall, then jump again to kick off it".into()
            } else {
                String::new()
            };
            if near("house_door", 2.0) && p.y > -0.5 {
                s.prompt = if s.key { "Use the key: {Attack}" } else { "Locked" }.into();
                if s.key && act {
                    s.walker.pos = places.level().spot("porch");
                    s.walker.vel = Vec3::ZERO;
                    s.walker.facing = Vec2::NEG_Y;
                    eye.cut();
                    s.go(Beat::House);
                }
            }
        }
        Beat::House => {
            if s.t == 20 {
                places.live_mut().tell("house");
            }
            let door = places.level().spot("house_door");
            eye.aim(
                door + Vec3::new(1.15, 1.75, 3.5 - s.t as f32 * 0.002),
                door + Vec3::new(-0.1, 1.45, -0.7),
                1.0,
            );
            if s.t == 90 {
                s.say(&["\u{201c}Fascinating... so I was right.\u{201d}"]);
            }
            if s.t > 90 && s.quiet() {
                s.fade_to = 1.0;
                if s.fade >= 1.0 {
                    commands.insert_resource(yard(Kind::Robot, None, 1));
                    eye.cut();
                    s.go(Beat::Intro);
                }
            }
        }
        _ => {}
    }

    // --- in the yard -----------------------------------------------------
    let Some(mut m) = m else { return };
    m.paused = s.paused;
    if s.beat == Beat::Intro && s.t == 1 {
        places.live_mut().shut("house");
    }
    let gloves = matches!(s.beat, Beat::Walker | Beat::Flyer | Beat::End) || (s.beat == Beat::Gloves && s.t > 30);
    m.bare = !gloves;
    let you = m.fight.fighters[0].pos;
    let mut watcher = second(SECOND_AT, flat(you - SECOND_AT).normalize_or(Vec2::Y));
    if !s.quiet() {
        watcher.manner = Manner::Talk;
    }
    m.extra = vec![watcher];
    let lesson = matches!(s.beat, Beat::Intro | Beat::Jabs | Beat::Shield | Beat::Blackout | Beat::Gloves);
    if lesson {
        m.puppet = Some(if matches!(s.beat, Beat::Jabs | Beat::Shield) && !s.done {
            drill(&m)
        } else if matches!(s.beat, Beat::Blackout | Beat::Gloves) {
            aside(&m)
        } else {
            Input::default()
        });
        m.hold = !matches!(s.beat, Beat::Jabs | Beat::Shield);
        for f in &mut m.fight.fighters {
            f.percent = f.percent.min(35.0);
            if s.beat != Beat::Blackout && s.beat != Beat::Gloves {
                f.energy = 50.0;
            }
        }
    }
    let landed = events.iter().any(|e| matches!(e, Event::Hit { by: 0, .. }));
    match s.beat {
        Beat::Intro => {
            eye.hold = true;
            // Stay dark until everyone has taken their place.
            if s.t == 12 {
                s.fade_to = 0.0;
            }
            // The second, then what they mean.
            if s.t < 170 {
                eye.aim(SECOND_AT + Vec3::new(1.0, 1.55, 2.9), SECOND_AT + Vec3::new(0.35, 1.4, 0.0), 1.0);
            } else {
                if s.t == 170 {
                    eye.cut();
                }
                let k = (s.t - 170) as f32 / 150.0;
                let robot = m.fight.fighters[1].pos;
                eye.aim(robot + Vec3::new(1.5 - k * 0.4, 0.8, 3.3 - k * 0.7), robot + Vec3::Y * 1.1, 1.0);
            }
            if s.t == 50 {
                s.say(&["\u{201c}Let's see what you can do.\u{201d}"]);
            }
            if s.t > 320 && s.quiet() {
                eye.cut();
                eye.hold = false;
                s.go(Beat::Jabs);
            }
        }
        Beat::Jabs => {
            s.goal = "When it misses, it is open while it recovers\nJab, three times: {Attack}".into();
            if landed
                && matches!(
                    m.fight.fighters[0].action,
                    Action::Attack {
                        m: Move::Jab1 | Move::Jab2 | Move::Jab3,
                        ..
                    }
                )
            {
                s.jabs += 1;
            }
            if s.jabs >= 3 && !s.done {
                s.done = true;
                s.t = 0;
            }
            if s.done && s.t > 70 {
                s.go(Beat::Shield);
                s.say(&["\u{201c}He is attacking you, he can't grab, so shield his attack and counterattack from jumping out of your shield.\u{201d}"]);
            }
        }
        Beat::Shield => {
            s.goal = "Hold shield: {Shield}\nBlock the attack, then hit back: {Attack}".into();
            s.blocked = s.blocked.saturating_sub(1);
            if events.iter().any(|e| matches!(e, Event::Block { who: 0, .. })) {
                s.blocked = 90;
            }
            if landed && s.blocked > 0 && !s.done {
                s.done = true;
                s.t = 0;
            }
            if s.done && s.t > 60 {
                m.fight.fighters[0].energy = 0.0;
                s.lines.clear();
                s.go(Beat::Blackout);
            }
        }
        Beat::Blackout => {
            // Stay down until the talking is over.
            let f = &mut m.fight.fighters[0];
            if matches!(f.action, Action::Blackout { .. }) {
                f.frame = f.frame.min(30);
            }
            eye.hold = true;
            let at = f.pos;
            let toward = flat(SECOND_AT - at).normalize_or(Vec2::NEG_Y);
            let side = Vec2::new(-toward.y, toward.x);
            let from = -toward * 2.7 + side * 1.2;
            eye.aim(
                at + Vec3::new(from.x, 1.5, from.y),
                at + Vec3::new(toward.x, 0.8, toward.y) * 0.4,
                0.05,
            );
            if s.t == 70 {
                s.say(&[
                    "\u{201c}Interesting.\u{201d}",
                    "\u{201c}You ran out of energy.\u{201d}",
                    "\u{201c}I've never seen this before. If you have too much energy you will also black out.\u{201d}",
                ]);
            }
            if s.t > 70 && s.quiet() {
                let f = &mut m.fight.fighters[0];
                f.energy = 50.0;
                f.set(Action::GetUp { dir: Vec2::ZERO });
                s.go(Beat::Gloves);
            }
        }
        Beat::Gloves => {
            let f = &m.fight.fighters[0];
            // He turns as he gets up, so pick a side once he stands and stay there.
            let from = front(f, m.fight.fighters[1].pos, s.side);
            s.side = (!matches!(f.action, Action::GetUp { .. })).then_some(from);
            eye.aim(f.pos + Vec3::new(from.x, 1.55, from.y), f.pos + Vec3::Y * 1.2, 0.08);
            if s.t == 40 {
                s.say(&[
                    "\u{201c}I made you these gloves to take energy from the robots.\u{201d}",
                    "\u{201c}I don't feel like explaining right now, but I'm going to teach you to fight so you can do something for me.\u{201d}",
                ]);
            }
            if s.t > 40 && s.quiet() {
                eye.hold = false;
                commands.insert_resource(yard(Kind::Robot, Some(Skill::Easy), s.clock));
                hud::spawn(&mut commands, &art, Screen::Story);
                eye.cut();
                s.go(Beat::Walker);
            }
        }
        Beat::Walker | Beat::Flyer => {
            if s.again && s.t < 120 {
                s.goal = "Try again".into();
            } else if s.t < 420 {
                s.goal = if s.beat == Beat::Walker {
                    "Hitting gives you energy. Specials and flying spend it: {Special}\nBoth ends of the bar are dangerous".into()
                } else {
                    "Fly: hold jump, let go to hover      Attack while flying: {Attack}\nLightning rise: jump + special".into()
                };
            } else {
                s.goal.clear();
            }
            if m.over > 130 {
                let won = m.fight.winner == Some(0);
                let foe = match (s.beat, won) {
                    (Beat::Walker, false) => Some((Kind::Robot, Beat::Walker)),
                    (Beat::Walker, true) | (Beat::Flyer, false) => Some((Kind::Flyer, Beat::Flyer)),
                    _ => None,
                };
                let again = !won;
                if let Some((kind, beat)) = foe {
                    commands.insert_resource(yard(kind, Some(Skill::Easy), s.clock));
                    s.go(beat);
                    s.again = again;
                } else {
                    huds.iter().for_each(|e| commands.entity(e).despawn());
                    s.go(Beat::End);
                }
            }
        }
        Beat::End => {
            s.fade_to = 1.0;
            // Long enough to read, and then whenever they like.
            if s.t > if s.auto { 330 } else { 1200 } || (s.t > 150 && (act || jump)) {
                next.set(Screen::Menu);
            }
        }
        _ => {}
    }
}

/// Save by itself wherever a new part begins.
fn keep(mut s: ResMut<Story>, mut saves: ResMut<Saves>, mut was: Local<Option<Beat>>) {
    s.saved = s.saved.saturating_sub(1);
    // The dark at the start is not worth a save, nor is being nowhere yet.
    if s.auto || s.clock == 0 || was.replace(s.beat) == Some(s.beat) {
        return;
    }
    let at = match s.beat {
        Beat::Lab => Reached::Lab,
        Beat::Outside => Reached::Outside,
        Beat::Intro => Reached::Lessons,
        Beat::Walker => Reached::Robot,
        Beat::Flyer => Reached::Flyer,
        Beat::End => Reached::Done,
        _ => return,
    };
    let played = s.before + s.clock as u64 / 60;
    if saves.keep(at, played) {
        s.saved = 150;
    }
}

#[allow(clippy::type_complexity)]
fn show(
    s: Res<Story>,
    binds: Res<crate::binds::Binds>,
    mut black: Single<&mut BackgroundColor, With<Black>>,
    mut texts: ParamSet<(
        Single<&mut Text, With<Said>>,
        Single<&mut Text, With<Prompt>>,
        Single<&mut Text, With<Goal>>,
        Single<&mut Text, With<Centre>>,
        Single<&mut Text, With<Below>>,
        Single<&mut Text, With<Kept>>,
    )>,
    saves: Res<Saves>,
) {
    black.set_if_neq(BackgroundColor(Color::srgba(0.0, 0.0, 0.0, s.fade)));
    let loading = if s.wait > 45 { "Loading" } else { "" };
    texts.p0().set_if_neq(Text(s.lines.front().copied().unwrap_or(loading).into()));
    texts.p1().set_if_neq(Text(binds.fill(&s.prompt)));
    texts.p2().set_if_neq(Text(binds.fill(&s.goal)));
    let centre = match () {
        _ if s.paused => "Paused\n\nEsc / Start: resume    Q / Select: menu",
        _ if s.beat == Beat::End && s.t > 60 => "DREAMLAND",
        _ => "",
    };
    texts.p3().set_if_neq(Text(centre.into()));
    let below = match saves.slot {
        _ if s.paused || s.beat != Beat::End || s.t <= 60 => String::new(),
        Some(i) if saves.current().is_some_and(|x| x.at == Reached::Done) => {
            format!("More coming soon\n\n{READY}% of the full story is ready\nSaved to slot {}", i + 1)
        }
        _ => format!("More coming soon\n\n{READY}% of the full story is ready"),
    };
    texts.p4().set_if_neq(Text(below));
    let kept = if s.saved > 0 && s.beat != Beat::End { "Saved" } else { "" };
    texts.p5().set_if_neq(Text(kept.into()));
}

fn pause(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut pad: ResMut<Controls>,
    mut s: ResMut<Story>,
    m: Option<ResMut<Match>>,
    mut next: ResMut<NextState<Screen>>,
) {
    let (.., back, start) = crate::menu::pressed(&keys, &pads);
    // A browser keeps the Esc for itself that lets go of the mouse, so take that for one.
    if start || (std::mem::take(&mut pad.freed) && !s.paused) {
        s.paused = !s.paused;
        if let Some(mut m) = m {
            m.paused = s.paused;
        }
    } else if back && s.paused {
        next.set(Screen::Menu);
    }
}

/// Plays the opening through, to check that it can be finished.
fn autopilot(s: &mut Story, m: Option<&Match>) -> Input {
    let every = |n: u32, bit: u8| if s.clock.is_multiple_of(n) { bit } else { 0 };
    if let Some(m) = m {
        let (you, robot) = (&m.fight.fighters[0], &m.fight.fighters[1]);
        let to = flat(robot.pos - you.pos);
        let winding = matches!(robot.action, Action::Attack { .. }) && robot.frame < 33;
        let open = !winding;
        return match s.beat {
            Beat::Jabs if winding && to.length() < 3.4 => Input::new(-to.normalize(), Vec2::ZERO, 0),
            Beat::Shield if winding => Input::new(Vec2::ZERO, Vec2::ZERO, b::SHIELD),
            Beat::Jabs | Beat::Shield if open && to.length() > 1.2 => Input::new(to.normalize(), Vec2::ZERO, 0),
            // Wait for something to block, as the lesson asks.
            Beat::Shield if s.blocked == 0 && to.length() <= 1.9 => Input::default(),
            // Once it has started, the string is finished.
            Beat::Jabs | Beat::Shield if open || (to.length() < 2.2 && matches!(robot.action, Action::Hurt { .. })) => {
                Input::new(Vec2::ZERO, Vec2::ZERO, every(7, b::ATTACK))
            }
            Beat::Walker | Beat::Flyer => s.pilot.act(&m.fight, 0),
            _ => Input::default(),
        };
    }
    let w = &s.walker;
    let p = w.pos;
    let go = |x: f32, z: f32| (Vec2::new(x, z) - flat(p)).normalize_or_zero();
    let far = |x: f32, z: f32| (Vec2::new(x, z) - flat(p)).length();
    let h = p.y + 6.0;
    let (stick, jump) = match s.beat {
        _ if w.grip.is_some() => (w.grip.map_or(Vec2::ZERO, |g| g.way), false),
        Beat::Lab => (go(-0.7, 0.0) * if far(-0.7, 0.0) > 0.3 { 0.6 } else { 0.0 }, false),
        Beat::LabOpen => (go(-6.6, 0.0), false),
        Beat::Outside if !s.key => {
            let falling = !w.grounded && w.vel.y < 0.5;
            if h < 1.25 && w.grounded {
                (go(2.6, 46.2), far(2.6, 46.2) < 2.0)
            } else if h < 2.45 && p.x > 1.0 {
                (
                    go(-0.2, 44.0),
                    w.grounded && far(-0.2, 44.0) < 3.3 || falling && h < 3.0 && p.x < 2.0,
                )
            } else {
                (go(-3.6, 42.0), w.grounded && h < 5.0 && p.x < -0.4 || falling && h < 5.3)
            }
        }
        Beat::Outside if p.y < -0.05 && p.z > 21.0 => (go(0.0, 18.8), false),
        Beat::Outside if p.y < -0.05 => {
            let x = if w.grounded || w.vel.x >= 0.0 { 1.0 } else { -1.0 };
            let back = ((18.8 - p.z) * 2.0).clamp(-0.4, 0.4);
            (Vec2::new(x, back).clamp_length_max(1.0), w.grounded && p.z < 19.3 || w.on_wall())
        }
        Beat::Outside if p.z > 15.5 => (go(0.0, 14.0), !w.grounded && w.vel.y < 0.0),
        Beat::Outside => (go(0.0, -12.2), false),
        _ => (Vec2::ZERO, false),
    };
    let held = s.last.held(b::JUMP);
    let hop = if jump { !held } else { held && w.vel.y > 0.0 };
    Input::new(stick, Vec2::ZERO, every(20, b::ATTACK) | if hop { b::JUMP } else { 0 })
}
