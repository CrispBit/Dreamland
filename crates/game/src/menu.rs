use crate::arena::enter;
use crate::binds::{Act, Binds, Press};
use crate::controls::Held;
use crate::graphics::Graphics;
use crate::hud::{self, Art, text};
use crate::online::Online;
use crate::pace::Frames;
use crate::pads::Pads;
use crate::save::{READY, Slots};
use crate::select::{Device, Select};
use crate::sound::Play;
use crate::training::Training;
use crate::{Match, Screen, Setup};
use bevy::camera::visibility::VisibilitySystems;
use bevy::ecs::system::SystemParam;
use bevy::picking::events::{PointerMove, PointerOut, PointerOver, PointerPress};
use bevy::prelude::*;
use dreamland_engine::place::Places;

pub fn plugin(app: &mut App) {
    app.add_systems(OnEnter(Screen::Menu), build)
        .add_systems(PostUpdate, behind.before(VisibilitySystems::VisibilityPropagate))
        .add_systems(
            Update,
            (
                navigate.run_if(
                    in_state(Screen::Menu)
                        .and_then(not(resource_exists::<crate::loading::Starting>))
                        .and_then(not(resource_exists::<Pads>))
                        .and_then(not(resource_exists::<Graphics>))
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
    pointer(app);
}

#[derive(Component)]
struct Home;

fn behind(pages: Query<(), With<dreamland_engine::quality::Opaque>>, mut home: Query<&mut Visibility, With<Home>>) {
    let visible = if pages.is_empty() {
        Visibility::Inherited
    } else {
        Visibility::Hidden
    };
    for mut v in &mut home {
        v.set_if_neq(visible);
    }
}

pub(crate) fn pointer(app: &mut App) {
    app.init_resource::<Point>()
        .add_observer(|mut on: On<PointerPress>, targets: Query<&Target>, mut point: ResMut<Point>| {
            if on.button == PointerButton::Primary && targets.contains(on.entity) {
                on.propagate(false);
                point.clicked = Some(on.entity);
            }
        })
        .add_observer(|mut on: On<PointerMove>, targets: Query<&Target>, mut point: ResMut<Point>| {
            // Rebuilding a page under a parked pointer must not move the controller's selection.
            if on.delta != Vec2::ZERO && targets.contains(on.entity) {
                on.propagate(false);
                point.moved = Some(on.entity);
            }
        })
        .add_observer(|on: On<PointerOver>, mut faces: Query<&mut BackgroundColor, With<ButtonFace>>| {
            if let Ok(mut color) = faces.get_mut(on.entity) {
                color.0 = Color::srgb(0.13, 0.34, 0.63);
            }
        })
        .add_observer(|on: On<PointerOut>, mut faces: Query<(&mut BackgroundColor, &ButtonFace)>| {
            if let Ok((mut color, face)) = faces.get_mut(on.entity) {
                color.0 = face.0;
            }
        })
        .add_systems(Last, |mut point: ResMut<Point>| *point = default());
}

#[derive(Component, Default)]
pub(crate) struct Target;

#[derive(Resource, Default)]
struct Point {
    clicked: Option<Entity>,
    moved: Option<Entity>,
}

#[derive(SystemParam)]
pub(crate) struct Mouse<'w, 's, T: Component> {
    point: Res<'w, Point>,
    targets: Query<'w, 's, &'static T>,
}

impl<T: Component + Copy> Mouse<'_, '_, T> {
    pub(crate) fn click(&self) -> Option<T> {
        self.targets.get(self.point.clicked?).ok().copied()
    }

    pub(crate) fn hover(&self) -> Option<T> {
        self.targets.get(self.point.moved?).ok().copied()
    }
}

#[derive(Component)]
pub(crate) struct ButtonFace(pub Color);

const BUTTON: Color = Color::srgba(0.09, 0.19, 0.35, 0.95);

pub(crate) fn button(label: impl Into<String> + 'static) -> impl Bundle {
    (
        Target,
        ButtonFace(BUTTON),
        Node {
            padding: UiRect::axes(vh(1.8), vh(0.65)),
            border_radius: BorderRadius::all(vh(0.7)),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        BackgroundColor(BUTTON),
        children![(text(label, 2.3, Color::WHITE), Pickable::IGNORE)],
    )
}

#[derive(Resource, Default)]
pub struct Cursor(pub usize);

#[derive(Component)]
struct Line(usize);
/// The setting beside a line.
#[derive(Component)]
struct Value(usize);
#[derive(Component, Clone, Copy)]
#[require(Target)]
struct Bar(usize);
#[cfg(not(target_arch = "wasm32"))]
const WORDS: [&str; 9] = [
    "Story", "Training", "Fight", "Watch", "Online", "Music", "Graphics", "Controls", "Quit",
];
/// Nothing to quit on the web page: it has a tab for that. And it goes with the screen.
#[cfg(target_arch = "wasm32")]
const WORDS: [&str; 8] = ["Story", "Training", "Fight", "Watch", "Online", "Music", "Graphics", "Controls"];
const LINES: usize = WORDS.len();

fn build(mut commands: Commands, art: Res<Art>) {
    // Shade behind the words, clear on the side where the fighters stand.
    commands.spawn((
        Home,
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
            Home,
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
            for (i, word) in WORDS.into_iter().enumerate() {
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
                    p.spawn((Line(i), art.loud(word, 4.5, Color::WHITE)));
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
            Home,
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
        .with_children(|p| {
            let soft = Color::srgba(0.75, 0.82, 0.92, 0.75);
            p.spawn(text("Music: Luis Kim", 1.7, soft));
            // Wherever DLSS is built in. In plain words: their logos and marks need their approval first.
            #[cfg(feature = "dlss")]
            p.spawn(text("Uses NVIDIA DLSS. \u{a9} NVIDIA Corporation. All rights reserved.", 1.7, soft));
        });
}

/// Keep menu shortcuts available even when the player has moved or cleared an action.
pub fn typed(keys: &ButtonInput<KeyCode>, binds: &Binds) -> Held {
    use KeyCode as K;
    let mut held = Held::default();
    for &key in keys.get_just_pressed() {
        let act = match key {
            K::ArrowLeft | K::KeyA => Some(Act::Left),
            K::ArrowRight | K::KeyD => Some(Act::Right),
            K::ArrowUp | K::KeyW => Some(Act::Up),
            K::ArrowDown | K::KeyS => Some(Act::Down),
            K::Enter | K::Space => Some(Act::Attack),
            K::KeyQ | K::Escape | K::Backspace | K::Delete => None,
            _ => binds.of(Press::Key(key)),
        };
        if let Some(act) = act {
            held = held.with(act);
        }
    }
    held
}

pub fn start_pressed(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>) -> bool {
    keys.just_pressed(KeyCode::Escape) || pads.iter().any(|p| p.just_pressed(GamepadButton::Start))
}

/// (x, y, confirm, back, pause) pressed this frame.
pub fn pressed(keys: &ButtonInput<KeyCode>, pads: &Query<&Gamepad>, binds: &Binds) -> (i32, i32, bool, bool, bool) {
    use GamepadButton as G;
    let held = typed(keys, binds);
    let pad = |b: GamepadButton| pads.iter().any(|p| p.just_pressed(b));
    (
        (held.has(Act::Right) || pad(G::DPadRight)) as i32 - (held.has(Act::Left) || pad(G::DPadLeft)) as i32,
        (held.has(Act::Down) || pad(G::DPadDown)) as i32 - (held.has(Act::Up) || pad(G::DPadUp)) as i32,
        held.has(Act::Attack) || pad(G::South),
        keys.just_pressed(KeyCode::KeyQ) || pad(G::Select),
        start_pressed(keys, pads),
    )
}

const LOUD: [(f32, &str); 3] = [(1.0, "Full"), (0.5, "Quiet"), (0.0, "Off")];
/// The settings that can also be changed in the middle of something: one on, or one back.
pub fn turn(what: &str, step: i32, setup: &mut Setup) {
    match what {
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
pub fn setting(what: &str, setup: &Setup) -> Option<&'static str> {
    Some(match what {
        "Frame limit" => setup.frames.name(),
        "Music" => LOUD.iter().find(|(l, _)| *l == setup.music).map_or("", |l| l.1),
        _ => return None,
    })
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn navigate(
    (keys, binds): (Res<ButtonInput<KeyCode>>, Res<Binds>),
    pads: Query<&Gamepad>,
    mut cursor: ResMut<Cursor>,
    (mut setup, mut places): (ResMut<Setup>, ResMut<Places>),
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut lines: Query<(&Line, &mut TextColor)>,
    mut values: Query<(&Value, &mut Text)>,
    mut bars: Query<(&Bar, &mut BackgroundGradient, &mut BorderColor, &mut Node)>,
    new: Query<(), Added<Bar>>,
    mut sounds: MessageWriter<Play>,
    mut exit: MessageWriter<AppExit>,
    mut stick: Local<bool>,
    held: Query<(Entity, &Gamepad)>,
    mouse: Mouse<Bar>,
) {
    let (mut x, mut y, mut go, _, start) = pressed(&keys, &pads, &binds);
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
    if let Some(Bar(i)) = mouse.click() {
        cursor.0 = i;
        (x, y, go) = (0, 0, true);
    } else if let Some(Bar(i)) = mouse.hover().filter(|_| !go && x == 0 && y == 0) {
        cursor.0 = i;
    } else if y != 0 {
        cursor.0 = (cursor.0 as i32 + y).rem_euclid(LINES as i32) as usize;
    }
    let step = if x != 0 { x } else { go as i32 };
    if y != 0 {
        sounds.write(Play::new("menu_move"));
    } else if go || (x != 0 && WORDS[cursor.0] == "Music") {
        sounds.write(Play::new(if go { "menu_ok" } else { "menu_move" }));
    }
    match WORDS[cursor.0] {
        "Story" if go => commands.insert_resource(Slots::default()),
        "Training" if go => {
            if let Err(e) = enter(&mut places, "floating") {
                error!("{e}");
            }
            let t = Training::new();
            commands.insert_resource(t.build());
            commands.insert_resource(t);
            next.set(Screen::Fight);
        }
        word @ ("Fight" | "Watch") if go => {
            setup.watch = word == "Watch";
            let by = held.iter().find(|(_, p)| p.just_pressed(GamepadButton::South));
            let by = by.map_or(Device::Desk, |(e, _)| Device::Pad(e));
            if by != setup.host || setup.watch {
                (setup.host, setup.guest) = (by, None);
            }
            commands.insert_resource(Select::default());
        }
        "Online" if go => commands.insert_resource(Online::default()),
        word @ "Music" if step != 0 => turn(word, step, &mut setup),
        "Graphics" if go => commands.insert_resource(Graphics::default()),
        "Controls" if go => commands.insert_resource(Pads::default()),
        "Quit" if go => {
            exit.write(AppExit::Success);
        }
        _ => {}
    }
    if start && cursor.0 != 0 {
        cursor.0 = 0;
    }
    if !cursor.is_changed() && !setup.is_changed() && new.is_empty() {
        return;
    }
    for (l, mut c) in &mut lines {
        c.set_if_neq(TextColor(if l.0 == cursor.0 {
            Color::WHITE
        } else {
            Color::srgba(0.8, 0.86, 0.95, 0.6)
        }));
    }
    for (v, mut t) in &mut values {
        let s = match WORDS[v.0] {
            "Story" => format!("{READY}% ready"),
            word => setting(word, &setup).unwrap_or("").into(),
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
    (keys, binds): (Res<ButtonInput<KeyCode>>, Res<Binds>),
    pads: Query<&Gamepad>,
    m: Res<Match>,
    setup: Res<Setup>,
    mouse: Mouse<hud::After>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
) {
    let (_, _, go, back, pause) = pressed(&keys, &pads, &binds);
    let done = m.over > 110;
    if done && (pause || back || mouse.click() == Some(hud::After::Back)) {
        // Back to choosing, with the same players.
        commands.insert_resource(Select::default());
        next.set(Screen::Menu);
    } else if done && (go || mouse.click() == Some(hud::After::Again)) {
        commands.insert_resource(setup.build(m.fight.fighters[0].arena.clone()));
    }
}
