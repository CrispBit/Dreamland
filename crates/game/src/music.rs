//! Music and the air of each place. The menu song is by Luis Kim, the rest is made by
//! `art/sound/music.py`.

use crate::story::Story;
use crate::{COUNT, Happened, Match, Screen, Setup};
use bevy::audio::Volume;
use bevy::prelude::*;
use dreamland_engine::place::Places;
use dreamland_fight::{Event, fighter::Cue};

pub fn plugin(app: &mut App) {
    app.add_systems(Startup, load).add_systems(Update, conduct);
}

/// A loop that is playing. It fades in, follows the scene, and leaves when it is not wanted.
#[derive(Component)]
pub struct Track {
    pub name: String,
    pub level: f32,
}

/// Kept loaded, so the fight theme starts on GO and not a moment after.
#[derive(Resource)]
struct Records(Vec<(String, Handle<AudioSource>)>);

/// How loud each is played. The song is mastered much louder than the others.
fn gain(name: &str) -> f32 {
    match name {
        "main-menu" => 0.34,
        "fight" => 0.36,
        "lab" => 0.75,
        _ => 0.7,
    }
}

fn load(mut commands: Commands, assets: Res<AssetServer>) {
    commands.insert_resource(Records(
        ["main-menu", "fight", "lab", "jungle"]
            .iter()
            // The web page has no levels.
            .take(if cfg!(target_arch = "wasm32") { 2 } else { 4 })
            .map(|n| (n.to_string(), assets.load(format!("music/{n}.ogg"))))
            .collect(),
    ));
}

#[allow(clippy::too_many_arguments)]
fn conduct(
    screen: Res<State<Screen>>,
    m: Option<Res<Match>>,
    story: Option<Res<Story>>,
    places: Res<Places>,
    assets: Res<AssetServer>,
    setup: Res<Setup>,
    mut records: ResMut<Records>,
    time: Res<Time<Real>>,
    mut happened: MessageReader<Happened>,
    mut tracks: Query<(Entity, &mut Track, Option<&mut AudioSink>)>,
    mut commands: Commands,
    mut dip: Local<f32>,
    mut plan: Option<ResMut<crate::shoot::Plan>>,
) {
    // Big moments push the music down for a second.
    for Happened(e) in happened.read() {
        let push: f32 = match e {
            Event::Ko { .. } | Event::ShieldBreak { .. } => 0.75,
            Event::Hit { knock, .. } if *knock > 80.0 => 0.35,
            Event::Fighter {
                cue: Cue::Discharge(_) | Cue::Blackout { .. },
                ..
            } => 0.6,
            _ => 0.0,
        };
        *dip = dip.max(push);
    }
    // In captures a frame is always one tick, however long it took to draw.
    let dt = if plan.is_some() {
        1.0 / 60.0
    } else {
        time.delta_secs().min(1.0 / 30.0)
    };
    *dip *= 1.0 - (dt * 1.8).min(1.0);

    let fighting = m.as_ref().is_some_and(|m| m.fight.winner.is_none() && m.intro + 106 <= COUNT);
    let hush = if m.as_ref().is_some_and(|m| m.paused) { 0.3 } else { 1.0 };
    let song = match screen.get() {
        Screen::Menu => Some(("main-menu", 1.0)),
        Screen::Fight if fighting => Some(("fight", hush * (1.0 - *dip))),
        // Lessons are quiet. The theme is for when somebody means it.
        Screen::Roam if fighting => Some(("fight", 0.8 * hush * (1.0 - *dip))),
        Screen::Story if fighting && story.as_ref().is_some_and(|s| s.serious()) => Some(("fight", 0.8 * hush * (1.0 - *dip))),
        _ => None,
    };
    // Whatever the level asks for. In the menu nothing does.
    let name = places.air().music.as_str();
    let dark = story.as_ref().map_or(0.0, |s| s.dark());
    let air = (*screen.get() != Screen::Menu && !name.is_empty()).then_some((name, (1.0 - dark) * if song.is_some() { 0.5 } else { 1.0 }));
    if let Some((name, _)) = air
        && !records.0.iter().any(|r| r.0 == name)
    {
        records.0.push((name.into(), assets.load(format!("music/{name}.ogg"))));
    }

    for (name, _) in [song, air].into_iter().flatten() {
        if !tracks.iter().any(|(_, t, _)| t.name == name)
            && let Some((_, h)) = records.0.iter().find(|r| r.0 == name)
        {
            // The theme comes in whole. Everything else rises.
            let level = if name == "fight" { gain(name) * setup.music } else { 0.0 };
            if let Some(plan) = &mut plan {
                plan.hear("start", name, level, 1.0);
            }
            info!("music: {name}");
            commands.spawn((
                Track { name: name.into(), level },
                AudioPlayer::new(h.clone()),
                PlaybackSettings::LOOP.with_volume(Volume::Linear(level)),
            ));
        }
    }
    for (e, mut t, sink) in &mut tracks {
        let wanted = [song, air].into_iter().flatten().find(|w| w.0 == t.name);
        let is_song = matches!(t.name.as_str(), "main-menu" | "fight");
        let to = wanted.map_or(0.0, |w| w.1 * gain(&t.name) * if is_song { setup.music } else { 1.0 });
        // Down quickly for a blow, back up slowly.
        let speed = match (wanted.is_some(), to < t.level) {
            (true, true) => 18.0,
            (true, false) => 2.5,
            (false, _) => 4.0,
        };
        t.level += (to - t.level) * (dt * speed).min(1.0);
        if let Some(plan) = &mut plan {
            plan.hear("level", &t.name, t.level, 1.0);
        } else if let Some(mut sink) = sink {
            sink.set_volume(Volume::Linear(t.level));
        }
        if wanted.is_none() && t.level < 0.002 {
            commands.entity(e).despawn();
        }
    }
}
