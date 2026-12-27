//! Any level by itself, to try it out: `--level NAME`. Walk about, open its doors, go through its
//! exits and fight in its rings. It is read again whenever it is exported.

use crate::camera::{Eye, Orbit};
use crate::controls::Controls;
use crate::hud;
use crate::part::Foe;
use crate::rig::{Actor, Cast, Look};
use crate::sound::Play;
use crate::{Match, Screen, walk};
use bevy::prelude::*;
use dreamland_engine::level::Level;
use dreamland_engine::level::live::News;
use dreamland_engine::level::part::Ring;
use dreamland_engine::level::walk::{Walker, Wings};
use dreamland_engine::place::{Feet, Places, Reloaded};
use dreamland_fight::bot::Bot;
use dreamland_fight::{Arena, Input, Kind, button as b};
use std::collections::VecDeque;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Roam), begin)
        .add_systems(OnExit(Screen::Roam), end)
        .add_systems(FixedUpdate, go.run_if(resource_exists::<Roam>).before(crate::tick))
        .add_systems(First, over.run_if(resource_exists::<Roam>))
        .add_systems(Update, (reloaded, notes, leave).run_if(resource_exists::<Roam>));
}

/// The level to start in.
#[derive(Resource, Clone)]
pub struct Wanted(pub String);

#[derive(Resource)]
pub struct Roam {
    walker: Walker,
    orbit: Orbit,
    pub clock: u32,
    /// The ring they are fighting in.
    ring: Option<usize>,
    last: Input,
    /// What has happened, newest last, and how long ago.
    notes: VecDeque<(String, u32)>,
    /// Goes round to everything by itself, for pictures.
    tour: Option<Tour>,
}

struct Tour {
    stops: Vec<Vec3>,
    age: u32,
    /// A flight over the level instead.
    fly: bool,
}

#[derive(Component)]
struct Notes;

impl Roam {
    fn note(&mut self, s: impl Into<String>) {
        let s = s.into();
        info!("level: {s}");
        self.notes.push_back((s, 0));
        if self.notes.len() > 6 {
            self.notes.pop_front();
        }
    }

    /// Somebody who stands there. Whoever has the gloves can fly.
    fn walker(pos: Vec3, facing: Vec2) -> Walker {
        let mut w = Walker::new(pos, facing);
        w.wings = Wings::up_to(pos.y + 16.0);
        w
    }

    /// Stand at a spot.
    fn put(&mut self, places: &Places, spot: &str, eye: &mut Eye) {
        let s = places.live().spot(spot);
        self.walker = Self::walker(s.pos + Vec3::Y * 0.02, s.facing);
        self.orbit = Orbit::behind(s.facing);
        eye.cut();
    }

    /// Say what is wrong with the level, on screen.
    fn complain(&mut self, level: &Level) {
        for p in level.check() {
            self.note(format!("! {p}"));
        }
    }
}

fn begin(
    wanted: Res<Wanted>,
    mut places: ResMut<Places>,
    mut eye: ResMut<Eye>,
    shoot: Option<Res<crate::shoot::Plan>>,
    mut next: ResMut<NextState<Screen>>,
    mut commands: Commands,
) {
    match places.open(&wanted.0) {
        Ok(p) => places.go(p),
        Err(e) => {
            error!("{e}");
            next.set(Screen::Menu);
            return;
        }
    }
    let mut r = Roam {
        walker: Roam::walker(Vec3::ZERO, Vec2::NEG_Y),
        orbit: Orbit::behind(Vec2::NEG_Y),
        clock: 0,
        ring: None,
        last: default(),
        notes: default(),
        tour: shoot.map(|_| Tour {
            stops: places.level().things.iter().rev().map(|t| t.pos).collect(),
            age: 0,
            fly: std::env::args().any(|a| a == "fly"),
        }),
    };
    r.put(&places, "start", &mut eye);
    r.complain(places.level());
    commands.insert_resource(r);
    commands.insert_resource(Cast::default());
    commands
        .spawn((
            DespawnOnExit(Screen::Roam),
            Node {
                position_type: PositionType::Absolute,
                left: vh(3),
                top: vh(3),
                ..default()
            },
        ))
        .with_child((Notes, hud::text("", 2.0, Color::srgb(0.8, 0.92, 1.0))));
}

fn end(mut commands: Commands, mut places: ResMut<Places>, mut feet: ResMut<Feet>) {
    commands.remove_resource::<Roam>();
    commands.insert_resource(Cast::default());
    feet.0.clear();
    places.keep(&[]);
}

fn leave(keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, mut next: ResMut<NextState<Screen>>) {
    let (.., start) = crate::menu::pressed(&keys, &pads);
    if start {
        next.set(Screen::Menu);
    }
}

/// Carry on from where you stood, unless something is there now.
fn reloaded(mut news: MessageReader<Reloaded>, mut r: ResMut<Roam>, places: Res<Places>, mut eye: ResMut<Eye>) {
    if !news.read().any(|n| n.0 == places.here()) {
        return;
    }
    r.note("read again");
    r.ring = None;
    let level = places.level();
    if !r.walker.free(level) {
        r.put(&places, "start", &mut eye);
    }
    r.complain(level);
}

fn notes(r: Res<Roam>, mut text: Single<&mut Text, With<Notes>>) {
    let all: Vec<&str> = r.notes.iter().filter(|n| n.1 < 480).map(|n| n.0.as_str()).collect();
    text.set_if_neq(Text(all.join("\n")));
}

/// Walk on from where a fight left you. Between frames, when nothing is using the match.
fn over(
    m: Option<Res<Match>>,
    mut r: ResMut<Roam>,
    pad: Res<Controls>,
    mut places: ResMut<Places>,
    mut eye: ResMut<Eye>,
    huds: Query<Entity, With<hud::Hud>>,
    mut commands: Commands,
) {
    let Some(m) = m.filter(|m| m.over > 130) else { return };
    let f = &m.fight.fighters[0];
    r.walker = Roam::walker(f.pos.with_y(0.02), f.facing);
    r.orbit = Orbit::from(&eye);
    r.last = pad.peek();
    let won = m.fight.winner == Some(0);
    r.note(if won { "won" } else { "lost" });
    if let Some(ring) = r.ring.take().filter(|_| won) {
        places.live_mut().won(ring);
    }
    eye.swing();
    commands.remove_resource::<Match>();
    huds.iter().for_each(|e| commands.entity(e).despawn());
}

#[allow(clippy::too_many_arguments)]
fn go(
    mut r: ResMut<Roam>,
    mut places: ResMut<Places>,
    mut pad: ResMut<Controls>,
    mut eye: ResMut<Eye>,
    mut cast: ResMut<Cast>,
    mut feet: ResMut<Feet>,
    m: Option<Res<Match>>,
    art: Res<hud::Art>,
    mut sounds: MessageWriter<Play>,
    mut commands: Commands,
) {
    if !places.drawn() {
        return;
    }
    let r = &mut *r;
    r.clock += 1;
    r.notes.iter_mut().for_each(|n| n.1 += 1);
    if let Some(m) = m {
        feet.0 = m.fight.fighters.iter().map(|f| f.pos).collect();
        return;
    }
    let mut input = pad.take();
    let look = pad.looked();
    if let Some(t) = &mut r.tour {
        input = if t.fly { flight(r.clock) } else { t.lead(&mut r.walker, r.clock) };
    }
    let jump = input.held(b::JUMP) && !r.last.held(b::JUMP);
    r.last = input;
    r.walker.wings.sink = input.held(b::SHIELD);
    let flew = r.walker.wings.on;
    r.walker.step(places.level(), input.stick(), jump, input.held(b::JUMP));
    if r.walker.wings.on && !flew {
        sounds.write(Play::new("fly_start"));
    }
    for n in places.live_mut().step(r.walker.pos) {
        match n {
            News::Event(e) => r.note(format!("event: {e}")),
            News::Taken(t) => {
                sounds.write(Play::new("key"));
                r.note(format!("took: {t}"));
            }
            News::Opened(d) => r.note(format!("opened: {d}")),
            News::Reset(spot) => {
                r.note(format!("back to: {spot}"));
                r.put(&places, &spot, &mut eye);
            }
            News::Exit(to) => {
                let from = places.here();
                match places.open(&to.level) {
                    Ok(p) => {
                        places.go(p);
                        places.keep(&[p]);
                        if p != from {
                            r.complain(places.level());
                        }
                        r.note(format!("into: {}", to.level));
                        r.put(&places, &to.spot, &mut eye);
                    }
                    Err(e) => r.note(format!("! {e}")),
                }
                break;
            }
            News::Ring(i) => {
                let t = &places.level().things[i];
                let at = t.pos;
                let (Some(ring), Some(foe)) = (t.part::<Ring>(), t.part::<Foe>()) else {
                    continue;
                };
                r.ring = Some(i);
                // Fights are always in the middle of the world, so bring the ring there.
                let by = places.centre(at);
                r.walker.pos += by;
                eye.shift(by);
                if let Some(t) = &mut r.tour {
                    t.stops.iter_mut().for_each(|s| *s += by);
                }
                let me = r.tour.is_some().then(|| Bot::new(dreamland_fight::bot::Level::Hard, 7));
                let mut m = Match::at(
                    Arena::ring(ring.radius),
                    [Kind::Third, foe.kind()],
                    [me, Some(Bot::new(foe.skill(), r.clock | 1))],
                );
                m.as_player = true;
                m.record = false;
                m.fight.meet(r.walker.pos.xz(), eye.forward);
                m.settle = 40;
                commands.insert_resource(m);
                hud::spawn(&mut commands, &art, Screen::Roam);
                eye.swing();
                eye.hold = false;
                return;
            }
        }
    }
    feet.0 = vec![r.walker.pos];
    eye.hold = true;
    let w = &r.walker;
    let mut you = Actor {
        slope: if w.grounded { places.level().slope(w.pos) } else { Vec2::ZERO },
        ..Actor::calm(Look::Third { gloves: true }, walk::fighter(w, r.clock))
    };
    you.f.hitlag = 0;
    cast.actors = vec![you];
    cast.time = r.clock;
    r.orbit.follow(&mut eye, w, places.level(), input, look);
}

/// Off the ground, up, a stop, a wide turn, and down again.
fn flight(clock: u32) -> Input {
    let turn = clock.clamp(200, 400) - 200;
    let stick = if (120..200).contains(&clock) || clock > 440 {
        Vec2::ZERO
    } else {
        Vec2::from_angle(turn as f32 * 0.03).rotate(Vec2::NEG_Y)
    };
    let press = match clock {
        30..36 | 50..56 | 70..125 => b::JUMP,
        370.. => b::SHIELD,
        _ => 0,
    };
    Input::new(stick, Vec2::ZERO, press)
}

impl Tour {
    /// Straight at the next thing, jumping now and then. What cannot be reached that way is reached anyway.
    fn lead(&mut self, w: &mut Walker, clock: u32) -> Input {
        let Some(to) = self.stops.last().copied() else {
            return Input::default();
        };
        let d = to - w.pos;
        self.age += 1;
        let there = d.with_y(0.0).length() < 0.4 && d.y.abs() < 2.0;
        if there || self.age > 240 {
            if !there {
                w.pos = to + Vec3::Y * 0.05;
                w.vel = Vec3::ZERO;
            }
            self.stops.pop();
            self.age = 0;
        }
        let hop = if clock % 70 < 14 { b::JUMP } else { 0 };
        Input::new(d.with_y(0.0).normalize_or_zero().xz(), Vec2::ZERO, hop)
    }
}
