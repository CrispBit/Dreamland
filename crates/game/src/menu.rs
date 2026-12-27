use crate::arena::enter;
use crate::hud::{self, Art, text};
use crate::online::Online;
use crate::pace::Frames;
use crate::pads::Pads;
use crate::save::{READY, Slots};
use crate::select::{Device, Select};
use crate::sound::Play;
use crate::training::Training;
use crate::{Match, Screen, Setup, View};
use bevy::prelude::*;
use dreamland_engine::place::Places;
use dreamland_engine::view::Retro;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Menu), build)
        .add_systems(
            Update,
            (
                navigate.run_if(
                    in_state(Screen::Menu)
                        .and_then(not(resource_exists::<Pads>))
                        .and_then(not(resource_exists::<Slots>))
                        .and_then(not(resource_exists::<Select>))
                        .and_then(not(resource_exists::<Online>)),
                ),
                in_fight.run_if(
                    resource_exists::<Match>
                        .and_then(in_state(Screen::Fight))
                        .and_then(not(resource_exists::<Online>))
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
const WORDS: [&str; 11] = [
    "Story",
    "Training",
    "Fight",
    "Watch",
    "Online",
    "Camera",
    "Look",
    "Music",
    "Frame limit",
    "Controls",
    "Quit",
];
/// Nothing to quit on the web page: it has a tab for that. And it goes with the screen.
#[cfg(target_arch = "wasm32")]
const WORDS: [&str; 9] = [
    "Story", "Training", "Fight", "Watch", "Online", "Camera", "Look", "Music", "Controls",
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

const LOUD: [(f32, &str); 3] = [(1.0, "Full"), (0.5, "Quiet"), (0.0, "Off")];
/// The settings that can also be changed in the middle of something: one on, or one back.
pub fn turn(what: &str, step: i32, setup: &mut Setup, retro: &mut Retro) {
    match what {
        "Camera" => setup.view = if setup.view == View::Side { View::Behind } else { View::Side },
        "Look" => retro.0 = !retro.0,
        "Music" => {
            let i = LOUD.iter().position(|(l, _)| *l == setup.music).unwrap_or(0) as i32;
            setup.music = LOUD[(i - step).rem_euclid(3) as usize].0;
        }
        "Frame limit" => {
            let i = Frames::ALL.iter().position(|f| *f == setup.frames).unwrap_or(0) as i32;
            setup.frames = Frames::ALL[(i + step).rem_euclid(Frames::ALL.len() as i32) as usize];
        }
        _ => {}
    }
}

/// How one of them is set.
pub fn setting(what: &str, setup: &Setup, retro: &Retro) -> Option<&'static str> {
    Some(match what {
        "Camera" if setup.view == View::Side => "From the side",
        "Camera" => "Behind you",
        "Look" if retro.0 => "Retro",
        "Look" => "Modern",
        "Frame limit" => setup.frames.name(),
        "Music" => LOUD.iter().find(|(l, _)| *l == setup.music).map_or("", |l| l.1),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn navigate(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut cursor: ResMut<Cursor>,
    (mut setup, mut retro, mut places, binds): (ResMut<Setup>, ResMut<Retro>, ResMut<Places>, Res<crate::binds::Binds>),
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut lines: Query<(&Line, &mut Text, &mut TextColor), Without<Value>>,
    mut values: Query<(&Value, &mut Text), Without<Line>>,
    mut bars: Query<(&Bar, &mut BackgroundGradient, &mut BorderColor, &mut Node)>,
    mut sounds: MessageWriter<Play>,
    mut exit: MessageWriter<AppExit>,
    mut stick: Local<bool>,
    held: Query<(Entity, &Gamepad)>,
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
        sounds.write(Play::new("menu_move"));
    } else if go || (x != 0 && matches!(WORDS[cursor.0], "Camera" | "Look" | "Music" | "Frame limit")) {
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
        word @ ("Fight" | "Watch") if go => {
            setup.watch = word == "Watch";
            let by = held.iter().find(|(_, p)| p.just_pressed(GamepadButton::South));
            let by = by.map_or(Device::Desk, |(e, _)| Device::Pad(e));
            if by != setup.host {
                (setup.host, setup.guest) = (by, None);
            }
            commands.insert_resource(Select::default());
        }
        "Online" if go => commands.insert_resource(Online::default()),
        word @ ("Camera" | "Look" | "Music" | "Frame limit") if step != 0 => turn(word, step, &mut setup, &mut retro),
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
            word => setting(word, &setup, &retro).unwrap_or("").into(),
        };
        let s = if s.is_empty() || v.0 != cursor.0 || WORDS[v.0] == "Story" {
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
    m: Res<Match>,
    setup: Res<Setup>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
) {
    let (_, _, go, back, pause) = pressed(&keys, &pads);
    let done = m.over > 110;
    if done && (pause || back) {
        // Back to choosing, with the same players.
        commands.insert_resource(Select::default());
        next.set(Screen::Menu);
    } else if done && go {
        commands.insert_resource(setup.build(m.fight.fighters[0].arena.clone()));
    }
}
