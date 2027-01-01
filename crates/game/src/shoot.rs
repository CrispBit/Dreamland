//! Screenshots without a window, for checking the look from a terminal:
//!
//!   dreamland --shoot DIR fight 200,400,900    bots fighting, one image per listed tick (add `flyer` for that robot)
//!   dreamland --shoot DIR hits                 the moments around the first heavy blows
//!   dreamland --shoot DIR film 300,900         every other tick between two ticks, for a video
//!   dreamland --shoot DIR film 990,1330 third seed=2568    the same from another match: any seed plays out its own way
//!   dreamland --shoot DIR moves third          one image per action, at the moment it hits (or robot, flyer)
//!   dreamland --shoot DIR gait [robot]           the main character walking, running, dashing and stopping, side on
//!   dreamland --shoot DIR charge 190,240 robot one dash attack after another, by the robot (or `third`, `flyer`)
//!   dreamland --shoot DIR tour 150,560         dashing, turning, jumping, falling and a combo, every other tick
//!   dreamland --shoot DIR sky 150,700          the electric moves: out of flight, and the rise
//!   dreamland --shoot DIR ledge 150,460        hanging from the stage, a ledgedash, and climbing a platform
//!   dreamland --shoot DIR orb 150,800 ball     what only Orb does: the wormhole, five jumps, up and down with a wave
//!   dreamland --shoot DIR story 300,2000       the opening, playing itself
//!   dreamland --shoot DIR storyfilm 0,8000     the same, every other tick, for a video. More pairs add more stretches
//!   dreamland --shoot DIR menu
//!
//! Each run also writes DIR/sounds.txt, everything it would have played, for `art/sound/mixdown.py`.
//! Add `--low` to any of them for the least work, and `--boxes` to see what hits and what can be hit.

use crate::binds::{Act, Binds};
use crate::controls::{self, Held};
use crate::{Match, Screen};
use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::time::TimeUpdateStrategy;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use dreamland_engine::quality::{Canvas, Quality};
use dreamland_engine::view::Target;
use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::data::{Throw, move_data};
use dreamland_fight::fighter::flat;
use dreamland_fight::pose::Manner;
use dreamland_fight::{Action, Fighter, Input, Kind, Move, Vec2, Vec3, World, button as b};
use std::time::Duration;

#[derive(Clone, PartialEq)]
enum Show {
    Menu,
    /// Which steps, as ten times the lesson and the step, and whether as a film.
    Training(Vec<u32>, bool),
    Fight(Vec<u32>, bool),
    /// Ticks after each blow to look at.
    Hits(Vec<u32>),
    Moves(Kind),
    /// The main character's steps, side on.
    Gait(Kind),
    Story(Vec<u32>),
    /// A level by itself, visiting everything in it.
    Level(String, Vec<u32>),
}

#[derive(Resource)]
pub struct Plan {
    dir: String,
    show: Show,
    frame: u32,
    taken: usize,
    foe: Kind,
    actions: Vec<(&'static str, Action, u16)>,
    single_move: bool,
    /// Which match of all the matches the bots could play.
    seed: u32,
    /// For the story: where to carry on from, `save=Flyer`.
    save: Option<crate::save::Reached>,
    tour: Option<fn(&World) -> Input>,
    /// The first fighter's bot, when it has to press the keys like anybody else.
    typist: Option<Typist>,
    /// What was pressed, tick by tick.
    pressed: String,
    seen: u32,
    /// Fight tick of the blow being watched.
    blow: u32,
    heard: String,
    /// Frames since the story was over.
    after: u32,
    /// Pictures that are not saved yet.
    waiting: Vec<String>,
    /// Frames since there was nothing more to do.
    leaving: Option<u32>,
}

/// Every other tick from the first number to the second, then from the third to the fourth, and so on.
fn spans(ends: &[u32]) -> Vec<u32> {
    ends.chunks_exact(2).flat_map(|t| (t[0]..t[1]).step_by(2)).collect()
}

const WARMUP: u32 = 400;

impl Plan {
    pub fn from_args() -> Option<Self> {
        let args: Vec<String> = std::env::args()
            .skip(1)
            .filter(|a| a != "--low" && a != "--fps" && a != "--boxes")
            .collect();
        if args.first()? != "--shoot" {
            return None;
        }
        let extra = args.get(3).cloned().unwrap_or_default();
        let ticks = || extra.split(',').filter_map(|s| s.parse().ok()).collect::<Vec<u32>>();
        let show = match args.get(2).map(String::as_str) {
            Some("menu") => Show::Menu,
            Some("training") => Show::Training(ticks(), args.iter().skip(4).any(|a| a == "film")),
            Some("moves") => Show::Moves(match extra.as_str() {
                "robot" => Kind::Robot,
                "flyer" => Kind::Flyer,
                "ball" => Kind::Ball,
                _ => Kind::Third,
            }),
            Some("gait") => Show::Gait(match extra.as_str() {
                "robot" => Kind::Robot,
                "ball" => Kind::Ball,
                _ => Kind::Third,
            }),
            Some("story") => Show::Story(ticks()),
            Some("level") => Show::Level(
                extra.clone(),
                args.get(4)
                    .map_or(vec![], |t| t.split(',').filter_map(|s| s.parse().ok()).collect()),
            ),
            Some("storyfilm") => Show::Story(spans(&ticks())),
            Some("hits") => Show::Hits(vec![1, 6, 14, 24]),
            Some("film" | "keys" | "tour" | "sky" | "ledge" | "charge" | "acts" | "rolls" | "orb") => Show::Fight(spans(&ticks()), true),
            // As a player would see it.
            Some("play" | "guard") => Show::Fight(ticks(), true),
            _ => Show::Fight(ticks(), false),
        };
        let selected = args.iter().find_map(|a| a.strip_prefix("move="));
        let actions = match show {
            Show::Moves(kind) => {
                if !matches!(extra.as_str(), "" | "third" | "ball" | "flyer" | "robot") {
                    eprintln!("Unknown fighter {extra}: use third, robot, flyer or ball");
                    std::process::exit(2);
                }
                let list = actions(kind, selected);
                if list.is_empty() {
                    eprintln!("No such move for {kind:?}: {}", selected.unwrap_or_default());
                    std::process::exit(2);
                }
                list
            }
            _ => vec![],
        };
        let dir = args.get(1)?.clone();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            eprintln!("Cannot create {dir}: {e}");
            std::process::exit(1);
        }
        Some(Self {
            dir,
            actions,
            single_move: selected.is_some(),
            show,
            frame: 0,
            taken: 0,
            blow: 0,
            seen: 0,
            heard: String::new(),
            waiting: vec![],
            leaving: None,
            pressed: String::new(),
            typist: None,
            after: 0,
            tour: match args.get(2).map(String::as_str) {
                Some("tour") => Some(tour),
                Some("sky") => Some(sky),
                Some("ledge") => Some(ledge),
                Some("charge") => Some(charge),
                Some("acts") => Some(acts),
                Some("rolls") => Some(rolls),
                Some("orb") => Some(orb),
                Some("guard") => Some(guard),
                _ => None,
            },
            foe: match args.get(4).map(String::as_str) {
                Some("flyer") => Kind::Flyer,
                Some("third") => Kind::Third,
                Some("ball") => Kind::Ball,
                _ => Kind::Robot,
            },
            save: args.iter().find_map(|a| ron::from_str(a.strip_prefix("save=")?).ok()),
            seed: args.iter().find_map(|a| a.strip_prefix("seed=")?.parse().ok()).unwrap_or(77),
        })
    }

    /// Write down a sound, since nobody is listening.
    pub fn hear(&mut self, what: &str, name: &str, volume: f32, speed: f32) {
        use std::fmt::Write;
        let _ = writeln!(self.heard, "{} {what} {name} {volume:.4} {speed:.4}", self.frame);
    }

    pub fn install(self, app: &mut App) {
        let window = WindowPlugin {
            primary_window: None,
            exit_condition: ExitCondition::DontExit,
            ..default()
        };
        app.insert_resource(bevy::audio::GlobalVolume::new(bevy::audio::Volume::SILENT));
        dreamland_engine::quality::before(app);
        app.add_plugins(DefaultPlugins.set(window).disable::<WinitPlugin>())
            .add_plugins(ScheduleRunnerPlugin::run_loop(Duration::ZERO))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_nanos(16_666_667)));
        let small = matches!(self.show, Show::Moves(_) | Show::Gait(_));
        // Films are many pictures, so they are smaller.
        let (w, h) = match self.show {
            _ if small => (480, 480),
            Show::Story(ref t) if t.len() > 100 => (960, 540),
            _ => (1600, 900),
        };
        let mut image = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
        image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let handle = app.world_mut().resource_mut::<Assets<Image>>().add(image);
        app.insert_resource(Target(handle)).insert_resource(self);
        app.add_systems(PreUpdate, typing.after(bevy::input::InputSystems).run_if(resource_exists::<Match>))
            .add_systems(PostUpdate, typed.run_if(resource_exists::<Match>));
        app.add_systems(Update, run)
            .add_systems(FixedUpdate, hold.in_set(crate::Tick).before(crate::tick));
    }
}

/// A bot at the keyboard: what it wants goes through the keys, and so through all of `controls.rs`.
struct Typist {
    bot: Bot,
    /// The direction keys it holds, and since when.
    way: Held,
    since: u32,
    last: u32,
}

/// The keys that come closest to a stick, on the screen.
fn nearest(stick: Vec2) -> Held {
    if stick.length() < 0.25 {
        return Held::default();
    }
    let mut h = Held::default();
    let d = stick.normalize();
    for (on, a) in [
        (d.x > 0.4, Act::Right),
        (d.x < -0.4, Act::Left),
        (d.y > 0.4, Act::Up),
        (d.y < -0.4, Act::Down),
    ] {
        if on {
            h = h.with(a);
        }
    }
    h
}

#[allow(clippy::too_many_arguments)]
fn typing(mut plan: ResMut<Plan>, m: Res<Match>, eye: Res<crate::camera::Eye>, binds: Res<Binds>, mut keys: ResMut<ButtonInput<KeyCode>>) {
    let Some(t) = &mut plan.typist else { return };
    let w = &m.fight;
    if w.time == t.last {
        return;
    }
    t.last = w.time;
    let i = t.bot.act(w, 0);
    let stick = controls::seen(i.stick(), eye.forward);
    let way = nearest(stick);
    let c = i.cstick();
    let mut held = Held::default();
    for (act, on) in [
        (
            Act::Tilt,
            i.held(b::TILT) || i.held(b::ATTACK) && i.held(b::DOWN) || (0.25..0.7).contains(&stick.length()),
        ),
        (Act::CUp, c.y > 0.6),
        (Act::CDown, c.y < -0.6),
        (Act::CLeft, c.x < -0.6),
        (Act::CRight, c.x > 0.6),
        (Act::Attack, i.held(b::ATTACK)),
        (Act::Special, i.held(b::SPECIAL)),
        (Act::Jump, i.held(b::JUMP)),
        (Act::Shield, i.held(b::SHIELD)),
        (Act::Grab, i.held(b::GRAB)),
        (Act::Down, i.held(b::DOWN)),
    ] {
        if on {
            held = held.with(act);
        }
    }
    // Fingers are not that quick, except when something has to go somewhere.
    if way != t.way && (w.time >= t.since + 6 || held != Held::default()) {
        (t.way, t.since) = (way, w.time);
    }
    let held = held.and(t.way);
    for a in Act::ALL {
        if let Some(k) = binds.keys(a).first() {
            if held.has(a) { keys.press(*k) } else { keys.release(*k) }
        }
    }
}

/// Writes down what was held, where the stick went, where the opponent is, and what came of it.
fn typed(mut plan: ResMut<Plan>, m: Res<Match>, c: Res<controls::Controls>, eye: Res<crate::camera::Eye>) {
    use std::fmt::Write;
    if plan.typist.is_none() {
        return;
    }
    let f = &m.fight.fighters;
    let to = controls::seen(flat(f[1].pos - f[0].pos), eye.forward);
    let keys: Vec<String> = (Act::ALL.into_iter().filter(|a| c.acts.has(*a)))
        .map(|a| format!("{a:?}"))
        .collect();
    let line = format!(
        "{}|{}|{:.3} {:.3}|{:.3} {:.3}|{:?}|{}|{:.0} {:.0}|{} {}",
        m.fight.time,
        keys.join(" "),
        c.screen.x,
        c.screen.y,
        to.x,
        to.y,
        f[0].action,
        f[0].frame,
        f[0].percent,
        f[1].percent,
        f[0].stocks,
        f[1].stocks,
    );
    let _ = writeln!(plan.pressed, "{line}");
}

fn actions(kind: Kind, selected: Option<&str>) -> Vec<(&'static str, Action, u16)> {
    use Move::*;
    let mut out = vec![];
    for &m in Move::ALL {
        if selected.is_some_and(|name| !m.name().eq_ignore_ascii_case(name)) {
            continue;
        }
        let Some(d) = move_data(kind, m) else { continue };
        let air = matches!(m, Nair | Fair | Bair | Uair | Dair | Rush | Rise) || m.sky();
        let pose = |at| (m.name(), Action::Attack { m, air }, at);
        if selected.is_some() && !d.hits.is_empty() {
            for h in d.hits {
                out.push(pose(h.frames.0));
                out.push(pose(h.frames.1));
            }
            out.sort_unstable_by_key(|p| p.2);
            out.dedup_by_key(|p| p.2);
        } else {
            out.push(pose(d.hits.first().map_or(16, |h| h.frames.0)));
        }
    }
    if selected.is_some() {
        return out;
    }
    let others = [
        ("Idle", Action::Idle, 1),
        ("Run", Action::Run, 9),
        ("Air", Action::Air, 9),
        ("Fly", Action::Fly, 30),
        ("Shield", Action::Shield, 20),
        ("Parry", Action::Parry, 6),
        ("Grab", Action::Grab, 8),
        ("Throw", Action::Throwing { t: Throw::Forward }, 13),
        ("Hurt", Action::Hurt { frames: 40, tumble: false }, 6),
        ("Down", Action::Down, 40),
        ("Ledge", Action::Ledge, 30),
    ];
    out.extend(others.into_iter().filter(|o| match o.0 {
        "Fly" => kind.stats().flight.is_some(),
        "Grab" | "Throw" => kind.stats().can_grab,
        _ => true,
    }));
    out
}

const EACH: u32 = 40;
const STEPS: u32 = 160;
/// Name, action, metres a second, ticks between pictures.
const GAITS: [(&str, Action, f32, u32); 7] = [
    ("a-walk", Action::Walk, 1.5, 7),
    ("b-fastwalk", Action::Walk, 3.9, 3),
    ("c-story", Action::Run, 5.6, 4),
    ("d-jog", Action::Run, 6.84, 3),
    ("e-run", Action::Run, 10.1, 3),
    ("f-dash", Action::Dash, 9.4, 2),
    ("g-skid", Action::Skid, 5.0, 2),
];

/// Everything there is to moving, one after another.
fn tour(w: &World) -> Input {
    let (f, o) = (&w.fighters[0], &w.fighters[1]);
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let to = flat(o.pos - f.pos);
    // They start facing each other along Z.
    let ahead = Vec2::new(0.0, to.y.signum());
    let east = Vec2::Y * if t < 285 { -1.0 } else { ahead.y };
    let falling = !f.grounded && f.vel.y < 0.0 && !f.fast_fall && w.time.is_multiple_of(2);
    let down = if falling { b::DOWN } else { 0 };
    let go = |stick: Vec2, buttons: u8| Input::new(stick, Vec2::ZERO, buttons);
    match t {
        0..=44 => go(if (t / 9).is_multiple_of(2) { -east } else { east }, 0),
        45..=74 => go(east, 0),
        75..=108 => go(-east, 0),
        109..=139 => go(Vec2::ZERO, 0),
        // Up, over, and down fast.
        140..=152 => go(east, b::JUMP),
        160..=170 => go(east, b::JUMP),
        171..=214 => go(Vec2::ZERO, down),
        // A short hop into an attack, falling fast.
        215..=216 => go(-east, b::JUMP),
        222 => go(Vec2::ZERO, b::ATTACK),
        217..=250 => go(-east * 0.5, down),
        // Wavedash.
        255..=256 => go(Vec2::ZERO, b::JUMP),
        261 => go(east, b::SHIELD),
        251..=284 => go(Vec2::ZERO, 0),
        // A combo: kick up, follow, kick up again, for as long as it keeps landing.
        _ if !f.grounded => {
            let up = o.pos.y - f.pos.y;
            let near = to.length() < 1.3 && (0.3..2.2).contains(&up) && w.time.is_multiple_of(2);
            let c = if near && !o.grounded { Vec2::Y } else { Vec2::ZERO };
            let btn = if o.grounded || matches!(f.action, Action::Attack { .. }) {
                down
            } else {
                0
            };
            Input::new((to * 1.5).clamp_length_max(1.0), c, btn)
        }
        _ if !o.grounded && o.pos.y > 0.9 => go((to * 1.5).clamp_length_max(1.0), if w.time % 6 < 4 { b::JUMP } else { 0 }),
        _ if to.length() > 2.6 => go(to.normalize(), 0),
        _ if to.length() > 1.15 || to.normalize_or_zero().dot(f.facing) < 0.8 => go(
            if f.action == Action::Idle {
                to.normalize_or_zero()
            } else {
                Vec2::ZERO
            },
            0,
        ),
        _ => go(
            dreamland_fight::world::up(w.line),
            if w.time.is_multiple_of(2) { b::ATTACK | b::TILT } else { 0 },
        ),
    }
}

/// Each electric move at the opponent: take off, close in, strike.
fn sky(w: &World) -> Input {
    let (f, o) = (&w.fighters[0], &w.fighters[1]);
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let (n, t) = (t / 110, t % 110);
    let to = flat(o.pos - f.pos);
    let near = to.normalize_or_zero() * ((to.length() - 0.8) * 0.8).clamp(0.0, 1.0);
    let go = |stick: Vec2, c: Vec2, buttons: u8| Input::new(stick, c, buttons);
    if n == 0 {
        // The rise, from right beside them.
        return match t {
            _ if to.length() > 1.2 && f.grounded && matches!(f.action, Action::Idle | Action::Dash | Action::Run | Action::Skid) => go(
                if to.length() > 2.4 || f.action == Action::Idle {
                    to.normalize()
                } else {
                    Vec2::ZERO
                },
                Vec2::ZERO,
                0,
            ),
            _ if f.grounded && t < 80 => go(
                to.normalize_or_zero() * 0.4,
                Vec2::ZERO,
                b::JUMP | if t % 4 < 2 { b::SPECIAL } else { 0 },
            ),
            _ => Input::default(),
        };
    }
    let hit = t == 6;
    let (c, down, stick) = match n {
        1 => (Vec2::ZERO, 0, Vec2::ZERO),
        2 => (Vec2::ZERO, 0, to.normalize_or_zero()),
        3 => (Vec2::Y, 0, Vec2::ZERO),
        _ => (Vec2::ZERO, b::DOWN, Vec2::ZERO),
    };
    match t {
        0..=5 => go(Vec2::ZERO, Vec2::ZERO, b::JUMP | if t % 2 == 0 { b::DOWN } else { 0 }),
        6..=60 => go(
            if hit { stick } else { near },
            if hit { c } else { Vec2::ZERO },
            b::JUMP | if hit { b::ATTACK | down } else { 0 },
        ),
        _ => Input::default(),
    }
}

/// One dash attack after another.
fn charge(w: &World) -> Input {
    let (f, o) = (&w.fighters[0], &w.fighters[1]);
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let to = flat(o.pos - f.pos);
    let go = |stick: Vec2, buttons: u8| Input::new(stick, Vec2::ZERO, buttons);
    match f.action {
        Action::Dash if f.can_dash_attack() && f.facing.dot(to) > 0.0 && to.length() < 2.5 => go(Vec2::ZERO, b::ATTACK),
        _ if t % 150 < 35 && to.length() < 3.2 => go(-to.normalize(), 0),
        _ if t % 150 >= 40 && o.grounded && to.length() > 3.0 => go(to.normalize() * 0.6, 0),
        _ if t % 150 >= 40 && f.action != Action::Dash && o.grounded => go(to.normalize(), 0),
        _ => Input::default(),
    }
}

/// How long each of `acts` has.
const ACT: u32 = 70;

/// Jumps every way and then each plain attack, one after another, at nobody.
fn acts(w: &World) -> Input {
    let f = &w.fighters[0];
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let (n, t) = (t / ACT, t % ACT);
    let (ahead, side) = (f.facing, |x: f32| f.facing * x);
    let go = |stick: Vec2, c: Vec2, buttons: u8| Input::new(stick, c, buttons);
    let hop = |c: Vec2, air: u8| match t {
        0..=11 => go(Vec2::ZERO, Vec2::ZERO, b::JUMP),
        14..=15 => go(Vec2::ZERO, c, air),
        _ => Input::default(),
    };
    let still = |stick: Vec2, c: Vec2, buttons: u8| if t < 2 { go(stick, c, buttons) } else { Input::default() };
    match n {
        // Ahead, back, and straight up.
        0 | 1 if t < 34 => go(side(if n == 0 { 1.0 } else { -1.0 }), Vec2::ZERO, if t < 12 { b::JUMP } else { 0 }),
        2 => hop(Vec2::ZERO, 0),
        3 if t < 2 || (14..16).contains(&t) || (28..30).contains(&t) => go(Vec2::ZERO, Vec2::ZERO, b::ATTACK),
        4 => still(ahead * 0.5, Vec2::ZERO, b::ATTACK),
        5 => still(Vec2::ZERO, Vec2::Y, b::TILT),
        6 if t < 14 => go(Vec2::ZERO, Vec2::ZERO, b::DOWN | if t > 10 { b::ATTACK } else { 0 }),
        // Off the platform if he was on one, so once more on the floor.
        6 if (40..46).contains(&t) => go(Vec2::ZERO, Vec2::ZERO, b::DOWN | if t > 43 { b::ATTACK } else { 0 }),
        // The slow ones may not be done with the last one yet.
        7 if (14..16).contains(&t) => go(Vec2::ZERO, w.side(ahead), 0),
        8 => still(Vec2::ZERO, Vec2::Y, 0),
        9 => still(Vec2::ZERO, Vec2::NEG_Y, 0),
        10 => hop(Vec2::ZERO, b::ATTACK),
        11 => hop(w.side(ahead), 0),
        12 => hop(w.side(-ahead), 0),
        13 => hop(Vec2::Y, 0),
        14 => hop(Vec2::NEG_Y, 0),
        15 if (15..20).contains(&t) => go(ahead, Vec2::ZERO, 0),
        15 if t == 20 => go(Vec2::ZERO, Vec2::ZERO, b::ATTACK),
        _ => Input::default(),
    }
}

/// A roll ahead and one back, then techs: on the spot, ahead and back. `hold` has him launched for those.
fn rolls(w: &World) -> Input {
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let (n, t) = (t / 60, t % 60);
    let ahead = Vec2::NEG_Y;
    let stick = match n {
        0 | 3 => ahead,
        1 | 4 => -ahead,
        _ => Vec2::ZERO,
    };
    match (n, t) {
        (0 | 1, 6..=9) => Input::new(Vec2::ZERO, Vec2::ZERO, b::SHIELD),
        (0 | 1, 10..=12) => Input::new(stick, Vec2::ZERO, b::SHIELD),
        (2..=4, 4..=20) => Input::new(stick, Vec2::ZERO, if t < 7 { b::SHIELD } else { 0 }),
        _ => Input::default(),
    }
}

/// What is Orb's own: somebody through the wormhole ahead, back and up, every jump there is, and the hammer.
fn orb(w: &World) -> Input {
    let (f, o) = (&w.fighters[0], &w.fighters[1]);
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let (n, t) = (t / 160, t % 160);
    let to = flat(o.pos - f.pos);
    let way = to.normalize_or(f.facing);
    let go = |stick: Vec2, c: Vec2, buttons: u8| Input::new(stick, c, buttons);
    let still = Vec2::ZERO;
    match n {
        0..=2 => match f.action {
            Action::Throwing { .. } if n == 0 => go(f.facing, still, 0),
            Action::Throwing { .. } if n == 1 => go(-f.facing, still, 0),
            Action::Throwing { .. } => go(still, Vec2::Y, 0),
            Action::Attack { .. } if t < 110 => go(still, still, b::SPECIAL),
            _ if t < 90 && to.length() > 3.4 => go(way, still, 0),
            _ if t < 90 && f.grounded && o.grounded => go(way * 0.3, still, if t % 2 == 0 { b::SPECIAL } else { 0 }),
            _ => Input::default(),
        },
        3 if t < 100 => go(way * 0.3, still, if t % 17 < 9 { b::JUMP } else { 0 }),
        4 if t < 30 && to.length() > 2.2 => go(way, still, 0),
        4 if (30..32).contains(&t) => go(still, still, b::JUMP | b::SPECIAL),
        _ => Input::default(),
    }
}

/// Holds a shield until it is worn out, and so does the other: how it fits, and what looks out at last.
fn guard(w: &World) -> Input {
    Input::new(Vec2::ZERO, Vec2::ZERO, if w.time > 160 { b::SHIELD } else { 0 })
}

/// Off the edge and back over it, then up onto a platform by its edge.
fn ledge(w: &World) -> Input {
    let f = &w.fighters[0];
    let Some(t) = w.time.checked_sub(150) else {
        return Input::default();
    };
    let inward = Vec2::NEG_Y;
    let go = |stick: Vec2, buttons: u8| Input::new(stick, Vec2::ZERO, buttons);
    match t {
        // It grabs by itself. Let go, jump back over the edge and air dodge onto the floor.
        0..=69 => Input::default(),
        70 => go(-inward, 0),
        72 => go(inward, b::JUMP),
        78 => go(inward, b::SHIELD | b::DOWN),
        73..=84 => go(inward, 0),
        85..=159 => Input::default(),
        // A platform wants to be pushed toward.
        _ if f.grounded && f.pos.y > 1.0 => Input::default(),
        160..=161 => go(Vec2::ZERO, b::JUMP),
        162..=174 => Input::default(),
        _ if f.action == Action::Ledge && f.frame < 40 => Input::default(),
        _ => go(inward * 0.9, 0),
    }
}

/// Put the first fighter into each action in turn.
fn hold(plan: Res<Plan>, mut m: ResMut<Match>) {
    if let Some(script) = plan.tour {
        m.lead = Some(script(&m.fight));
        if script as usize == guard as fn(&World) -> Input as usize {
            m.puppet = m.lead;
            if m.fight.time == 150 {
                for (i, f) in m.fight.fighters.iter_mut().enumerate() {
                    let side = if i == 0 { 1.0 } else { -1.0 };
                    *f = Fighter::new(f.kind, Vec3::new(0.0, 0.0, side * 1.3), Vec2::new(0.0, -side));
                    f.grounded = true;
                }
            }
        }
        if script as usize == rolls as fn(&World) -> Input as usize {
            let n = m.fight.time.saturating_sub(150);
            if m.fight.time >= 150 && n.is_multiple_of(60) {
                let f = &mut m.fight.fighters[0];
                *f = Fighter::new(f.kind, Vec3::new(0.0, 0.0, 3.0), Vec2::NEG_Y);
                if n >= 120 {
                    // Just before the floor.
                    f.pos.y = 1.4;
                    f.grounded = false;
                    f.knock = Vec3::new(0.0, -0.02, if n >= 240 { -0.08 } else { 0.08 });
                    f.action = Action::Hurt { frames: 40, tumble: true };
                }
            }
        }
        if script as usize == sky as fn(&World) -> Input as usize {
            let n = m.fight.time.saturating_sub(150);
            m.fight.fighters[0].energy = 60.0;
            if n >= 110 && n.is_multiple_of(110) {
                // Already in the air beside them, where the move is meant to be used.
                let (up, back) = [(0.5, 0.9), (0.6, 2.6), (0.4, 0.8), (2.4, 0.9)][(n as usize / 110 - 1).min(3)];
                let [f, o] = &mut m.fight.fighters;
                *o = Fighter::new(o.kind, Vec3::new(0.0, 0.0, -1.0), Vec2::Y);
                *f = Fighter::new(f.kind, o.pos + Vec3::new(0.0, up, back), Vec2::NEG_Y);
                f.grounded = false;
                f.action = Action::Fly;
                m.fight.fighters[1].percent = 30.0;
            }
        }
        if script as usize == ledge as fn(&World) -> Input as usize {
            let time = m.fight.time;
            let stage = m.fight.fighters[0].arena.clone();
            let p = stage.platforms[0];
            let [f, o] = &mut m.fight.fighters;
            if time == 150 {
                *o = Fighter::new(o.kind, Vec3::new(0.0, 0.0, 6.0 - stage.radius), Vec2::Y);
                *f = Fighter::new(f.kind, Vec3::new(0.0, 0.6, stage.radius + 0.7), Vec2::NEG_Y);
                f.grounded = false;
                f.action = Action::Air;
            } else if time == 310 {
                *f = Fighter::new(f.kind, p.at.with_y(0.0) + Vec3::Z * (p.radius + 0.7), Vec2::NEG_Y);
            }
        }
        if m.fight.time == 150 {
            // Hurt enough to be kicked off its feet.
            m.fight.fighters[1].percent = 30.0;
        }
        return;
    }
    if matches!(plan.show, Show::Gait(_)) {
        m.paused = true;
        let n = plan.frame.saturating_sub(WARMUP);
        let Some((_, action, speed, _)) = GAITS.get((n / STEPS) as usize) else {
            return;
        };
        let f = &mut m.fight.fighters[0];
        f.action = if n % STEPS < STEPS - 60 { Action::Idle } else { *action };
        f.frame = (n % STEPS).saturating_sub(STEPS - 60) as u16;
        if *action == Action::Run {
            f.action = Action::Run;
        }
        f.pos = Vec3::ZERO;
        f.facing = Vec2::X;
        f.vel = if f.action == Action::Idle {
            Vec3::ZERO
        } else {
            Vec3::X * *speed / 60.0
        };
        f.prev = f.pos;
        f.pose(Manner::Ready);
        m.fight.fighters[1].pos = Vec3::new(60.0, 0.0, 0.0);
        return;
    }
    let Show::Moves(_) = plan.show else { return };
    m.paused = true;
    let n = plan.frame.saturating_sub(WARMUP);
    let Some((_, action, at)) = plan.actions.get((n / EACH) as usize) else {
        return;
    };
    // Keep the previous pose for the swept hitboxes while the camera settles.
    let Some(left) = (EACH - 12).checked_sub(n % EACH) else { return };
    let f = &mut m.fight.fighters[0];
    if n.is_multiple_of(EACH) {
        *f = Fighter::new(f.kind, Vec3::ZERO, Vec2::X);
    }
    f.action = *action;
    f.grounded = !matches!(action, Action::Attack { air: true, .. } | Action::Air | Action::Fly | Action::Ledge);
    f.pos = Vec3::new(0.0, if f.grounded { 0.0 } else { 0.3 }, 0.0);
    f.vel = if matches!(action, Action::Fly | Action::Run) {
        Vec3::X * 0.2
    } else {
        Vec3::ZERO
    };
    f.prev = f.pos;
    let target = at.saturating_sub(left as u16);
    for frame in (f.frame + 1).min(target)..=target {
        f.frame = frame;
        f.pose(Manner::Ready);
    }
    f.ecb = dreamland_fight::ecb::Ecb::of(f);
    m.fight.fighters[1].pos = Vec3::new(60.0, 0.0, 0.0);
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn run(
    mut plan: ResMut<Plan>,
    target: Res<Target>,
    m: Option<Res<Match>>,
    story: Option<Res<crate::story::Story>>,
    roam: Option<Res<crate::roam::Roam>>,
    mut eye: ResMut<crate::camera::Eye>,
    mut quality: ResMut<Quality>,
    mut next: ResMut<NextState<Screen>>,
    mut hud: Query<&mut Visibility, (With<Node>, Without<ChildOf>, Without<Canvas>)>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    plan.frame += 1;
    let frame = plan.frame;
    plan.waiting.retain(|p| !std::fs::exists(p).unwrap_or(true));
    if let Some(since) = plan.leaving {
        // Saving takes a moment.
        if plan.waiting.is_empty() {
            exit.write(AppExit::Success);
        } else if since > 600 {
            error!("Screenshots not saved: {:?}", plan.waiting);
            exit.write(AppExit::error());
        }
        plan.leaving = Some(since + 1);
        return;
    }
    let (dir, show) = (plan.dir.clone(), plan.show.clone());
    let mut heard = String::new();
    let mut taken = vec![];
    let mut shot = |commands: &mut Commands, name: String| {
        heard += &format!("{frame} shot {name} 0 0\n");
        let path = format!("{dir}/{name}.png");
        // One from before would look as if it were this one.
        let _ = std::fs::remove_file(&path);
        commands
            .spawn(Screenshot::image(target.0.clone()))
            .observe(save_to_disk(path.clone()));
        taken.push(path);
    };
    let mut done = false;
    match &show {
        // Each lesson asked for is shown being done.
        Show::Training(all, film) => {
            let long = if *film { 330 } else { 130 };
            let now = frame.saturating_sub(WARMUP);
            let (i, t) = ((now / long) as usize, now % long);
            match all.get(i) {
                Some(n) if t == 0 && frame >= WARMUP => {
                    let (lesson, step) = ((n / 10) as usize, (n % 10) as usize);
                    let (t, m) = crate::training::Training::pose(lesson, step, true);
                    commands.insert_resource(t);
                    commands.insert_resource(m);
                    // Set again, it would be left and entered anew.
                    if i == 0 {
                        next.set(Screen::Fight);
                    }
                }
                Some(n) if *film && t % 2 == 0 => shot(&mut commands, format!("lesson-{n}-{t:03}")),
                Some(n) if !film && [70, 120].contains(&t) => shot(&mut commands, format!("lesson-{n}-{t}")),
                None if t == 1 => {
                    commands.queue(|w: &mut bevy::prelude::World| {
                        w.resource_scope(|w, mut t: Mut<crate::training::Training>| t.open(&mut w.resource_mut::<Match>()));
                    });
                }
                None if t == 30 => shot(&mut commands, "lessons".into()),
                None => done = t > 90,
                _ => {}
            }
        }
        Show::Menu => {
            if frame == WARMUP {
                shot(&mut commands, "menu".into());
            }
            // Less of everything while it runs, and all of it again.
            if frame == WARMUP + 10 {
                *quality = Quality::LOW;
                commands.insert_resource(crate::graphics::Graphics::default());
            }
            if frame == WARMUP + 310 {
                *quality = Quality::HIGH;
            }
            if frame == WARMUP + 605 {
                crate::graphics::close(&mut commands);
            }
            if frame == WARMUP + 610 {
                commands.insert_resource(crate::pads::pose(7, false, None));
            }
            if frame == WARMUP + 660 {
                commands.insert_resource(crate::pads::pose(
                    4,
                    false,
                    Some((crate::binds::Press::Key(KeyCode::KeyG), Vec2::new(858.0, 218.0))),
                ));
            }
            if frame == WARMUP + 700 {
                commands.insert_resource(crate::pads::pose(9, true, None));
                commands.queue(|w: &mut bevy::prelude::World| {
                    let mut b = w.resource_mut::<crate::binds::Binds>();
                    b.cube = true;
                });
            }
            if frame == WARMUP + 735 {
                let mut page = crate::pads::pose(8, false, None);
                page.box_page = true;
                commands.insert_resource(page);
            }
            if frame == WARMUP + 760 || frame == WARMUP + 800 {
                commands.remove_resource::<crate::pads::Pads>();
                let (page, saves) = crate::save::pose(if frame == WARMUP + 760 { 0 } else { 2 }, frame == WARMUP + 800);
                commands.insert_resource(page);
                commands.insert_resource(saves);
            }
            if [300, 600, 640, 680, 730, 750, 790, 830].contains(&(frame - WARMUP.min(frame))) {
                shot(&mut commands, format!("menu-{}", frame - WARMUP));
            }
            done = frame > WARMUP + 900;
        }
        Show::Hits(after) => {
            if frame == WARMUP {
                let mut m = Match::new(
                    [Kind::Third, plan.foe],
                    [Some(Bot::new(Level::Hard, plan.seed)), Some(Bot::new(Level::Normal, 5))],
                );
                m.as_player = true;
                commands.insert_resource(m);
                next.set(Screen::Fight);
            }
            if let Some(m) = &m {
                let now = m.fight.time;
                let heavy = m
                    .fight
                    .events
                    .iter()
                    .any(|e| matches!(e, dreamland_fight::Event::Hit { knock, .. } if *knock > 70.0));
                if heavy && now > plan.blow + 60 {
                    plan.blow = now;
                }
                if plan.blow > 0 && after.iter().any(|a| plan.blow + a == now) && plan.seen != now {
                    plan.seen = now;
                    shot(&mut commands, format!("hit-{:05}-{:02}", plan.blow, now - plan.blow));
                    plan.taken += 1;
                }
                done = (plan.taken >= 28 || m.over > 100) && frame.is_multiple_of(150);
            }
        }
        Show::Fight(ticks, play) => {
            // Near enough to see where the feet are.
            if let Some(m) = &m
                && std::env::args().any(|a| a == "close")
            {
                let f = &m.fight.fighters[0];
                let side = dreamland_fight::world::up(m.fight.line);
                let at = Vec3::new(f.pos.x, f.pos.y + 0.85, f.pos.z);
                eye.hold = true;
                eye.look(at - Vec3::new(side.x, -0.06, side.y) * 3.6, at);
                hud.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
            }
            let now = m.as_ref().map_or(0, |m| m.fight.time);
            if let Some(t) = ticks.get(plan.taken) {
                if m.is_some() && now >= *t {
                    shot(&mut commands, format!("fight-{t:05}"));
                    plan.taken += 1;
                }
            } else {
                done = plan.frame.is_multiple_of(150);
            }
            if frame == WARMUP {
                let mine = Bot::new(Level::Hard, plan.seed);
                let level = if plan.tour.is_some() { Level::Dummy } else { Level::Normal };
                let charging = std::env::args()
                    .nth(3)
                    .is_some_and(|a| a == "charge" || a == "orb" || (a == "acts" || a == "rolls") && plan.foe != Kind::Third);
                let kinds = match plan.foe {
                    Kind::Third if charging => [Kind::Third, Kind::Robot],
                    k if charging => [k, Kind::Third],
                    k => [Kind::Third, k],
                };
                let mut m = Match::new(kinds, [Some(mine), Some(Bot::new(level, 5))]);
                m.as_player = *play;
                if std::env::args().nth(3).is_some_and(|a| a == "keys") {
                    plan.typist = m.bots[0].take().map(|bot| Typist {
                        bot,
                        way: default(),
                        since: 0,
                        last: 0,
                    });
                }
                let on = std::env::args().find_map(|a| a.strip_prefix("on=").map(String::from));
                if let Some(on) = on {
                    // Another stage: `on=practice`.
                    commands.queue(move |w: &mut bevy::prelude::World| {
                        let arena = crate::arena::enter(&mut w.resource_mut::<dreamland_engine::place::Places>(), &on);
                        let arena = arena.expect("a stage");
                        w.insert_resource(Match::at(arena, m.fight.fighters.each_ref().map(|f| f.kind), m.bots));
                    });
                } else {
                    commands.insert_resource(m);
                }
                next.set(Screen::Fight);
            }
        }
        Show::Story(ticks) => {
            if frame == WARMUP {
                if let Some(at) = plan.save {
                    commands.insert_resource(crate::save::carry_on(at));
                }
                next.set(Screen::Story);
            }
            if let Some(s) = &story
                && ticks.get(plan.taken).is_some_and(|t| s.clock >= *t)
            {
                shot(&mut commands, format!("story-{:05}-{:?}", s.clock, s.beat));
                plan.taken += 1;
            }
            // After the story comes the menu. Quitting while the driver still prepares it would crash.
            plan.after = if story.is_none() && frame > WARMUP + 100 {
                plan.after + 1
            } else {
                0
            };
            done = plan.after > 200 || (plan.taken == ticks.len() && frame.is_multiple_of(150));
        }
        Show::Level(name, ticks) => {
            if frame == WARMUP {
                commands.insert_resource(crate::roam::Wanted(name.clone()));
                commands.run_system_cached(crate::start);
            }
            let now = roam.as_ref().map(|r| r.clock).or(m.as_ref().map(|m| m.fight.time)).unwrap_or(0);
            if ticks.get(plan.taken).is_some_and(|t| now >= *t) {
                shot(&mut commands, format!("level-{now:05}"));
                plan.taken += 1;
            }
            done = plan.taken == ticks.len() && frame.is_multiple_of(150);
        }
        Show::Gait(kind) => {
            if frame == WARMUP - 20 {
                commands.insert_resource(Match::new([*kind, Kind::Robot], [None, None]));
                next.set(Screen::Fight);
            }
            hud.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
            eye.hold = true;
            eye.look(Vec3::new(0.0, 1.15, 3.6), Vec3::new(0.0, 0.98, 0.0));
            let n = frame.saturating_sub(WARMUP);
            if frame >= WARMUP
                && let Some((name, _, _, gap)) = GAITS.get((n / STEPS) as usize)
            {
                let at = n % STEPS;
                if at > STEPS - 60 && at <= STEPS - 60 + gap * 8 && at.is_multiple_of(*gap) {
                    shot(&mut commands, format!("{name}-{at:03}"));
                }
            }
            done = n > STEPS * GAITS.len() as u32 + 60;
        }
        Show::Moves(kind) => {
            if frame == WARMUP - 20 {
                commands.insert_resource(Match::new([*kind, Kind::Robot], [None, None]));
                next.set(Screen::Fight);
            }
            hud.iter_mut().for_each(|mut v| *v = Visibility::Hidden);
            eye.hold = true;
            eye.look(Vec3::new(0.15, 1.2, 3.4), Vec3::new(0.15, 1.15, 0.0));
            let list = &plan.actions;
            let n = frame.saturating_sub(WARMUP);
            if frame >= WARMUP
                && n % EACH == EACH - 2
                && let Some((name, _, at)) = list.get((n / EACH) as usize)
            {
                if m.as_ref().is_none_or(|m| m.fight.fighters[0].frame != *at) {
                    error!("Preview missed {name} frame {at}");
                    exit.write(AppExit::error());
                    return;
                }
                let file = if plan.single_move {
                    format!("{kind:?}-{name}-{at:03}")
                } else {
                    format!("{:02}-{name}", n / EACH)
                };
                shot(&mut commands, file);
            }
            done = n > EACH * list.len() as u32 + 20;
        }
    }
    plan.heard += &heard;
    plan.waiting.extend(taken);
    if done {
        if plan.typist.is_some() {
            let _ = std::fs::write(format!("{dir}/keys.txt"), &plan.pressed);
        }
        if let Err(e) = std::fs::write(format!("{dir}/sounds.txt"), &plan.heard) {
            warn!("no list of sounds: {e}");
        }
        plan.leaving = Some(0);
    }
}
