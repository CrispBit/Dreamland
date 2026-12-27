//! How much work the picture is, how much it shakes, and how many there are a second. Reached from the
//! main menu and from pause. None of it touches words or menus.

use crate::camera::Eye;
use crate::hud::{self, Art, text};
use crate::menu::{pressed, setting, turn};
use crate::sound::Play;
use crate::{Screen, Setup};
use bevy::picking::events::{PointerOver, PointerPress};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, WindowMode};
use dreamland_engine::quality::{Quality, Shadows, points};
use dreamland_engine::view::Target;
use serde::{Deserialize, Serialize};

const FILE: &str = "graphics.ron";

pub fn plugin(app: &mut App) {
    app.init_resource::<Quality>()
        .init_resource::<Shake>()
        .init_resource::<Full>()
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (
                (work.run_if(resource_exists::<Graphics>), draw.run_if(resource_exists::<Graphics>)).chain(),
                keep.run_if(
                    resource_changed::<Quality>
                        .or_else(resource_changed::<Shake>)
                        .or_else(resource_changed::<Full>),
                ),
            ),
        )
        .add_systems(OnExit(Screen::Fight), leave)
        .add_systems(OnExit(Screen::Story), leave);
}

/// How much of the camera's shaking there is to see.
#[derive(Resource, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Shake(f32);

impl Default for Shake {
    fn default() -> Self {
        Self(1.0)
    }
}

/// The whole screen, instead of a window.
#[derive(Resource, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Full(bool);

/// Everything the page changes, but for what is in [`Setup`], and what we draw to.
#[derive(Clone, Copy, PartialEq)]
struct Now {
    quality: Quality,
    shake: Shake,
    full: Full,
    screen: UVec2,
}

#[derive(bevy::ecs::system::SystemParam)]
struct Settings<'w, 's> {
    quality: ResMut<'w, Quality>,
    shake: ResMut<'w, Shake>,
    full: ResMut<'w, Full>,
    window: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    shot: Option<Res<'w, Target>>,
    images: Option<Res<'w, Assets<Image>>>,
}

impl Settings<'_, '_> {
    fn now(&self) -> Now {
        let shot = self.shot.as_ref().and_then(|t| Some(self.images.as_ref()?.get(&t.0)?.size()));
        Now {
            quality: *self.quality,
            shake: *self.shake,
            full: *self.full,
            screen: shot
                .or(self.window.single().ok().map(Window::physical_size))
                .unwrap_or(UVec2::new(1920, 1080)),
        }
    }

    fn set(&mut self, now: Now) {
        self.quality.set_if_neq(now.quality);
        self.shake.set_if_neq(now.shake);
        self.full.set_if_neq(now.full);
    }
}

/// The page is open while this is around.
#[derive(Resource, Default)]
pub struct Graphics {
    row: usize,
    /// A line the mouse was pressed on.
    clicked: Option<usize>,
    pushed: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Quality,
    #[cfg(not(target_arch = "wasm32"))]
    Display,
    Resolution,
    Shadows,
    Smoothing,
    Glow,
    Grass,
    Shake,
    #[cfg(not(target_arch = "wasm32"))]
    Frames,
    Back,
}

const LINES: &[Line] = &[
    Line::Quality,
    // A page is as large as the browser lets it be.
    #[cfg(not(target_arch = "wasm32"))]
    Line::Display,
    Line::Resolution,
    Line::Shadows,
    Line::Smoothing,
    Line::Glow,
    Line::Grass,
    Line::Shake,
    // A page always goes with the screen.
    #[cfg(not(target_arch = "wasm32"))]
    Line::Frames,
    Line::Back,
];

/// Lines of the usual resolutions. The first stands for all the screen has.
const LINES_OF: [u32; 9] = [0, 2160, 1440, 1200, 1080, 900, 720, 540, 480];
const SHADOWS: [(Shadows, &str); 3] = [(Shadows::High, "High"), (Shadows::Low, "Low"), (Shadows::Off, "Off")];
const WHOLE: [(Quality, &str); 3] = [(Quality::HIGH, "High"), (Quality::MEDIUM, "Medium"), (Quality::LOW, "Low")];
const SHAKES: [(f32, &str); 3] = [(1.0, "Full"), (0.5, "Half"), (0.0, "Off")];

/// The one after or before the one that is set, or the first if it is none of them.
fn next<T: Copy + PartialEq>(all: &[(T, &'static str)], now: T, step: i32) -> T {
    let to = all
        .iter()
        .position(|a| a.0 == now)
        .map_or(0, |i| (i as i32 + step).rem_euclid(all.len() as i32) as usize);
    all[to].0
}

fn name<T: PartialEq>(all: &[(T, &'static str)], now: T) -> &'static str {
    all.iter().find(|a| a.0 == now).map_or("Custom", |a| a.1)
}

/// The resolutions there are on a screen of this size, from all of it down.
fn resolutions(screen: UVec2) -> Vec<u32> {
    let all = LINES_OF.into_iter();
    all.filter(|l| *l == 0 || points(screen, *l).is_some()).collect()
}

/// Which of them is on.
fn resolution(screen: UVec2, lines: u32) -> usize {
    let all = resolutions(screen);
    // One that does not fit on the screen any more is all of it.
    all.iter().position(|l| *l == lines).unwrap_or(0)
}

fn on(is: bool) -> &'static str {
    if is { "On" } else { "Off" }
}

impl Line {
    fn name(self) -> &'static str {
        match self {
            Self::Quality => "Quality",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Display => "Display",
            Self::Resolution => "Resolution",
            Self::Shadows => "Shadows",
            Self::Smoothing => "Smooth edges",
            Self::Glow => "Glow",
            Self::Grass => "Grass",
            Self::Shake => "Screen shake",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Frames => "Frame limit",
            Self::Back => "Back",
        }
    }

    fn value(self, now: &Now, setup: &Setup) -> String {
        let q = &now.quality;
        match self {
            Self::Quality => name(&WHOLE, *q),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Display => {
                if now.full.0 {
                    "Fullscreen"
                } else {
                    "Window"
                }
            }
            Self::Resolution => {
                let lines = resolutions(now.screen)[resolution(now.screen, q.lines)];
                let p = points(now.screen, lines).unwrap_or(now.screen);
                return format!("{} \u{d7} {}", p.x, p.y);
            }
            Self::Shadows => name(&SHADOWS, q.shadows),
            Self::Smoothing => on(q.smooth),
            Self::Glow => on(q.glow),
            Self::Grass => on(q.grass),
            Self::Shake => name(&SHAKES, now.shake.0),
            _ => setting(self.name(), setup).unwrap_or(""),
        }
        .into()
    }

    fn turn(self, step: i32, now: &mut Now, setup: &mut Setup) {
        let q = &mut now.quality;
        match self {
            Self::Quality => *q = next(&WHOLE, *q, step),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Display => now.full.0 = !now.full.0,
            Self::Resolution => {
                let all = resolutions(now.screen);
                let at = resolution(now.screen, q.lines) as i32 + step;
                q.lines = all[at.rem_euclid(all.len() as i32) as usize];
            }
            Self::Shadows => q.shadows = next(&SHADOWS, q.shadows, step),
            Self::Smoothing => q.smooth = !q.smooth,
            Self::Glow => q.glow = !q.glow,
            Self::Grass => q.grass = !q.grass,
            Self::Shake => now.shake.0 = next(&SHAKES, now.shake.0, step),
            _ => turn(self.name(), step, setup),
        }
    }
}

#[derive(Component)]
struct Page;
#[derive(Component)]
struct Bar(usize);
#[derive(Component)]
struct Value(usize);

/// Close it from outside.
pub fn close(commands: &mut Commands) {
    commands.run_system_cached(leave);
}

fn leave(mut commands: Commands, page: Query<Entity, With<Page>>) {
    commands.remove_resource::<Graphics>();
    page.iter().for_each(|e| commands.entity(e).despawn());
}

/// Pictures and tests look the same for everybody, so only a game in a window has settings of its own.
fn load(window: Option<Res<bevy::winit::WinitSettings>>, mut quality: ResMut<Quality>, mut shake: ResMut<Shake>, mut full: ResMut<Full>) {
    if std::env::args().any(|a| a == "--low") {
        *quality = Quality::LOW;
    } else if window.is_some()
        && let Some((q, s, f)) = crate::store::read(FILE).and_then(|t| ron::from_str(&t).ok())
    {
        (*quality, *shake, *full) = (q, s, f);
    }
}

fn keep(
    window: Option<Res<bevy::winit::WinitSettings>>,
    quality: Res<Quality>,
    shake: Res<Shake>,
    full: Res<Full>,
    eye: Option<ResMut<Eye>>,
    mut screen: Query<&mut Window, With<PrimaryWindow>>,
    mut had: Local<Option<(Quality, Shake, Full)>>,
) {
    if let Some(mut eye) = eye {
        eye.steady = shake.0;
    }
    let mode = if full.0 {
        WindowMode::BorderlessFullscreen(MonitorSelection::Current)
    } else {
        WindowMode::Windowed
    };
    // A page is not ours to make larger.
    for mut w in screen.iter_mut().filter(|w| w.mode != mode && !cfg!(target_arch = "wasm32")) {
        w.mode = mode;
    }
    let now = (*quality, *shake, *full);
    // The first time it is only what was read.
    if had.replace(now).is_none_or(|h| h == now) || window.is_none() {
        return;
    }
    if let Ok(t) = ron::to_string(&now)
        && let Err(e) = crate::store::write(FILE, &t)
    {
        warn!("could not keep the graphics settings: {e}");
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut page: ResMut<Graphics>,
    mut settings: Settings,
    mut setup: ResMut<Setup>,
    mut commands: Commands,
    mut sounds: MessageWriter<Play>,
) {
    let clicked = page.clicked.take();
    // Not the press that opened it.
    if page.is_added() {
        return;
    }
    let (mut x, mut y, go, back, start) = pressed(&keys, &pads);
    let push = pads.iter().map(|p| p.left_stick()).find(|s| s.length() > 0.6);
    if let (Some(s), false) = (push, page.pushed) {
        if s.x.abs() > s.y.abs() {
            x = s.x.signum() as i32;
        } else {
            y = -s.y.signum() as i32;
        }
    }
    page.pushed = push.is_some();
    if y != 0 {
        page.row = (page.row as i32 + y).rem_euclid(LINES.len() as i32) as usize;
        sounds.write(Play::new("menu_move"));
    }
    if let Some(i) = clicked {
        page.row = i;
    }
    let go = go || clicked.is_some();
    let line = LINES[page.row];
    if back || start || go && line == Line::Back || pads.iter().any(|p| p.just_pressed(GamepadButton::East)) {
        sounds.write(Play::new("menu_back"));
        return close(&mut commands);
    }
    let step = if x != 0 { x } else { go as i32 };
    if step != 0 && line != Line::Back {
        sounds.write(Play::new(if go { "menu_ok" } else { "menu_move" }));
        let mut now = settings.now();
        line.turn(step, &mut now, &mut setup);
        settings.set(now);
    }
}

fn build(art: &Art, commands: &mut Commands) {
    // Solid behind the words. The other side stays clear, to see what a setting does.
    let shade = |a| Color::srgba(0.004, 0.008, 0.025, a);
    commands
        .spawn((
            Page,
            GlobalZIndex(14),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: vh(0.6),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(shade(1.0), 0.0),
                ColorStop::percent(shade(1.0), 48.0),
                ColorStop::percent(shade(0.75), 54.0),
                ColorStop::percent(shade(0.0), 70.0),
            ])),
        ))
        .with_children(|p| {
            p.spawn((
                art.loud("Graphics", 9.0, Color::WHITE),
                Node {
                    margin: UiRect::new(vw(6.6), vw(0), vh(0), vh(2)),
                    ..default()
                },
            ));
            for (i, line) in LINES.iter().enumerate() {
                p.spawn((
                    Bar(i),
                    Node {
                        width: vw(54),
                        height: vh(6.0),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(vw(7)),
                        border: UiRect::left(vh(0.9)),
                        ..default()
                    },
                    BorderColor::all(Color::NONE),
                    BackgroundGradient::default(),
                ))
                .observe(move |_: On<PointerOver>, page: Option<ResMut<Graphics>>| {
                    if let Some(mut p) = page {
                        p.row = i;
                    }
                })
                .observe(move |on: On<PointerPress>, page: Option<ResMut<Graphics>>| {
                    if let Some(mut p) = page.filter(|_| on.button == PointerButton::Primary) {
                        p.clicked = Some(i);
                    }
                })
                .with_children(|p| {
                    p.spawn((art.loud(line.name(), 4.6, Color::WHITE), Pickable::IGNORE));
                    p.spawn((
                        Value(i),
                        text("", 3.0, Color::srgb(0.7, 0.86, 1.0)),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: vw(32),
                            ..default()
                        },
                    ));
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn draw(
    page: Res<Graphics>,
    art: Res<Art>,
    settings: Settings,
    setup: Res<Setup>,
    shown: Query<(), With<Page>>,
    mut bars: Query<(&Bar, &mut BackgroundGradient, &mut BorderColor)>,
    mut values: Query<(&Value, &mut Text)>,
    mut commands: Commands,
) {
    if shown.is_empty() {
        return build(&art, &mut commands);
    }
    for (b, mut fill, mut edge) in &mut bars {
        let on = b.0 == page.row;
        fill.set_if_neq(if on {
            hud::slab(hud::side(0), 0.95)
        } else {
            BackgroundGradient::default()
        });
        edge.set_if_neq(BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }));
    }
    let now = settings.now();
    for (v, mut t) in &mut values {
        let s = LINES[v.0].value(&now, &setup);
        t.set_if_neq(Text(if v.0 == page.row && !s.is_empty() {
            format!("\u{2039}  {s}  \u{203a}")
        } else {
            s
        }));
    }
}
