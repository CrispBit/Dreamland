//! How much work the picture is, how much it shakes, and how many there are a second. Reached from the
//! main menu and from pause. None of it touches words or menus.

use crate::camera::Eye;
use crate::hud::{self, Art, text};
use crate::menu::{pressed, setting, turn};
use crate::sound::Play;
use crate::{Screen, Setup};
use bevy::picking::events::{PointerOver, PointerPress};
use bevy::prelude::*;
use bevy::window::{MonitorSelection, PrimaryWindow, VideoModeSelection, WindowMode};
use dreamland_engine::quality::{Dlaa, Dlss, Edges, Quality, RayCard, Shadows, points};
use dreamland_engine::view::Target;
use serde::{Deserialize, Serialize};

const FILE: &str = "graphics.ron";

pub fn plugin(app: &mut App) {
    app.init_resource::<Quality>()
        .init_resource::<Dlss>()
        .init_resource::<RayCard>()
        .init_resource::<Shake>()
        .init_resource::<Display>()
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (
                (work.run_if(resource_exists::<Graphics>), draw.run_if(resource_exists::<Graphics>)).chain(),
                keep.run_if(
                    resource_changed::<Quality>
                        .or_else(resource_changed::<Shake>)
                        .or_else(resource_changed::<Display>),
                ),
            ),
        )
        .add_systems(OnExit(Screen::Fight), leave)
        .add_systems(OnExit(Screen::Story), leave);
    // Before anybody else looks at the keys.
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(PreUpdate, toggle.after(bevy::input::InputSystems));
}

/// How much of the camera's shaking there is to see.
#[derive(Resource, Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Shake(f32);

impl Default for Shake {
    fn default() -> Self {
        Self(1.0)
    }
}

/// How the game sits on the screen. On a page that is up to the browser.
#[derive(Resource, Clone, Copy, PartialEq, Default, Debug, Serialize, Deserialize)]
pub enum Display {
    /// A window as large as the screen: going to another program and back is instant.
    #[default]
    Borderless,
    /// The screen is ours alone.
    Exclusive,
    Window,
}

impl Display {
    /// Wayland gives no program the screen for itself.
    #[cfg(not(target_arch = "wasm32"))]
    fn all() -> &'static [(Self, &'static str)] {
        const ALL: [(Display, &str); 3] = [
            (Display::Borderless, "Fullscreen"),
            (Display::Window, "Window"),
            (Display::Exclusive, "Exclusive fullscreen"),
        ];
        let wayland = cfg!(target_os = "linux")
            && ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
                .iter()
                .any(|v| std::env::var_os(v).is_some_and(|v| !v.is_empty()));
        &ALL[..if wayland { 2 } else { 3 }]
    }

    fn mode(self) -> WindowMode {
        match self {
            Self::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Current),
            Self::Exclusive => WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current),
            Self::Window => WindowMode::Windowed,
        }
    }
}

/// How the window begins, so that it is not first small and then large. `--window` starts in one.
pub fn first_mode() -> WindowMode {
    if cfg!(target_arch = "wasm32") || std::env::args().any(|a| a == "--window") {
        return WindowMode::Windowed;
    }
    match read().map(|r| r.2).unwrap_or_default() {
        // There is no saying yet which screen it will be on.
        Display::Borderless => WindowMode::BorderlessFullscreen(MonitorSelection::Primary),
        Display::Exclusive => WindowMode::Fullscreen(MonitorSelection::Primary, VideoModeSelection::Current),
        Display::Window => WindowMode::Windowed,
    }
}

fn read() -> Option<(Quality, Shake, Display)> {
    parse(&crate::store::read(FILE)?)
}

fn parse(text: &str) -> Option<(Quality, Shake, Display)> {
    let (mut q, s, d) = whole(text)?;
    // From before there were any: not for those who had chosen less than the best.
    q.rays &= text.contains("rays:") || q.shadows == Shadows::High;
    Some((q, s, d))
}

fn whole(text: &str) -> Option<(Quality, Shake, Display)> {
    ron::from_str(text).ok().or_else(|| {
        // Before there were three ways, it said whether it was one of two, and began in a window.
        #[derive(Deserialize)]
        struct Full(#[allow(dead_code)] bool);
        let (q, s, _): (_, _, Full) = ron::from_str(text).ok()?;
        Some((q, s, Display::default()))
    })
}

/// F11 and Alt+Enter, as everywhere, whatever is on the screen.
#[cfg(not(target_arch = "wasm32"))]
fn toggle(mut keys: ResMut<ButtonInput<KeyCode>>, mut display: ResMut<Display>, mut last: Local<Display>) {
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]) && keys.just_pressed(KeyCode::Enter);
    if alt {
        // It is not also for the menu.
        keys.clear_just_pressed(KeyCode::Enter);
    }
    if !alt && !keys.just_pressed(KeyCode::F11) {
        return;
    }
    *display = if *display == Display::Window {
        *last
    } else {
        *last = *display;
        Display::Window
    };
}

/// Everything the page changes, but for what is in [`Setup`], and what we draw to.
#[derive(Clone, Copy, PartialEq)]
struct Now {
    quality: Quality,
    shake: Shake,
    full: Display,
    screen: UVec2,
    dlss: Dlss,
    rays: RayCard,
}

#[derive(bevy::ecs::system::SystemParam)]
struct Settings<'w, 's> {
    quality: ResMut<'w, Quality>,
    shake: ResMut<'w, Shake>,
    full: ResMut<'w, Display>,
    dlss: Res<'w, Dlss>,
    rays: Res<'w, RayCard>,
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
            dlss: *self.dlss,
            rays: *self.rays,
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
    #[cfg(not(target_arch = "wasm32"))]
    Rays,
    #[cfg(not(target_arch = "wasm32"))]
    Corners,
    Shafts,
    Focus,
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
    #[cfg(not(target_arch = "wasm32"))]
    Line::Rays,
    #[cfg(not(target_arch = "wasm32"))]
    Line::Corners,
    Line::Shafts,
    Line::Focus,
    Line::Shake,
    // A page always goes with the screen.
    #[cfg(not(target_arch = "wasm32"))]
    Line::Frames,
    Line::Back,
];

/// Those there are on this computer.
fn lines(#[allow(unused)] rays: RayCard) -> Vec<Line> {
    let all = LINES.iter().copied();
    #[cfg(not(target_arch = "wasm32"))]
    let all = all.filter(|l| *l != Line::Rays || rays.0);
    all.collect()
}

/// Lines of the usual resolutions. The first stands for all the screen has.
const LINES_OF: [u32; 9] = [0, 2160, 1440, 1200, 1080, 900, 720, 540, 480];
const SHADOWS: [(Shadows, &str); 3] = [(Shadows::High, "High"), (Shadows::Low, "Low"), (Shadows::Off, "Off")];
const EDGES: [(Edges, &str); 7] = [
    (Edges::Dlss(Dlaa::Native), "DLAA"),
    (Edges::Dlss(Dlaa::Quality), "DLSS Quality"),
    (Edges::Dlss(Dlaa::Balanced), "DLSS Balanced"),
    (Edges::Dlss(Dlaa::Performance), "DLSS Performance"),
    (Edges::Temporal, "TAA"),
    (Edges::Smaa, "SMAA"),
    (Edges::Off, "Off"),
];

/// The kinds of anti-aliasing this computer has.
fn edges(dlss: Dlss) -> &'static [(Edges, &'static str)] {
    if dlss.0 { &EDGES } else { &EDGES[4..] }
}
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
            Self::Smoothing => "Anti-aliasing",
            Self::Glow => "Glow",
            Self::Grass => "Grass",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Rays => "Ray tracing",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Corners => "Ambient occlusion",
            Self::Shafts => "Light shafts",
            Self::Focus => "Depth of field",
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
            Self::Display => name(Display::all(), now.full),
            Self::Resolution => {
                let lines = resolutions(now.screen)[resolution(now.screen, q.lines)];
                let p = points(now.screen, lines).unwrap_or(now.screen);
                return format!("{} \u{d7} {}", p.x, p.y);
            }
            Self::Shadows => name(&SHADOWS, q.shadows),
            Self::Smoothing => name(&EDGES, q.edges.here(now.dlss)),
            Self::Glow => on(q.glow),
            Self::Grass => on(q.grass),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Rays => on(q.rays),
            // They find that by the way.
            #[cfg(not(target_arch = "wasm32"))]
            Self::Corners if q.rays && now.rays.0 => "Ray traced",
            #[cfg(not(target_arch = "wasm32"))]
            Self::Corners => on(q.corners),
            Self::Shafts => on(q.shafts),
            Self::Focus => on(q.focus),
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
            Self::Display => now.full = next(Display::all(), now.full, step),
            Self::Resolution => {
                let all = resolutions(now.screen);
                let at = resolution(now.screen, q.lines) as i32 + step;
                q.lines = all[at.rem_euclid(all.len() as i32) as usize];
            }
            Self::Shadows => q.shadows = next(&SHADOWS, q.shadows, step),
            Self::Smoothing => q.edges = next(edges(now.dlss), q.edges.here(now.dlss), step),
            Self::Glow => q.glow = !q.glow,
            Self::Grass => q.grass = !q.grass,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Rays => q.rays = !q.rays,
            #[cfg(not(target_arch = "wasm32"))]
            Self::Corners => q.corners = !q.corners,
            Self::Shafts => q.shafts = !q.shafts,
            Self::Focus => q.focus = !q.focus,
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
fn load(
    window: Option<Res<bevy::winit::WinitSettings>>,
    mut quality: ResMut<Quality>,
    mut shake: ResMut<Shake>,
    mut full: ResMut<Display>,
) {
    // `quality=(edges:Smaa,shafts:false)` is the best of everything but for that, to compare.
    let asked = std::env::args().find_map(|a| ron::from_str(a.strip_prefix("quality=")?).ok());
    if let Some(asked) = asked {
        *quality = asked;
    } else if std::env::args().any(|a| a == "--low") {
        *quality = Quality::LOW;
    } else if window.is_some()
        && let Some((q, s, f)) = read()
    {
        (*quality, *shake, *full) = (q, s, f);
    }
    if first_mode() == WindowMode::Windowed {
        *full = Display::Window;
    }
}

fn keep(
    window: Option<Res<bevy::winit::WinitSettings>>,
    quality: Res<Quality>,
    shake: Res<Shake>,
    full: Res<Display>,
    eye: Option<ResMut<Eye>>,
    mut screen: Query<&mut Window, With<PrimaryWindow>>,
    mut had: Local<Option<(Quality, Shake, Display)>>,
) {
    if let Some(mut eye) = eye {
        eye.steady = shake.0;
    }
    let mode = full.mode();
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
    let lines = lines(*settings.rays);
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
        page.row = (page.row as i32 + y).rem_euclid(lines.len() as i32) as usize;
        sounds.write(Play::new("menu_move"));
    }
    if let Some(i) = clicked {
        page.row = i;
    }
    let go = go || clicked.is_some();
    let line = lines[page.row];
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

fn build(art: &Art, rays: RayCard, commands: &mut Commands) {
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
                row_gap: vh(0.4),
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
            for (i, line) in lines(rays).into_iter().enumerate() {
                p.spawn((
                    Bar(i),
                    Node {
                        width: vw(54),
                        height: vh(5.4),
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
        return build(&art, *settings.rays, &mut commands);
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
    let lines = lines(now.rays);
    for (v, mut t) in &mut values {
        let s = lines[v.0].value(&now, &setup);
        t.set_if_neq(Text(if v.0 == page.row && !s.is_empty() {
            format!("\u{2039}  {s}  \u{203a}")
        } else {
            s
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_from_before_are_kept_but_for_the_window() {
        let new = ron::to_string(&(Quality::LOW, Shake(0.5), Display::Exclusive)).unwrap();
        assert_eq!(parse(&new), Some((Quality::LOW, Shake(0.5), Display::Exclusive)));
        let old = new.replace("Exclusive", "(false)");
        assert_ne!(old, new);
        assert_eq!(parse(&old), Some((Quality::LOW, Shake(0.5), Display::Borderless)));
        assert_eq!(parse("nonsense"), None);
        let before = new.replace("rays:false,", "");
        assert_ne!(before, new);
        assert_eq!(parse(&before), parse(&new));
    }
}
