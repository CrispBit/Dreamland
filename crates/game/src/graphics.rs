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
use dreamland_engine::WEBGL;
use dreamland_engine::quality::{Dlaa, Dlss, Edges, Quality, RayCard, Shadows, points};
use dreamland_engine::view::Target;
use serde::{Deserialize, Serialize};
use std::time::Duration;

const FILE: &str = "graphics.ron";

pub fn plugin(app: &mut App) {
    app.init_resource::<Quality>()
        .init_resource::<Dlss>()
        .init_resource::<RayCard>()
        .init_resource::<Shake>()
        .init_resource::<Display>()
        .init_resource::<Pending>()
        .init_resource::<Saved>()
        .add_systems(Startup, load)
        .add_systems(
            Update,
            (work.run_if(resource_exists::<Graphics>), draw.run_if(resource_exists::<Graphics>)).chain(),
        )
        .add_systems(
            PostUpdate,
            (
                settle,
                keep.run_if(
                    resource_changed::<Quality>
                        .or_else(resource_changed::<Pending>)
                        .or_else(resource_changed::<Shake>)
                        .or_else(resource_changed::<Display>),
                ),
            )
                .chain(),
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

#[derive(Resource, Default)]
struct Saved(Quality, Shake, Display);

fn read() -> Option<(Quality, Shake, Display)> {
    parse(&crate::store::read(FILE)?)
}

fn parse(text: &str) -> Option<(Quality, Shake, Display)> {
    let (mut q, s, d) = whole(text)?;
    q.rays &= text.split(':').any(|key| key.trim_end().ends_with("rays"));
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
    let alt = keys.pressed(KeyCode::AltLeft) && keys.just_pressed(KeyCode::Enter);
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

const SETTLE: Duration = Duration::from_millis(350);

#[derive(Resource, Default)]
struct Pending(Option<(Quality, Duration)>);

impl Pending {
    fn selected(&self, applied: Quality) -> Quality {
        self.0.map_or(applied, |(q, _)| q)
    }
}

fn settle(mut pending: ResMut<Pending>, page: Option<Res<Graphics>>, time: Res<Time<Real>>, mut quality: ResMut<Quality>) {
    if let Some((q, due)) = pending.0
        && (page.is_none() || time.elapsed() >= due)
    {
        quality.set_if_neq(q);
        pending.0 = None;
    }
}

#[derive(bevy::ecs::system::SystemParam)]
struct Settings<'w, 's> {
    quality: Res<'w, Quality>,
    pending: ResMut<'w, Pending>,
    time: Res<'w, Time<Real>>,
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
            quality: self.pending.selected(*self.quality),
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
        if now.quality != self.pending.selected(*self.quality) {
            self.pending.0 = (now.quality != *self.quality).then_some((now.quality, self.time.elapsed() + SETTLE));
        }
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
    let all = LINES
        .iter()
        .copied()
        .filter(|l| !WEBGL || !matches!(l, Line::Corners | Line::Shafts | Line::Focus));
    #[cfg(not(target_arch = "wasm32"))]
    let all = all.filter(|l| *l != Line::Rays || rays.0);
    all.collect()
}

/// Lines of the usual resolutions. The first stands for all the screen has.
const LINES_OF: [u32; 9] = [0, 2160, 1440, 1200, 1080, 900, 720, 540, 480];
const SHADOWS: [(Shadows, &str); 3] = [(Shadows::High, "High"), (Shadows::Low, "Low"), (Shadows::Off, "Off")];
const EDGES: [(Edges, &str); 8] = [
    (Edges::Dlss(Dlaa::Native), "DLAA"),
    (Edges::Dlss(Dlaa::Quality), "DLSS Quality"),
    (Edges::Dlss(Dlaa::Balanced), "DLSS Balanced"),
    (Edges::Dlss(Dlaa::Performance), "DLSS Performance"),
    (Edges::Temporal, "TAA"),
    (Edges::Smaa, "SMAA"),
    (Edges::Fxaa, "FXAA"),
    (Edges::Off, "Off"),
];

/// The kinds of anti-aliasing this computer has.
fn edges(dlss: Dlss) -> &'static [(Edges, &'static str)] {
    if WEBGL {
        &[(Edges::Smaa, "MSAA 4x"), (Edges::Fxaa, "FXAA"), (Edges::Off, "Off")]
    } else if dlss.0 {
        &EDGES
    } else {
        &EDGES[4..]
    }
}

const HIGH: Quality = Quality {
    rays: false,
    ..Quality::HIGH
};
const FAST: Quality = Quality {
    lines: 1080,
    edges: Edges::Fxaa,
    ..Quality::LOW
};
const WHOLE: &[(Quality, &str)] = &[
    (Quality::HIGH, "Ultra"),
    (HIGH, "High"),
    (Quality::MEDIUM, "Medium"),
    (FAST, "Fast"),
    (Quality::LOW, "Low"),
];

fn presets(rays: RayCard) -> &'static [(Quality, &'static str)] {
    if rays.0 { WHOLE } else { &WHOLE[1..] }
}

fn preset(now: &Now) -> Quality {
    Quality {
        rays: now.rays.0 && now.quality.rays,
        ..now.quality
    }
}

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
            Self::Corners if cfg!(target_arch = "wasm32") => "Contact shadows",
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
            Self::Quality => name(presets(now.rays), preset(now)),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Display => name(Display::all(), now.full),
            Self::Resolution => {
                let lines = resolutions(now.screen)[resolution(now.screen, q.lines)];
                let p = points(now.screen, lines).unwrap_or(now.screen);
                return format!("{} \u{d7} {}", p.x, p.y);
            }
            Self::Shadows => name(&SHADOWS, q.shadows),
            Self::Smoothing => name(edges(now.dlss), q.edges.here(now.dlss)),
            Self::Glow => on(q.glow),
            Self::Grass => on(q.grass),
            #[cfg(not(target_arch = "wasm32"))]
            Self::Rays => on(q.rays),
            // They find that by the way.
            #[cfg(not(target_arch = "wasm32"))]
            Self::Corners if q.rays && now.rays.0 => "Ray traced",
            Self::Corners => on(q.corners),
            Self::Shafts => on(q.shafts),
            Self::Focus => on(q.focus),
            Self::Shake => name(&SHAKES, now.shake.0),
            _ => return setting(self.name(), setup).unwrap_or_default().into(),
        }
        .into()
    }

    fn turn(self, step: i32, now: &mut Now, setup: &mut Setup) {
        let q = &mut now.quality;
        match self {
            Self::Quality => now.quality = next(presets(now.rays), preset(now), step),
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
    mut saved: ResMut<Saved>,
) {
    if window.is_some() {
        let first = if cfg!(target_arch = "wasm32") { FAST } else { HIGH };
        (*quality, *shake, *full) = read().unwrap_or((first, Shake::default(), Display::default()));
        *saved = Saved(*quality, *shake, *full);
        if cfg!(target_arch = "wasm32") || std::env::args().any(|a| a == "--window") {
            *full = Display::Window;
        }
    }
    // `quality=(edges:Smaa,shafts:false)` is the best of everything but for that, to compare.
    let asked = std::env::args().find_map(|a| ron::from_str(a.strip_prefix("quality=")?).ok());
    if let Some(asked) = asked {
        *quality = asked;
    } else if std::env::args().any(|a| a == "--low") {
        *quality = Quality::LOW;
    }
}

fn keep(
    window: Option<Res<bevy::winit::WinitSettings>>,
    (quality, pending, shake, full): (Res<Quality>, Res<Pending>, Res<Shake>, Res<Display>),
    mut saved: ResMut<Saved>,
    eye: Option<ResMut<Eye>>,
    mut screen: Query<&mut Window, With<PrimaryWindow>>,
    mut had: Local<Option<(Quality, Shake, Display)>>,
) {
    let quality = pending.selected(*quality);
    if let Some(mut eye) = eye {
        eye.steady = shake.0;
    }
    // At the first PostUpdate the window has a monitor, but the splash has not shown it yet.
    if full.is_changed() && !cfg!(target_arch = "wasm32") {
        let mode = full.mode();
        for mut w in screen.iter_mut().filter(|w| w.mode != mode) {
            w.mode = mode;
        }
    }
    let now = (quality, *shake, *full);
    let Some(old) = had.replace(now) else { return };
    if now == old || window.is_none() {
        return;
    }
    if quality != old.0 {
        saved.0 = quality;
    }
    if *shake != old.1 {
        saved.1 = *shake;
    }
    if *full != old.2 {
        saved.2 = *full;
    }
    if let Ok(t) = ron::to_string(&(saved.0, saved.1, saved.2))
        && let Err(e) = crate::store::write(FILE, &t)
    {
        warn!("could not keep the graphics settings: {e}");
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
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
    let (mut x, mut y, go, back, start) = pressed(&keys, &pads, &binds);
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

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn up_attack_does_not_toggle_fullscreen() {
        for (alt, expected) in [(KeyCode::AltRight, Display::Borderless), (KeyCode::AltLeft, Display::Window)] {
            let mut keys = ButtonInput::default();
            keys.press(alt);
            keys.press(KeyCode::Enter);
            let mut app = App::new();
            app.insert_resource(keys).init_resource::<Display>().add_systems(PreUpdate, toggle);
            app.update();
            assert_eq!(*app.world().resource::<Display>(), expected);
        }
    }

    #[test]
    fn only_the_last_choice_reaches_the_renderer_on_timeout_or_close() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .init_resource::<Graphics>()
            .insert_resource(Quality::LOW)
            .insert_resource(Pending(Some((Quality::HIGH, SETTLE))))
            .add_systems(PostUpdate, settle);
        app.update();
        assert_eq!(*app.world().resource::<Quality>(), Quality::LOW);
        app.insert_resource(Pending(Some((FAST, SETTLE * 2))));
        app.world_mut().resource_mut::<Time<Real>>().advance_by(SETTLE);
        app.update();
        assert_eq!(*app.world().resource::<Quality>(), Quality::LOW);
        app.world_mut().resource_mut::<Time<Real>>().advance_by(SETTLE);
        app.update();
        assert_eq!(*app.world().resource::<Quality>(), FAST);
        app.insert_resource(Pending(Some((HIGH, SETTLE * 3))));
        app.world_mut().remove_resource::<Graphics>();
        app.update();
        assert_eq!(*app.world().resource::<Quality>(), HIGH);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_hidden_window_takes_the_chosen_mode_before_it_is_shown() {
        for (saved, expected) in [
            (None, WindowMode::BorderlessFullscreen(MonitorSelection::Current)),
            (Some(Display::Window), WindowMode::Windowed),
            (
                Some(Display::Exclusive),
                WindowMode::Fullscreen(MonitorSelection::Current, VideoModeSelection::Current),
            ),
        ] {
            let mut app = App::new();
            app.init_resource::<Quality>()
                .init_resource::<Pending>()
                .init_resource::<Shake>()
                .init_resource::<Saved>()
                .insert_resource(saved.unwrap_or_default())
                .add_systems(PostUpdate, keep);
            let id = app
                .world_mut()
                .spawn((
                    PrimaryWindow,
                    Window {
                        visible: false,
                        ..default()
                    },
                ))
                .id();
            app.update();
            let window = app.world().get::<Window>(id).unwrap();
            assert!(!window.visible);
            assert_eq!(window.mode, expected);
        }
    }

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
        let high = ron::to_string(&(Quality::HIGH, Shake(1.0), Display::Window)).unwrap();
        assert_eq!(parse(&high).unwrap().0, Quality::HIGH);
        assert_eq!(parse(&high.replace("rays:true,", "")).unwrap().0, HIGH);
    }
}
