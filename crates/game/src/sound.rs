//! Sound effects. The files are made by `art/sound/make.py`.

use crate::rig::{Body, Cast, Look, Rig};
use crate::shoot::Plan;
use crate::{COUNT, Happened, Match, Tick, Undone};
use bevy::audio::Volume;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use dreamland_fight::fighter::{Cue, flat};
use dreamland_fight::{Action, Event, Fighter, Kind, Move};
use std::f32::consts::PI;

const NAMES: [&str; 43] = [
    "hit_light",
    "hit_medium",
    "hit_heavy",
    "hit_shock",
    "hit_shock_heavy",
    "hit_metal",
    "swing_light",
    "swing_medium",
    "swing_heavy",
    "jump",
    "air_jump",
    "land",
    "land_metal",
    "thud",
    "dash",
    "step",
    "step_metal",
    "dodge",
    "shield_up",
    "block",
    "perfect",
    "shield_break",
    "grab",
    "tech",
    "bolt",
    "rush",
    "warp",
    "slam",
    "discharge",
    "fly_start",
    "warning",
    "blackout",
    "overload",
    "ko",
    "respawn",
    "ledge",
    "count",
    "go",
    "game",
    "menu_move",
    "menu_ok",
    "menu_back",
    "key",
];

/// Several blows can land at once and nothing holds the sum back, so leave room.
const LOUD: f32 = 0.64;

/// Anything can ask for a sound by writing one of these.
#[derive(Message, Clone, Copy)]
pub struct Play {
    name: &'static str,
    volume: f32,
    /// How much the pitch may wander, so repeats do not sound the same.
    vary: f32,
    /// What it is the sound of, to stop it if that never happened.
    of: Option<Event>,
}

/// A sound of something in the fight.
#[derive(Component)]
struct Of(Event);

impl Play {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            volume: 1.0,
            vary: 0.0,
            of: None,
        }
    }
}

#[derive(Resource)]
struct Bank(HashMap<&'static str, Handle<AudioSource>>);

/// A sound that never stops, only turned up and down.
#[derive(Component)]
struct Hum(Source, f32);

#[derive(Clone, Copy, Debug)]
enum Source {
    Flight,
    Rotor,
    Charge,
    Hole,
}

pub fn plugin(app: &mut App) {
    app.add_message::<Play>()
        .add_systems(Startup, load)
        .add_systems(
            FixedUpdate,
            (fight.in_set(Tick).after(crate::tick), (steps, on_foot).after(crate::tick)),
        )
        .add_systems(Update, ((hush, play).chain(), hum));
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    let bank = NAMES.map(|n| (n, assets.load(format!("sounds/{n}.ogg"))));
    commands.insert_resource(Bank(bank.into_iter().collect()));
    for (h, file) in [
        (Source::Flight, "fly_loop"),
        (Source::Rotor, "rotor_loop"),
        (Source::Charge, "charge"),
        (Source::Hole, "hole_loop"),
    ] {
        commands.spawn((
            Hum(h, 0.0),
            AudioPlayer::new(assets.load(format!("sounds/{file}.ogg"))),
            PlaybackSettings::LOOP.with_volume(Volume::SILENT),
        ));
    }
}

fn play(mut commands: Commands, mut asked: MessageReader<Play>, bank: Res<Bank>, mut rand: Local<u32>, mut plan: Option<ResMut<Plan>>) {
    let mut done: Vec<&str> = vec![];
    for p in asked.read() {
        // Two of the same at once are only louder.
        if done.contains(&p.name) {
            continue;
        }
        done.push(p.name);
        let Some(h) = bank.0.get(p.name) else {
            warn!("no sound called {}", p.name);
            continue;
        };
        *rand = rand.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let wander = (*rand >> 16) as f32 / 32768.0 - 1.0;
        let (volume, speed) = (p.volume * LOUD, 1.0 + wander * p.vary);
        if let Some(plan) = &mut plan {
            plan.hear("play", p.name, volume, speed);
            continue;
        }
        let mut e = commands.spawn((
            AudioPlayer::new(h.clone()),
            PlaybackSettings::DESPAWN.with_volume(Volume::Linear(volume)).with_speed(speed),
        ));
        if let Some(of) = p.of {
            e.insert(Of(of));
        }
    }
}

/// Stop the sounds of what never happened.
fn hush(mut undone: MessageReader<Undone>, q: Query<(Entity, &Of)>, mut commands: Commands) {
    for Undone(e) in undone.read() {
        q.iter()
            .filter(|(_, of)| of.0 == *e)
            .for_each(|(e, _)| commands.entity(e).despawn());
    }
}

/// What each fighter was doing, whether it was close to an end of its bar, and ticks since it last made
/// each of the sounds that have no event.
type Heard = (Option<Action>, bool, [u32; 3]);

fn fight(m: Res<Match>, mut happened: MessageReader<Happened>, mut out: MessageWriter<Play>, mut was: Local<[Heard; 2]>) {
    if m.paused {
        return; // the clock stands still, and what goes by it would repeat
    }
    let of = std::cell::Cell::new(None);
    let mut say = |name, volume, vary| {
        let of = of.get();
        out.write(Play { name, volume, vary, of });
    };
    let moved = !m.still();
    // The count before a match.
    if m.intro > 0 && moved {
        match COUNT - m.intro {
            1 | 36 | 71 => say("count", 0.9, 0.0),
            106 => say("go", 0.9, 0.0),
            _ => {}
        }
    }
    for Happened(e) in happened.read() {
        of.set(Some(*e));
        match *e {
            Event::Hit {
                who,
                knock,
                damage,
                electric,
                ..
            } => {
                let power = ((knock - 25.0) / 130.0).max((damage - 4.0) / 22.0).clamp(0.0, 1.0);
                let (blow, loud) = match power {
                    p if p > 0.55 => ("hit_heavy", 1.0),
                    p if p > 0.2 => ("hit_medium", 0.9),
                    _ => ("hit_light", 0.85),
                };
                say(blow, loud, 0.07);
                if electric {
                    say(if power > 0.5 { "hit_shock_heavy" } else { "hit_shock" }, 0.75, 0.08);
                }
                if m.fight.fighters[who].kind != Kind::Third {
                    say("hit_metal", 0.22 + power * 0.35, 0.12);
                }
            }
            Event::Block { perfect, .. } => say(if perfect { "perfect" } else { "block" }, 0.8, 0.05),
            Event::ShieldBreak { .. } => say("shield_break", 1.0, 0.0),
            Event::Grab { .. } => say("grab", 0.9, 0.05),
            Event::Ko { .. } => say("ko", 1.0, 0.04),
            Event::Fizzle { .. } => say("hit_shock", 0.3, 0.1),
            Event::Over { .. } => say("game", 1.0, 0.0),
            Event::Fighter { who, cue } => cued(&m.fight.fighters[who], cue, &mut say),
        }
    }
    of.set(None);
    // Things with no event of their own: listen for the change.
    for (f, was) in m.fight.fighters.iter().zip(&mut *was) {
        // Online, one of them may begin again because the past has changed.
        let mut fresh = |n: usize, want: fn(&Action) -> bool| {
            was.2[n] += 1;
            let new = want(&f.action) && !was.0.as_ref().is_some_and(want);
            new && std::mem::take(&mut was.2[n]) > if m.net.is_some() { 8 } else { 0 }
        };
        if fresh(0, |a| matches!(a, Action::Shield | Action::ShieldStun { .. })) {
            say("shield_up", 0.6, 0.04);
        }
        if fresh(1, |a| matches!(a, Action::Ledge)) {
            say("ledge", 1.0, 0.05);
        }
        if fresh(2, |a| matches!(a, Action::Respawn)) {
            say("respawn", 0.8, 0.0);
        }
        let tired = f.aloft() && f.lift < 20.0;
        let near = tired || f.uses_energy() && !matches!(f.action, Action::Blackout { .. }) && !(15.0..=85.0).contains(&f.energy);
        if near && m.fight.winner.is_none() && (!was.1 || moved && m.fight.time.is_multiple_of(45)) {
            say("warning", 0.5, 0.0);
        }
        (was.0, was.1) = (Some(f.action), near);
    }
}

fn cued(f: &Fighter, cue: Cue, say: &mut impl FnMut(&'static str, f32, f32)) {
    let metal = f.kind != Kind::Third;
    match cue {
        Cue::Jump => say("jump", 0.8, 0.08),
        Cue::AirJump => say("air_jump", 0.9, 0.06),
        Cue::Land if matches!(f.action, Action::Down) => say("thud", 0.8, 0.06),
        Cue::Land => say(if metal { "land_metal" } else { "land" }, 0.8, 0.1),
        Cue::Dash | Cue::Brake => say("dash", 0.8, 0.1),
        Cue::Slip => say("air_jump", 0.7, 0.05),
        Cue::Dodge => say("dodge", 0.9, 0.08),
        Cue::FastFall => say("swing_light", 0.35, 0.05),
        Cue::Tech => say("tech", 0.7, 0.05),
        Cue::FlyStart => say("fly_start", 0.8, 0.05),
        Cue::Warp => say("warp", 0.95, 0.04),
        Cue::Slam => say("slam", 1.0, 0.04),
        Cue::Fire => say("bolt", 0.85, 0.07),
        Cue::NoSignal => say("warning", 0.7, 0.0),
        Cue::Discharge(_) => say("discharge", 1.0, 0.03),
        Cue::Blackout { over } => say(if over { "overload" } else { "blackout" }, 1.0, 0.0),
        Cue::Spent => say("blackout", 0.6, 0.0),
        Cue::WornOut => {} // the world says `ShieldBreak`
        Cue::Rested => say("fly_start", 0.6, 0.05),
        Cue::Swing(m) => {
            use Move::*;
            match m {
                Rush | Rise | SkySpin | SkyLance | SkyArc | SkyDrop if f.uses_energy() => say("rush", 0.8, 0.06),
                Bolt | Discharge => {}
                Jab1 | Jab2 | Jab3 | DownTilt => say("swing_light", 0.9, 0.12),
                ForwardSmash | UpSmash | DownSmash | Rush | Rise => say("swing_heavy", 0.9, 0.08),
                _ => say("swing_medium", 0.9, 0.1),
            }
        }
    }
}

/// A footfall each time a foot comes down, for anyone on their feet, in a fight or in the story.
fn steps(cast: Res<Cast>, rigs: Query<(&Body, &Rig)>, mut out: MessageWriter<Play>, mut last: Local<Vec<i32>>) {
    last.resize(cast.actors.len(), 0);
    if cast.still {
        return;
    }
    for (b, r) in &rigs {
        let Some(a) = cast.actors.get(b.who) else { continue };
        // Two to a turn of the phase.
        let now = (r.body.phase / PI).floor() as i32;
        let fell = std::mem::replace(&mut last[b.who], now) != now;
        let moving = matches!(a.f.action, Action::Run | Action::Dash | Action::Walk);
        if !fell || !a.f.grounded || !moving || a.f.hitlag > 0 {
            continue;
        }
        let metal = matches!(a.look, Look::Robot | Look::Flyer | Look::Ball);
        out.write(Play {
            name: if metal { "step_metal" } else { "step" },
            volume: (0.4 + flat(a.f.vel).length() * 3.5).min(0.8),
            vary: 0.16,
            of: None,
        });
    }
}

/// Jumps, landings and edges for someone walking about. In a fight the fight says so itself.
fn on_foot(cast: Res<Cast>, m: Option<Res<Match>>, mut out: MessageWriter<Play>, mut was: Local<Option<(u32, Fighter)>>) {
    let Some(f) = cast.actors.first().map(|a| &a.f).filter(|_| m.is_none() && !cast.still) else {
        *was = None;
        return;
    };
    if was.as_ref().is_some_and(|w| w.0 == cast.time) {
        return;
    }
    // Only from one tick to the next: he may have been put somewhere else.
    if let Some((_, w)) = was.as_ref().filter(|(_, w)| w.pos.distance(f.pos) < 1.0) {
        let mut say = |name, volume| {
            out.write(Play {
                name,
                volume,
                vary: 0.08,
                of: None,
            })
        };
        let up = f.vel.y - w.vel.y;
        if f.action == Action::Ledge && w.action != Action::Ledge {
            say("ledge", 0.8);
        } else if f.vel.y > 0.15 && up > 0.05 {
            say(if w.grounded { "jump" } else { "air_jump" }, 0.6);
        } else if f.grounded && w.vel.y < -0.08 {
            say("land", (w.vel.y * -2.5).min(0.8));
        }
    }
    *was = Some((cast.time, f.clone()));
}

fn hum(m: Option<Res<Match>>, mut q: Query<(&mut Hum, Option<&mut AudioSink>)>, time: Res<Time<Real>>, mut plan: Option<ResMut<Plan>>) {
    for (mut h, sink) in &mut q {
        let want: f32 = m.as_ref().filter(|m| !m.paused).map_or(0.0, |m| {
            let any = |test: &dyn Fn(&Fighter) -> bool| m.fight.fighters.iter().any(test);
            let on = match h.0 {
                Source::Flight => any(&|f| f.uses_energy() && f.action == Action::Fly),
                Source::Rotor => any(&|f| f.aloft() && !matches!(f.action, Action::Out | Action::Dizzy | Action::Down)),
                Source::Hole => any(&|f| dreamland_fight::ball::mouth(f).is_some()),
                Source::Charge => any(&|f| {
                    let smash = f.move_data().is_some_and(|(_, d)| f.frame <= d.charge_at);
                    matches!(f.action, Action::Attack { .. }) && f.charge > 3 && smash
                }),
            };
            if on { 0.5 } else { 0.0 }
        });
        let k = (if plan.is_some() { 1.0 / 60.0 } else { time.delta_secs() } * 14.0).min(1.0);
        if (h.1 - want).abs() < 0.001 {
            continue;
        }
        h.1 += (want - h.1) * k;
        if let Some(plan) = &mut plan {
            let name = match h.0 {
                Source::Flight => "fly_loop",
                Source::Rotor => "rotor_loop",
                Source::Charge => "charge",
                Source::Hole => "hole_loop",
            };
            plan.hear("level", name, h.1, 1.0);
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(h.1));
        }
    }
}
