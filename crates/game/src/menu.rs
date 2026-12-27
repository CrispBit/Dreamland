use crate::arena::{Stages, enter};
use crate::hud::{self, Art, text};
use crate::pads::Pads;
use crate::save::{READY, Slots};
use crate::sound::Play;
use crate::training::Training;
use crate::{Match, Screen, Setup, View};
use bevy::prelude::*;
use dreamland_engine::place::Places;
use dreamland_engine::view::Retro;
use dreamland_fight::Kind;
use dreamland_fight::bot::Level;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Menu), build)
        .add_systems(
            Update,
            (
                navigate.run_if(
                    in_state(Screen::Menu)
                        .and_then(not(resource_exists::<Pads>))
                        .and_then(not(resource_exists::<Slots>)),
                ),
                in_fight.run_if(
                    resource_exists::<Match>
                        .and_then(in_state(Screen::Fight))
                        .and_then(not(resource_exists::<Training>)),
                ),
            ),
        )
        .init_resource::<Cursor>();
}

#[derive(Resource, Default)]
pub struct Cursor(pub usize);

#[derive(Component)]
struct Line(usize);
/// The setting beside a line.
#[derive(Component)]
struct Value(usize);
#[derive(Component)]
struct Bar(usize);
#[cfg(not(target_arch = "wasm32"))]
const WORDS: [&str; 12] = [
    "Story", "Training", "Fight", "Opponent", "Level", "Stage", "Watch", "Camera", "Look", "Music", "Controls", "Quit",
];
/// Nothing to quit on the web page: it has a tab for that.
#[cfg(target_arch = "wasm32")]
const WORDS: [&str; 11] = [
    "Story", "Training", "Fight", "Opponent", "Level", "Stage", "Watch", "Camera", "Look", "Music", "Controls",
];
const LINES: usize = WORDS.len();

fn build(mut commands: Commands, art: Res<Art>) {
    // Shade behind the words, clear on the side where the fighters stand.
    commands.spawn((
        DespawnOnExit(Screen::Menu),
        GlobalZIndex(-1),
        Node {
            position_type: PositionType::Absolute,
            width: percent(58),
            height: percent(100),
            ..default()
        },
        BackgroundGradient::from(LinearGradient::to_right(vec![
            ColorStop::percent(Color::srgba(0.004, 0.008, 0.025, 0.93), 0.0),
            ColorStop::percent(Color::srgba(0.004, 0.008, 0.025, 0.72), 55.0),
            ColorStop::percent(Color::srgba(0.004, 0.008, 0.025, 0.0), 100.0),
        ])),
    ));
    commands
        .spawn((
            DespawnOnExit(Screen::Menu),
            Node {
                width: percent(100),
                height: percent(86),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: vh(0.6),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((
                art.loud("DREAMLAND", 13.5, Color::WHITE),
                Node {
                    margin: UiRect::new(vw(6.4), vw(0), vh(0), vh(1.5)),
                    ..default()
                },
            ));
            for i in 0..LINES {
                p.spawn((
                    Bar(i),
                    Node {
                        width: vw(44),
                        height: vh(5.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(vw(7)),
                        border: UiRect::left(vh(0.9)),
                        ..default()
                    },
                    BorderColor::all(Color::NONE),
                    BackgroundGradient::default(),
                ))
                .with_children(|p| {
                    p.spawn((Line(i), art.loud("", 4.5, Color::WHITE)));
                    p.spawn((
                        Value(i),
                        text("", 2.9, Color::srgb(0.7, 0.86, 1.0)),
                        Node {
                            position_type: PositionType::Absolute,
                            left: vw(22),
                            ..default()
                        },
                    ));
                });
            }
        });
    commands
        .spawn((
            DespawnOnExit(Screen::Menu),
            Node {
                position_type: PositionType::Absolute,
                left: vw(7),
                bottom: vh(4),
                column_gap: vh(3),
                align_items: AlignItems::End,
                ..default()
            },
        ))
        .with_child(text("Music: Luis Kim", 1.7, Color::srgba(0.75, 0.82, 0.92, 0.75)));
}

/// (x, y, confirm, back, pause) pressed this frame.
pub fn pressed(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> (i32, i32, bool, bool, bool) {
    let key = |k: &[KeyCode]| keys.any_just_pressed(k.iter().copied());
    let pad = |b: GamepadButton| pads.iter().any(|p| p.just_pressed(b));
    use GamepadButton as G;
    use KeyCode as K;
    (
        (key(&[K::KeyD, K::ArrowRight]) || pad(G::DPadRight)) as i32 - (key(&[K::KeyA, K::ArrowLeft]) || pad(G::DPadLeft)) as i32,
        (key(&[K::KeyS, K::ArrowDown]) || pad(G::DPadDown)) as i32 - (key(&[K::KeyW, K::ArrowUp]) || pad(G::DPadUp)) as i32,
        key(&[K::Enter, K::Space, K::KeyJ]) || pad(G::South),
        key(&[K::KeyQ]) || pad(G::Select),
        key(&[K::Escape]) || pad(G::Start),
    )
}

const FOES: [(Kind, &str); 3] = [(Kind::Robot, "Robot"), (Kind::Flyer, "Flying robot"), (Kind::Third, "Yourself")];
const LOUD: [(f32, &str); 3] = [(1.0, "Full"), (0.5, "Quiet"), (0.0, "Off")];
const LEVELS: [Level; 4] = [Level::Dummy, Level::Easy, Level::Normal, Level::Hard];

/// A file name as a heading.
fn title(name: &str) -> String {
    let mut c = name.chars();
    c.next()
        .map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
        .replace('_', " ")
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn navigate(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut cursor: ResMut<Cursor>,
    (mut setup, mut retro, mut places, stages, binds, assets): (
        ResMut<Setup>,
        ResMut<Retro>,
        ResMut<Places>,
        Res<Stages>,
        Res<crate::binds::Binds>,
        Res<AssetServer>,
    ),
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor), Without<Value>>,
    mut values: Query<(&Value, &mut Text), Without<Line>>,
    mut bars: Query<(&Bar, &mut BackgroundGradient, &mut BorderColor, &mut Node)>,
    mut sounds: MessageWriter<Play>,
    mut exit: MessageWriter<AppExit>,
    mut stick: Local<bool>,
    // Pressed, but its stage is still on its way.
    mut coming: Local<bool>,
) {
    let (mut x, mut y, go, _, start) = pressed(&keys, &pads);
    // The stick moves one line per push.
    let s = pads.iter().map(|p| p.left_stick()).find(|s| s.length() > 0.6);
    if let (Some(s), false) = (s, *stick) {
        if s.x.abs() > s.y.abs() {
            x = s.x.signum() as i32
        } else {
            y = -s.y.signum() as i32
        }
    }
    *stick = s.is_some();
    cursor.0 = (cursor.0 as i32 + y).rem_euclid(LINES as i32) as usize;
    let step = if x != 0 { x } else { go as i32 };
    if y != 0 {
        *coming = false;
        sounds.write(Play::new("menu_move"));
    } else if go || (x != 0 && matches!(WORDS[cursor.0], "Opponent" | "Level" | "Stage" | "Camera" | "Look" | "Music")) {
        sounds.write(Play::new(if go { "menu_ok" } else { "menu_move" }));
    }
    match WORDS[cursor.0] {
        "Story" if go => commands.insert_resource(Slots::default()),
        "Training" if go => {
            if let Err(e) = enter(&mut places, "floating") {
                error!("{e}");
            }
            let t = Training::new(binds.alone);
            commands.insert_resource(t.build());
            commands.insert_resource(t);
            next.set(Screen::Fight);
        }
        "Fight" | "Watch" if (go || *coming) && !matches!(crate::arena::fetch(&stages.0[setup.stage], &assets), Ok(true)) => {
            *coming = true;
        }
        word @ ("Fight" | "Watch") if go || *coming => {
            *coming = false;
            setup.watch = word == "Watch";
            match enter(&mut places, &stages.0[setup.stage]) {
                Ok(arena) => {
                    commands.insert_resource(setup.build(arena));
                    next.set(Screen::Fight);
                }
                Err(e) => error!("{}: {e}", stages.0[setup.stage]),
            }
        }
        "Opponent" if step != 0 => {
            let i = FOES.iter().position(|(k, _)| *k == setup.foe).unwrap_or(0) as i32;
            setup.foe = FOES[(i + step).rem_euclid(FOES.len() as i32) as usize].0;
        }
        "Level" if step != 0 => {
            let i = LEVELS.iter().position(|l| *l == setup.level).unwrap_or(0) as i32;
            setup.level = LEVELS[(i + step).rem_euclid(4) as usize];
        }
        "Stage" if step != 0 => setup.stage = (setup.stage as i32 + step).rem_euclid(stages.0.len() as i32) as usize,
        "Camera" if step != 0 => {
            setup.view = if setup.view == View::Side { View::Behind } else { View::Side };
        }
        "Look" if step != 0 => retro.0 = !retro.0,
        "Music" if step != 0 => {
            let i = LOUD.iter().position(|(l, _)| *l == setup.music).unwrap_or(0) as i32;
            setup.music = LOUD[(i - step).rem_euclid(3) as usize].0;
        }
        "Controls" if go => commands.insert_resource(Pads::default()),
        "Quit" if go => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
    if start && cursor.0 != 0 {
        cursor.0 = 0;
    }
    for (l, mut t, mut c) in &mut lines {
        t.set_if_neq(Text(WORDS[l.0].into()));
        c.set_if_neq(TextColor(if l.0 == cursor.0 {
            Color::WHITE
        } else {
            Color::srgba(0.8, 0.86, 0.95, 0.6)
        }));
    }
    for (v, mut t) in &mut values {
        let s = match WORDS[v.0] {
            "Story" => format!("{READY}% ready"),
            "Fight" | "Watch" if *coming && v.0 == cursor.0 => "Loading".into(),
            "Opponent" => FOES.iter().find(|(k, _)| *k == setup.foe).map_or("", |f| f.1).to_string(),
            "Level" if setup.level == Level::Dummy => "Stands still".into(),
            "Level" => format!("{:?}", setup.level),
            "Stage" => title(&stages.0[setup.stage]),
            "Camera" if setup.view == View::Side => "From the side".into(),
            "Camera" => "Behind you".into(),
            "Look" if retro.0 => "Retro".into(),
            "Look" => "Modern".into(),
            "Music" => LOUD.iter().find(|(l, _)| *l == setup.music).map_or("", |l| l.1).into(),
            _ => String::new(),
        };
        let s = if s.is_empty() || v.0 != cursor.0 || matches!(WORDS[v.0], "Story" | "Fight" | "Watch") {
            s
        } else {
            format!("\u{2039}  {s}  \u{203a}")
        };
        t.set_if_neq(Text(s));
    }
    let blue = hud::side(0);
    for (b, mut fill, mut edge, mut node) in &mut bars {
        let on = b.0 == cursor.0;
        let want = if on { hud::slab(blue, 0.95) } else { BackgroundGradient::default() };
        fill.set_if_neq(want);
        edge.set_if_neq(BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }));
        let shift = vw(if on { 7.8 } else { 7.0 });
        if node.padding.left != shift {
            node.padding.left = shift;
        }
    }
}

fn in_fight(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut m: ResMut<Match>,
    setup: Res<Setup>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
) {
    let (_, _, go, back, pause) = pressed(&keys, &pads);
    let done = m.over > 110;
    if (done && pause) || ((done || m.paused) && back) {
        next.set(Screen::Menu);
    } else if done && go {
        commands.insert_resource(setup.build(m.fight.fighters[0].arena.clone()));
    } else if pause {
        m.paused = !m.paused;
    }
}
