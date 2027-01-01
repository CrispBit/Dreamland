//! The controls page: a keyboard, a mouse and a controller, painted with what each key and button does, and a
//! list to change it from. Pick something in the list, then press a key, or click one in the drawing. Or click
//! a key first, and pick what it is for from the menu that opens beside it.

use crate::Screen;
use crate::binds::{Act, Binds, Press, key_name};
use crate::hud::Art;
use crate::menu::pressed;
use crate::sound::Play;
use bevy::picking::events::{PointerMove, PointerPress};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (work, draw)
            .chain()
            // Asked for each: the first may just have closed the page.
            .distributive_run_if(resource_exists::<Pads>),
    )
    .add_systems(OnExit(Screen::Menu), |mut c: Commands| c.remove_resource::<Pads>());
}

/// The page is open while this is around.
#[derive(Resource, Default)]
pub struct Pads {
    row: usize,
    pub box_page: bool,
    device: Option<Entity>,
    /// Waiting for a key for the action in this row.
    listen: bool,
    /// Something was clicked in the drawing.
    clicked: Option<Click>,
    pick: Option<Pick>,
    /// What there is to say about the last change.
    said: String,
    old: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Click {
    Row(usize),
    Clear(usize),
    /// A key in the drawing, and where on the page it is.
    Press(Press, Vec2),
    /// A line of the menu beside one.
    Choice(usize),
    /// Beside everything.
    Off,
}

/// A key of the drawing whose use is being chosen.
#[derive(Clone, Copy, PartialEq)]
struct Pick {
    press: Press,
    place: Vec2,
    /// The line of the menu it is at: every action, and nothing.
    at: usize,
}

/// Columns of that menu.
const ACROSS: usize = 3;

/// Put `p` on `act`, or on nothing, and say what that changed.
fn assign(b: &mut Binds, act: Option<Act>, p: Press) -> String {
    let had = b.of(p);
    let alone = had.is_some_and(|a| {
        if matches!(p, Press::Box(_)) {
            b.box_presses(a).count() == 1
        } else {
            b.all(a).count() == 1
        }
    });
    match (act.or(had), had) {
        (None, _) => return String::new(),
        // There already.
        (Some(_), Some(h)) if act == Some(h) => return format!("{} is on {}", p.name(), h.name()),
        (Some(a), _) => b.give(a, p),
    }
    match had {
        Some(a) if alone => format!("{} now has nothing", a.name()),
        Some(a) if act.is_none() => format!("{} is off {}", p.name(), a.name()),
        Some(a) => format!("{} was on {}", p.name(), a.name()),
        None => String::new(),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Act(Act),
    CStick(bool),
    Swap,
    Keys,
    Pad,
    Device,
    Profile,
    ResetBox,
    Switch,
    Done,
}

fn rows(box_page: bool) -> [Row; 21] {
    let settings = if box_page {
        [Row::CStick(true), Row::Swap, Row::Device, Row::Profile, Row::ResetBox]
    } else {
        [Row::CStick(false), Row::CStick(true), Row::Swap, Row::Keys, Row::Pad]
    };
    std::array::from_fn(|i| match i {
        0..14 => Row::Act(Act::ALL[i]),
        14..19 => settings[i - 14],
        19 => Row::Switch,
        _ => Row::Done,
    })
}

impl Pads {
    fn device(&self, b: &Binds) -> Option<Entity> {
        self.device
            .filter(|e| b.connected.contains_key(e))
            .or(b.last_pad)
            .or_else(|| b.connected.keys().next().copied())
    }

    fn clear(&mut self, b: &mut Binds, a: Act) {
        if self.box_page {
            b.box_buttons.insert(a, default());
            self.said = format!("{} has no box button", a.name());
        } else {
            b.clear(a);
            self.said = format!("{} now has nothing", a.name());
        }
    }
}

#[derive(Component)]
struct Page;

/// Close it from outside.
pub fn close(commands: &mut Commands) {
    commands.run_system_cached(leave);
}

fn leave(mut commands: Commands, page: Query<Entity, With<Page>>) {
    commands.remove_resource::<Pads>();
    page.iter().for_each(|e| commands.entity(e).despawn());
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    pads: Query<&Gamepad>,
    mut page: ResMut<Pads>,
    mut binds: ResMut<Binds>,
    shown: Query<Entity, With<Page>>,
    mut commands: Commands,
    mut sounds: MessageWriter<Play>,
    shoot: Option<Res<crate::shoot::Plan>>,
    mut pushed: Local<bool>,
) {
    if !page.old {
        // Opened by this very press.
        page.old = true;
        return;
    }
    let click = page.bypass_change_detection().clicked.take();
    let before = binds.last_changed();
    let box_page = page.box_page;
    let rows = rows(box_page);
    let at = rows[page.row];
    if let (true, Row::Act(act)) = (page.listen, at) {
        let key = keys
            .get_just_pressed()
            .filter(|k| !box_page || **k == KeyCode::Escape)
            .map(|k| Press::Key(*k));
        let button = binds.connected.keys().filter_map(|&e| {
            let g = *pads.get(e).ok()?.get_just_pressed().next()?;
            if g == GamepadButton::Start {
                return Some(Press::Pad(g));
            }
            (binds.is_box(e) == box_page).then(|| if box_page { Press::Box(g) } else { Press::Pad(g) })
        });
        // The left one is for clicking, so it is given by clicking it in the drawing.
        let other = mouse
            .get_just_pressed()
            .filter(|m| !box_page && **m != MouseButton::Left)
            .map(|m| Press::Mouse(*m));
        let hit = key.chain(button).chain(other).next().or(match click {
            Some(Click::Press(p, _)) => Some(p),
            _ => None,
        });
        match hit {
            Some(Press::Key(KeyCode::Escape) | Press::Pad(GamepadButton::Start) | Press::Box(GamepadButton::Start)) => {
                page.listen = false;
                page.said.clear();
                sounds.write(Play::new("menu_back"));
            }
            Some(p) if p.free() => {
                page.listen = false;
                // Pressing one it has takes it off.
                let to = Some(act).filter(|a| binds.of(p) != Some(*a));
                page.said = assign(&mut binds, to, p);
                sounds.write(Play::new("menu_ok"));
            }
            Some(p) => page.said = format!("{} cannot be changed", p.name()),
            None => {
                if let Some(Click::Row(i)) = click {
                    page.row = i;
                    page.listen = matches!(rows[i], Row::Act(_));
                } else if click == Some(Click::Off) {
                    page.listen = false;
                    page.said.clear();
                } else if click == Some(Click::Clear(page.row)) {
                    page.listen = false;
                    page.clear(&mut binds, act);
                }
            }
        }
    } else if let Some(mut pick) = page.pick {
        let (x, y, mut go, back, start) = pressed(&keys, &pads, &binds);
        let acts: Vec<_> = Act::ALL.into_iter().map(Some).chain([None]).collect();
        let n = acts.len() as i32;
        if (x, y) != (0, 0) {
            pick.at = (pick.at as i32 + x + y * ACROSS as i32).rem_euclid(n) as usize;
            page.pick = Some(pick);
            sounds.write(Play::new("menu_move"));
        }
        let mut close = back || start || pads.iter().any(|p| p.just_pressed(GamepadButton::East));
        match click {
            Some(Click::Choice(i)) => (pick.at, go) = (i, true),
            // The list does as well.
            Some(Click::Row(i)) if matches!(rows[i], Row::Act(_)) => (pick.at, go) = (i, true),
            Some(Click::Press(p, place)) if p != pick.press => page.pick = chosen(&binds, p, place),
            Some(_) => close = true,
            None => {}
        }
        if go && !close {
            let to = acts[pick.at.min(acts.len() - 1)];
            page.said = assign(&mut binds, to, pick.press);
            if let Some(i) = to.and_then(|a| rows.iter().position(|r| *r == Row::Act(a))) {
                page.row = i;
            }
            page.pick = None;
            sounds.write(Play::new("menu_ok"));
        } else if close {
            page.pick = None;
            sounds.write(Play::new("menu_back"));
        }
    } else {
        let (x, mut y, mut go, back, start) = pressed(&keys, &pads, &binds);
        let s = pads.iter().map(|p| p.left_stick().y).find(|y| y.abs() > 0.6);
        if let (Some(s), false) = (s, *pushed) {
            y = -s.signum() as i32;
        }
        *pushed = s.is_some();
        let cancel = back || start || pads.iter().any(|p| p.just_pressed(GamepadButton::East));
        if y != 0 {
            page.row = (page.row as i32 + y).rem_euclid(rows.len() as i32) as usize;
            sounds.write(Play::new("menu_move"));
        }
        match click {
            Some(Click::Row(i)) => {
                page.row = i;
                go = true;
            }
            Some(Click::Clear(i)) => page.row = i,
            Some(Click::Press(p, place)) if p.free() => {
                if let Some(i) = binds.of(p).and_then(|a| rows.iter().position(|b| *b == Row::Act(a))) {
                    page.row = i;
                }
                page.pick = chosen(&binds, p, place);
                page.said.clear();
                sounds.write(Play::new("menu_ok"));
            }
            Some(Click::Press(p, _)) => page.said = format!("{} cannot be changed", p.name()),
            Some(_) => {}
            None => {}
        }
        let clear = matches!(click, Some(Click::Clear(_)))
            || keys.any_just_pressed([KeyCode::Backspace, KeyCode::Delete])
            || pads.iter().any(|p| p.just_pressed(GamepadButton::West));
        let at = rows[page.row];
        go |= x != 0 && matches!(at, Row::CStick(_) | Row::Swap | Row::Pad | Row::Profile | Row::Device);
        if go {
            sounds.write(Play::new("menu_ok"));
            page.said.clear();
        }
        match at {
            _ if cancel => {
                sounds.write(Play::new("menu_back"));
                shown.iter().for_each(|e| commands.entity(e).despawn());
                commands.remove_resource::<Pads>();
            }
            Row::Act(a) if clear => page.clear(&mut binds, a),
            Row::Act(_) if go => page.listen = true,
            Row::CStick(false) if go => binds.key_tilt = !binds.key_tilt,
            Row::CStick(true) if go && box_page => binds.box_tilt = !binds.box_tilt,
            Row::Swap if go && box_page => binds.box_swap = !binds.box_swap,
            Row::Device if go => {
                if let Some(e) = page.device(&binds) {
                    let devices = binds.connected.keys().copied();
                    page.device = if x < 0 {
                        devices.rev().cycle().skip_while(|&p| p != e).nth(1)
                    } else {
                        devices.cycle().skip_while(|&p| p != e).nth(1)
                    };
                }
            }
            Row::Profile if go => {
                if let Some(e) = page.device(&binds) {
                    let key = binds.connected[&e].key.clone();
                    let mode = binds.overrides.get(&key).copied();
                    match crate::select::round(&[None, Some(true), Some(false)], mode, if x < 0 { -1 } else { 1 }) {
                        Some(on) => binds.overrides.insert(key, on),
                        None => binds.overrides.remove(&key),
                    };
                }
            }
            Row::ResetBox if go || clear => {
                binds.reset_box();
                page.said = "Box controls restored".into();
            }
            Row::Switch if go => {
                page.box_page = !box_page;
                page.device = page.device(&binds);
                page.row = 0;
            }
            Row::CStick(true) if go => {
                let i = binds.cube as usize;
                binds.pad_tilt[i] = !binds.pad_tilt[i];
            }
            Row::Swap if go => binds.swap = !binds.swap,
            Row::Keys | Row::Pad if clear || at == Row::Keys && go => {
                binds.reset(at == Row::Pad);
                page.said = "Back to how it was at first".into();
            }
            Row::Pad if go => binds.cube = !binds.cube,
            Row::Done if go => {
                shown.iter().for_each(|e| commands.entity(e).despawn());
                commands.remove_resource::<Pads>();
            }
            _ => {}
        }
    }
    if binds.last_changed() != before && shoot.is_none() {
        binds.save();
    }
}

/// Start choosing what a key is for, from what it does now.
fn chosen(b: &Binds, press: Press, place: Vec2) -> Option<Pick> {
    let had = b.of(press);
    let at = had.map_or(0, |h| Act::ALL.into_iter().position(|a| a == h).unwrap_or(0));
    press.free().then_some(Pick { press, place, at })
}

/// The keys of a keyboard, row by row: how wide each is, in keys. No key is a gap.
pub fn keyboard() -> Vec<Vec<(Option<KeyCode>, f32)>> {
    use KeyCode::*;
    let row = |first: &[(KeyCode, f32)], plain: &[KeyCode], last: &[(KeyCode, f32)], side: [Option<KeyCode>; 3]| {
        let ends = |l: &[(KeyCode, f32)]| l.iter().map(|(k, w)| (Some(*k), *w)).collect::<Vec<_>>();
        let mut all = ends(first);
        all.extend(plain.iter().map(|k| (Some(*k), 1.0)));
        all.extend(ends(last));
        if side.iter().any(Option::is_some) {
            all.push((None, 0.3));
            all.extend(side.map(|k| (k, 1.0)));
        }
        all
    };
    let digits = [
        Backquote, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9, Digit0, Minus, Equal,
    ];
    let top = [
        KeyQ,
        KeyW,
        KeyE,
        KeyR,
        KeyT,
        KeyY,
        KeyU,
        KeyI,
        KeyO,
        KeyP,
        BracketLeft,
        BracketRight,
    ];
    let home = [KeyA, KeyS, KeyD, KeyF, KeyG, KeyH, KeyJ, KeyK, KeyL, Semicolon, Quote];
    let low = [KeyZ, KeyX, KeyC, KeyV, KeyB, KeyN, KeyM, Comma, Period, Slash];
    let none = [None; 3];
    vec![
        row(&[], &digits, &[(Backspace, 2.0)], [Some(Insert), Some(Home), Some(PageUp)]),
        row(&[(Tab, 1.5)], &top, &[(Backslash, 1.5)], [Some(Delete), Some(End), Some(PageDown)]),
        row(&[(CapsLock, 1.75)], &home, &[(Enter, 2.25)], none),
        row(&[(ShiftLeft, 2.25)], &low, &[(ShiftRight, 2.75)], [None, Some(ArrowUp), None]),
        row(
            &[(ControlLeft, 1.25), (SuperLeft, 1.25), (AltLeft, 1.25), (Space, 6.25)],
            &[],
            &[(AltRight, 1.25), (SuperRight, 1.25), (ContextMenu, 1.25), (ControlRight, 1.25)],
            [Some(ArrowLeft), Some(ArrowDown), Some(ArrowRight)],
        ),
    ]
}

pub const DARK: Color = Color::srgb(0.085, 0.10, 0.145);
pub const SHELL: Color = Color::srgb(0.15, 0.17, 0.225);
pub const EDGE: Color = Color::srgb(0.28, 0.32, 0.42);
pub const PALE: Color = Color::srgb(0.88, 0.92, 0.98);
pub const SOFT: Color = Color::srgba(0.75, 0.82, 0.92, 0.62);

/// Draws on a page 1600 by 900, at whatever size the window makes that.
#[derive(Clone, Copy)]
pub struct Pen {
    pub k: f32,
    /// The action being looked at stands out.
    pub lit: Option<Act>,
    /// And so does the key being changed.
    pub pick: Option<Press>,
}

impl Pen {
    pub fn at(self, x: f32, y: f32, w: f32, h: f32) -> Node {
        Node {
            position_type: PositionType::Absolute,
            left: px(x * self.k),
            top: px(y * self.k),
            width: px(w * self.k),
            height: px(h * self.k),
            ..default()
        }
    }

    pub fn block(self, x: f32, y: f32, w: f32, h: f32, round: f32) -> Node {
        Node {
            border: UiRect::all(px(1.5 * self.k)),
            border_radius: BorderRadius::all(px(round * self.k)),
            ..self.at(x, y, w, h)
        }
    }

    pub fn text(self, s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
        (
            Text::new(s),
            TextFont {
                font_size: FontSize::Px(size * self.k),
                ..default()
            },
            TextColor(color),
            Pickable::IGNORE,
        )
    }

    /// The middle of the lower edge of something on the page.
    fn place(self, n: &Node) -> Vec2 {
        let of = |v: Val| if let Val::Px(x) = v { x / self.k } else { 0.0 };
        Vec2::new(of(n.left) + of(n.width) * 0.5, of(n.top) + of(n.height))
    }

    /// The paint of a key: what it does, brighter if that is what is being looked at.
    fn paint(self, press: Press, act: Option<Act>, plain: Color) -> (BackgroundColor, BorderColor) {
        if self.pick == Some(press) {
            let fill = act.map_or(plain, |a| a.color().mix(&DARK, 0.25));
            return (BackgroundColor(fill), BorderColor::all(Color::srgb(1.0, 0.86, 0.30)));
        }
        let Some(a) = act else {
            return (BackgroundColor(plain), BorderColor::all(EDGE.with_alpha(0.55)));
        };
        let lit = self.lit == Some(a);
        let k = if lit || self.lit.is_none() { 0.0 } else { 0.42 };
        let edge = if lit {
            Color::WHITE
        } else {
            a.color().mix(&Color::WHITE, 0.35 * (1.0 - k))
        };
        (BackgroundColor(a.color().mix(&DARK, k)), BorderColor::all(edge))
    }

    /// A button with its letter, and beside it what it does.
    fn button(self, p: &mut ChildSpawnerCommands, b: &Binds, g: GamepadButton, letter: &str, node: Node) {
        let act = b.of(Press::Pad(g));
        let place = self.place(&node);
        p.spawn((
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..node
            },
            self.paint(Press::Pad(g), act, DARK),
        ))
        .with_child(self.text(letter, 17.0, PALE))
        .observe(click(Click::Press(Press::Pad(g), place)));
    }

    /// A line beside the controller: the button's name and what it does.
    #[allow(clippy::too_many_arguments)]
    fn note(self, p: &mut ChildSpawnerCommands, x: f32, y: f32, left: bool, name: &str, act: Option<Act>, says: Option<&str>) {
        let does = says.or(act.map(Act::short)).unwrap_or("-").to_string();
        let tint = act.map_or(SOFT, |a| {
            a.color().mix(&Color::WHITE, if self.lit == Some(a) { 0.75 } else { 0.42 })
        });
        let mut node = self.at(x, y, 320.0, 26.0);
        node.column_gap = px(10.0 * self.k);
        node.align_items = AlignItems::Center;
        node.flex_direction = if left { FlexDirection::RowReverse } else { FlexDirection::Row };
        p.spawn(node).with_children(|p| {
            p.spawn(self.text(name, 15.0, SOFT));
            p.spawn(self.text(does, 19.0, tint));
        });
    }
}

fn click(c: Click) -> impl Fn(On<PointerPress>, Option<ResMut<Pads>>) {
    move |mut on, page| {
        // Not for the page behind it as well.
        on.propagate(false);
        if let Some(mut p) = page.filter(|_| on.button == PointerButton::Primary) {
            p.clicked = Some(c);
        }
    }
}

fn draw(
    page: Res<Pads>,
    binds: Res<Binds>,
    art: Res<Art>,
    cams: Query<&Camera>,
    shown: Query<Entity, With<Page>>,
    mut commands: Commands,
    mut size: Local<Vec2>,
) {
    let Some(room) = cams.iter().filter(|c| c.is_active).find_map(Camera::logical_viewport_size) else {
        return;
    };
    if !shown.is_empty() && !page.is_changed() && !binds.is_changed() && *size == room {
        return;
    }
    *size = room;
    shown.iter().for_each(|e| commands.entity(e).despawn());
    let k = (room.x / 1600.0).min(room.y / 900.0);
    let pen = Pen {
        k,
        lit: Act::ALL.get(page.row).copied(),
        pick: page.pick.map(|p| p.press),
    };
    commands
        .spawn((
            Page,
            dreamland_engine::quality::Opaque,
            DespawnOnExit(Screen::Menu),
            GlobalZIndex(20),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.012, 0.018, 0.042)),
        ))
        .observe(click(Click::Off))
        .with_children(|p| {
            p.spawn(Node {
                position_type: PositionType::Relative,
                width: px(1600.0 * k),
                height: px(900.0 * k),
                ..default()
            })
            .with_children(|p| {
                p.spawn((
                    pen.at(60.0, 26.0, 600.0, 80.0),
                    Text::new("CONTROLS"),
                    TextFont {
                        font: art.heavy.clone().into(),
                        font_size: FontSize::Px(60.0 * k),
                        weight: FontWeight::BLACK,
                        ..default()
                    },
                    TextColor(Color::WHITE),
                ));
                list(p, pen, &page, &binds);
                if page.box_page {
                    box_panel(p, pen, &page, &binds);
                } else {
                    keys(p, pen, &binds);
                    mouse(p, pen, &binds);
                    controller(p, pen, &binds);
                    let status = match page.device(&binds) {
                        Some(e) => {
                            let pad = &binds.connected[&e];
                            let kind = if binds.is_box(e) {
                                pad.detected.unwrap_or("Box")
                            } else {
                                "Controller"
                            };
                            format!(
                                "Connected: {}    /    {kind}    /    Box controls and detection  \u{203a}",
                                pad.name
                            )
                        }
                        None => "No controller connected    /    Box controls  \u{203a}".into(),
                    };
                    p.spawn(pen.at(540.0, 12.0, 1000.0, 30.0))
                        .with_child(pen.text(status, 18.0, PALE))
                        .observe(click(Click::Row(19)));
                }
                words(p, pen, &page, &binds);
                if let Some(pick) = page.pick {
                    choices(p, pen, pick);
                }
            });
        });
}

/// The name of a set, and whether it has been changed.
fn said(name: &str, changed: bool) -> String {
    format!("{}\u{2039}  {name}  \u{203a}", if changed { "changed   " } else { "" })
}

/// Every action, and what it is on.
fn list(p: &mut ChildSpawnerCommands, pen: Pen, page: &Pads, b: &Binds) {
    let rows = rows(page.box_page);
    let changed = b.changed();
    let device = page.device(b);
    for (i, r) in rows.iter().copied().enumerate() {
        let on = i == page.row;
        let y = 118.0 + i as f32 * 31.4 + if matches!(r, Row::Act(_)) { 0.0 } else { 14.0 };
        let mut node = pen.block(52.0, y, 440.0, 31.0, 6.0);
        node.align_items = AlignItems::Center;
        node.column_gap = px(12.0 * pen.k);
        node.padding = UiRect::horizontal(px(10.0 * pen.k));
        let act = if let Row::Act(a) = r { Some(a) } else { None };
        let (name, value) = match r {
            Row::Act(a) => {
                let all: Vec<_> = if page.box_page {
                    b.box_presses(a).map(Press::name).collect()
                } else {
                    b.all(a).map(Press::name).collect()
                };
                let has = if all.is_empty() && page.box_page {
                    match a {
                        Act::Up | Act::Down | Act::Left | Act::Right => {
                            if b.box_swap {
                                "C buttons"
                            } else {
                                "Directions"
                            }
                        }
                        Act::CUp | Act::CDown | Act::CLeft | Act::CRight => {
                            if b.box_swap {
                                "Directions"
                            } else {
                                "C buttons"
                            }
                        }
                        Act::Tilt => "Mod X",
                        _ => "nothing",
                    }
                    .into()
                } else if all.is_empty() {
                    "nothing".into()
                } else {
                    all.join("   ")
                };
                (a.name(), if on && page.listen { "press something ...".into() } else { has })
            }
            Row::CStick(_) if page.box_page => ("C buttons", said(if b.box_tilt { "Tilt" } else { "Smash" }, false)),
            Row::Swap if page.box_page => ("Move with", said(if b.box_swap { "C buttons" } else { "Directions" }, false)),
            Row::Device => (
                "Device",
                device.map_or("Not connected".into(), |e| {
                    let n = b.connected.keys().position(|&p| p == e).unwrap() + 1;
                    said(&format!("{n} of {}", b.connected.len()), false)
                }),
            ),
            Row::Profile => (
                "Use as",
                device.map_or("-".into(), |e| {
                    let mode = match b.overrides.get(&b.connected[&e].key) {
                        Some(true) => "Box",
                        Some(false) => "Controller",
                        None if b.is_box(e) => "Auto: Box",
                        None => "Auto: Controller",
                    };
                    said(mode, false)
                }),
            ),
            Row::ResetBox => ("Reset box", "Restore defaults".into()),
            Row::Switch if page.box_page => ("Keyboard and controller", "Open  \u{203a}".into()),
            Row::Switch => (
                "Box controls",
                format!("{} connected  \u{203a}", b.connected.keys().filter(|&&e| b.is_box(e)).count()),
            ),
            Row::CStick(pad) => (
                if pad { "Controller C stick" } else { "Keyboard C keys" },
                said(if b.c_tilt(pad) { "Tilt" } else { "Smash" }, false),
            ),
            Row::Swap => (
                "Sticks",
                if b.swap {
                    "\u{2039}  right moves, left attacks  \u{203a}"
                } else {
                    "\u{2039}  left moves, right attacks  \u{203a}"
                }
                .into(),
            ),
            Row::Keys => (
                "Keyboard",
                if changed.0 { "Custom: restore recommended" } else { "Recommended" }.into(),
            ),
            Row::Pad => ("Controller", said(if b.cube { "GameCube" } else { "Standard" }, changed.1)),
            Row::Done => ("Done", String::new()),
        };
        p.spawn((
            node,
            BackgroundColor(if on {
                Color::srgba(0.10, 0.26, 0.56, 0.85)
            } else {
                Color::srgba(0.08, 0.10, 0.16, 0.55)
            }),
            BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }),
        ))
        .with_children(|p| {
            p.spawn((
                Node {
                    width: px(13.0 * pen.k),
                    height: px(13.0 * pen.k),
                    border_radius: BorderRadius::all(px(4.0 * pen.k)),
                    ..default()
                },
                BackgroundColor(act.map_or(Color::NONE, Act::color)),
                Pickable::IGNORE,
            ));
            p.spawn(pen.text(name, 19.0, if on { Color::WHITE } else { PALE }));
            let missing = act.is_some_and(|a| {
                if page.box_page {
                    matches!(a, Act::Attack | Act::Jump | Act::Special | Act::Shield | Act::Grab) && b.box_presses(a).next().is_none()
                } else {
                    b.keys(a).is_empty()
                }
            });
            let tint = match () {
                _ if on && page.listen => Color::srgb(1.0, 0.86, 0.30),
                _ if missing => Color::srgb(1.0, 0.45, 0.38),
                _ => SOFT,
            };
            p.spawn((
                Node {
                    margin: UiRect::left(auto()),
                    ..default()
                },
                pen.text(value, 16.0, tint),
            ));
        })
        .observe(move |on: On<PointerMove>, page: Option<ResMut<Pads>>| {
            if let Some(mut page) = page
                && on.delta != Vec2::ZERO
                && !page.listen
                && page.pick.is_none()
                && page.row != i
            {
                page.row = i;
            }
        })
        .observe(click(Click::Row(i)));
    }
    if page.pick.is_some() {
        return;
    }
    for (i, r) in rows.iter().enumerate() {
        let (label, x) = match r {
            _ if page.listen && page.row == i => ("Clear this action", 276.0),
            Row::Keys if !page.listen => ("Reset keyboard", 52.0),
            Row::Pad if !page.listen => ("Reset controller", 276.0),
            _ => continue,
        };
        let mut node = pen.block(x, 800.0, 216.0, 34.0, 6.0);
        node.align_items = AlignItems::Center;
        node.justify_content = JustifyContent::Center;
        p.spawn((node, BackgroundColor(SHELL), BorderColor::all(EDGE)))
            .with_child(pen.text(label, 19.0, PALE))
            .observe(click(Click::Clear(i)));
    }
}

/// The menu beside a key: everything it could be for.
fn choices(p: &mut ChildSpawnerCommands, pen: Pen, pick: Pick) {
    const LINE: Vec2 = Vec2::new(188.0, 32.0);
    let acts: Vec<_> = Act::ALL.into_iter().map(Some).chain([None]).collect();
    let lines = acts.len().div_ceil(ACROSS) as f32;
    let size = Vec2::new(LINE.x * ACROSS as f32 + 16.0, LINE.y * lines + 48.0);
    // Under the key, or over it where there is no room.
    let x = (pick.place.x - size.x * 0.5).clamp(510.0, 1590.0 - size.x);
    let mut y = pick.place.y + 8.0;
    if y + size.y > 890.0 {
        y = (pick.place.y - 60.0 - size.y).max(10.0);
    }
    p.spawn((
        pen.block(x, y, size.x, size.y, 12.0),
        BackgroundColor(Color::srgb(0.05, 0.07, 0.12)),
        BorderColor::all(Color::srgb(1.0, 0.86, 0.30)),
        GlobalZIndex(21),
    ))
    // A click between the lines does nothing.
    .observe(|mut on: On<PointerPress>| on.propagate(false))
    .with_children(|p| {
        p.spawn(pen.at(12.0, 8.0, size.x - 24.0, 24.0)).with_child(pen.text(
            format!("{} is for ...", pick.press.name()),
            17.0,
            Color::srgb(1.0, 0.86, 0.30),
        ));
        for (i, act) in acts.into_iter().enumerate() {
            let (col, row) = ((i % ACROSS) as f32, (i / ACROSS) as f32);
            let mut node = pen.block(6.0 + col * LINE.x, 36.0 + row * LINE.y, LINE.x - 4.0, LINE.y - 4.0, 6.0);
            node.align_items = AlignItems::Center;
            node.column_gap = px(8.0 * pen.k);
            node.padding = UiRect::horizontal(px(8.0 * pen.k));
            let on = i == pick.at;
            p.spawn((
                node,
                BackgroundColor(if on { Color::srgb(0.10, 0.26, 0.56) } else { DARK }),
                BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }),
            ))
            .with_children(|p| {
                p.spawn((
                    Node {
                        width: px(11.0 * pen.k),
                        height: px(11.0 * pen.k),
                        border_radius: BorderRadius::all(px(3.0 * pen.k)),
                        ..default()
                    },
                    BackgroundColor(act.map_or(EDGE, Act::color)),
                    Pickable::IGNORE,
                ));
                p.spawn(pen.text(act.map_or("Nothing", Act::name), 16.0, if on { Color::WHITE } else { PALE }));
            })
            .observe(move |on: On<PointerMove>, page: Option<ResMut<Pads>>| {
                if let Some(mut page) = page
                    && on.delta != Vec2::ZERO
                    && page.pick.is_some_and(|p| p.at != i)
                    && let Some(pick) = &mut page.pick
                {
                    pick.at = i;
                }
            })
            .observe(click(Click::Choice(i)));
        }
    });
}

fn keys(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds) {
    const KEY: f32 = 54.0;
    let (left, top) = (540.0, 60.0);
    p.spawn((
        pen.block(left - 14.0, top - 14.0, 18.3 * KEY + 26.0, 5.0 * KEY + 26.0, 14.0),
        BackgroundColor(SHELL),
        BorderColor::all(EDGE),
    ));
    for (r, row) in keyboard().into_iter().enumerate() {
        let mut x = left;
        for (key, wide) in row {
            if let Some(key) = key {
                let act = b.of(Press::Key(key));
                let mut node = pen.block(x, top + r as f32 * KEY, wide * KEY - 4.0, KEY - 4.0, 6.0);
                node.flex_direction = FlexDirection::Column;
                node.padding = UiRect::axes(px(3.0 * pen.k), px(2.0 * pen.k));
                node.overflow = Overflow::clip();
                let name = match key {
                    KeyCode::Insert => "Ins".into(),
                    KeyCode::Delete => "Del".into(),
                    KeyCode::PageUp => "PgUp".into(),
                    KeyCode::PageDown => "PgDn".into(),
                    k => key_name(k).trim_start_matches("R ").to_string(),
                };
                let place = pen.place(&node);
                p.spawn((node, pen.paint(Press::Key(key), act, DARK)))
                    .with_children(|p| {
                        p.spawn(pen.text(name, 14.0, if act.is_some() { Color::WHITE } else { SOFT }));
                        if let Some(a) = act {
                            p.spawn(pen.text(a.short(), 12.0, Color::WHITE));
                        }
                    })
                    .observe(click(Click::Press(Press::Key(key), place)));
            }
            x += wide * KEY;
        }
    }
}

fn mouse(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds) {
    use MouseButton as M;
    let (x, y) = (1424.0, 420.0);
    p.spawn(pen.at(x - 10.0, y - 36.0, 174.0, 28.0))
        .with_child(pen.text("Mouse   (on foot)", 18.0, PALE));
    for (m, name, at) in [
        // The two by the thumb stick out from under the body.
        (M::Forward, "", (x - 12.0, y + 62.0, 24.0, 36.0, 7.0)),
        (M::Back, "", (x - 12.0, y + 101.0, 24.0, 36.0, 7.0)),
        (M::Left, "L", (x, y, 58.0, 76.0, 26.0)),
        (M::Right, "R", (x + 60.0, y, 58.0, 76.0, 26.0)),
        (M::Middle, "", (x + 48.0, y + 16.0, 22.0, 42.0, 11.0)),
    ] {
        if m == M::Left {
            p.spawn((pen.block(x, y, 118.0, 186.0, 50.0), BackgroundColor(SHELL), BorderColor::all(EDGE)));
        }
        let mut node = pen.block(at.0, at.1, at.2, at.3, at.4);
        node.align_items = AlignItems::Center;
        node.justify_content = JustifyContent::Center;
        let place = pen.place(&node);
        p.spawn((node, pen.paint(Press::Mouse(m), b.of(Press::Mouse(m)), DARK)))
            .with_child(pen.text(name, 17.0, PALE))
            .observe(click(Click::Press(Press::Mouse(m), place)));
    }
    for (i, m) in [M::Left, M::Right, M::Middle, M::Forward, M::Back].into_iter().enumerate() {
        let (press, y) = (Press::Mouse(m), y + 200.0 + i as f32 * 25.0);
        pen.note(p, x - 6.0, y, false, &press.name(), b.of(press), None);
    }
}

fn box_panel(p: &mut ChildSpawnerCommands, pen: Pen, page: &Pads, b: &Binds) {
    use GamepadButton as G;
    let label = |p: &mut ChildSpawnerCommands, y, s: &str, size, color| {
        p.spawn(pen.at(550.0, y, 980.0, 42.0)).with_child(pen.text(s, size, color));
    };
    label(p, 42.0, "BOX    /    XInput", 34.0, Color::WHITE);
    if let Some(e) = page.device(b) {
        let pad = &b.connected[&e];
        let name: String = pad.name.chars().take(60).collect();
        let detected = pad.detected.unwrap_or("Controller");
        let profile = if b.is_box(e) { "Box" } else { "Controller" };
        label(p, 112.0, &format!("Connected: {name}"), 23.0, PALE);
        label(p, 150.0, &format!("Detected: {detected}      Playing as: {profile}"), 20.0, SOFT);
    } else {
        label(p, 112.0, "No controller connected", 23.0, PALE);
        label(p, 150.0, "You can still change the box buttons below.", 20.0, SOFT);
    }
    label(
        p,
        197.0,
        "If your box appears as an Xbox controller, select its device and set Use as to Box.",
        19.0,
        SOFT,
    );
    p.spawn((
        pen.block(532.0, 254.0, 1004.0, 344.0, 32.0),
        BackgroundColor(SHELL),
        BorderColor::all(EDGE),
    ));
    for (i, (g, xbox)) in [
        (G::South, "A"),
        (G::East, "B"),
        (G::West, "X"),
        (G::North, "Y"),
        (G::RightTrigger, "RB"),
        (G::LeftTrigger2, "LT"),
        (G::RightTrigger2, "RT"),
        (G::LeftTrigger, "LB"),
        (G::DPadLeft, "Left"),
        (G::DPadDown, "Down"),
        (G::DPadRight, "Right"),
        (G::DPadUp, "Up"),
        (G::LeftThumb, "L3"),
        (G::RightThumb, "R3"),
        (G::Select, "Back"),
        (G::Start, "Start"),
    ]
    .into_iter()
    .enumerate()
    {
        let x = 550.0 + (i % 8) as f32 * 122.0;
        let y = 278.0 + (i / 8) as f32 * 159.0;
        let press = Press::Box(g);
        let act = b.of(press);
        let mut node = pen.block(x + 12.0, y, 88.0, 88.0, 44.0);
        node.align_items = AlignItems::Center;
        node.justify_content = JustifyContent::Center;
        let name = if i < 8 { press.name() } else { xbox.to_string() };
        let place = pen.place(&node);
        p.spawn((node, pen.paint(press, act, DARK)))
            .with_child(pen.text(name, 22.0, Color::WHITE))
            .observe(click(Click::Press(press, place)));
        let does = if g == G::Start { "Pause" } else { act.map_or("-", Act::short) };
        for (dy, text, size, color) in [(93.0, does, 18.0, PALE), (117.0, xbox, 15.0, SOFT)] {
            if dy > 100.0 && !matches!(i, 4..=6) {
                continue;
            }
            let mut line = pen.at(x, y + dy, 112.0, 23.0);
            line.justify_content = JustifyContent::Center;
            p.spawn(line).with_child(pen.text(text, size, color));
        }
    }
    label(
        p,
        626.0,
        "B0XX / HayBox     Directions and C buttons come through as the two sticks.",
        19.0,
        PALE,
    );
    label(
        p,
        661.0,
        "Mod X changes stick strength in firmware. It has no separate XInput button.",
        19.0,
        SOFT,
    );
    label(
        p,
        696.0,
        &format!("Walk and tilt on keyboard: {}.  Xbox default: LB.", b.mark(Act::Tilt, false)),
        19.0,
        SOFT,
    );
}

fn controller(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds) {
    use GamepadButton as G;
    // The middle of the controller.
    let (cx, cy) = (944.0, 565.0);
    let of = |g: G| b.of(Press::Pad(g));
    let body = (BackgroundColor(SHELL), BorderColor::all(EDGE));
    // Triggers and shoulders first: the body lies over them.
    for (side, trigger, shoulder, names) in [
        (-1.0, G::LeftTrigger2, G::LeftTrigger, ["LT", "LB"]),
        (1.0, G::RightTrigger2, G::RightTrigger, ["RT", "RB"]),
    ] {
        pen.button(
            p,
            b,
            trigger,
            names[0],
            pen.block(cx + side * 118.0 - 38.0, cy - 172.0, 76.0, 46.0, 18.0),
        );
        pen.button(
            p,
            b,
            shoulder,
            names[1],
            pen.block(cx + side * 118.0 - 56.0, cy - 128.0, 112.0, 38.0, 14.0),
        );
    }
    // The grips lean outward, and the middle covers where they meet.
    for side in [-1.0, 1.0] {
        p.spawn((
            pen.block(cx + side * 146.0 - 60.0, cy - 66.0, 120.0, 196.0, 60.0),
            UiTransform::from_rotation(Rot2::degrees(side * -21.0)),
            body,
        ));
    }
    p.spawn((pen.block(cx - 190.0, cy - 100.0, 380.0, 176.0, 84.0), body));
    // Hides the edges of the grips where they pass under the middle.
    p.spawn((pen.block(cx - 150.0, cy - 30.0, 300.0, 98.0, 40.0), BackgroundColor(SHELL)));

    // Sticks: their name says what they do, pressing them is a button.
    let (moves, hits) = ("Move", if b.c_tilt(true) { "Tilt, look" } else { "Smash, look" });
    let does = if b.swap { [hits, moves] } else { [moves, hits] };
    for (x, y, press, act) in [
        (cx - 118.0, cy - 36.0, G::LeftThumb, if b.swap { Act::CUp } else { Act::Up }),
        (cx + 58.0, cy + 34.0, G::RightThumb, if b.swap { Act::Up } else { Act::CUp }),
    ] {
        p.spawn((
            pen.block(x - 36.0, y - 36.0, 72.0, 72.0, 36.0),
            BackgroundColor(DARK),
            BorderColor::all(act.color().mix(&Color::WHITE, 0.2)),
        ));
        let letter = if press == G::LeftThumb { "L" } else { "R" };
        let mut node = pen.block(x - 23.0, y - 23.0, 46.0, 46.0, 23.0);
        node.border = UiRect::all(px(3.0 * pen.k));
        pen.button(p, b, press, letter, node);
    }
    let (dx, dy) = (cx - 58.0, cy + 34.0);
    for (g, x, y) in [
        (G::DPadUp, 0.0, -1.0),
        (G::DPadDown, 0.0, 1.0),
        (G::DPadLeft, -1.0, 0.0),
        (G::DPadRight, 1.0, 0.0),
    ] {
        pen.button(p, b, g, "", pen.block(dx + x * 24.0 - 12.0, dy + y * 24.0 - 12.0, 24.0, 24.0, 5.0));
    }
    let (fx, fy) = (cx + 118.0, cy - 36.0);
    for (g, x, y, letter) in [
        (G::North, 0.0, -1.0, "Y"),
        (G::South, 0.0, 1.0, "A"),
        (G::West, -1.0, 0.0, "X"),
        (G::East, 1.0, 0.0, "B"),
    ] {
        pen.button(
            p,
            b,
            g,
            letter,
            pen.block(fx + x * 33.0 - 18.0, fy + y * 33.0 - 18.0, 36.0, 36.0, 18.0),
        );
    }
    pen.button(p, b, G::Select, "", pen.block(cx - 42.0, cy - 48.0, 26.0, 16.0, 8.0));
    p.spawn((
        pen.block(cx + 16.0, cy - 48.0, 26.0, 16.0, 8.0),
        BackgroundColor(DARK),
        BorderColor::all(EDGE),
    ));

    // What everything does, beside it.
    let (l, r) = (cx - 556.0, cx + 236.0);
    let first = cy - 164.0;
    let thumb = |g: G, stick: &str| of(g).map(|a| format!("{stick}; press: {}", a.short())).unwrap_or(stick.into());
    pen.note(p, l, first, true, "LT", of(G::LeftTrigger2), None);
    pen.note(p, l, first + 40.0, true, "LB", of(G::LeftTrigger), None);
    let (la, ra) = if b.swap { (Act::CUp, Act::Up) } else { (Act::Up, Act::CUp) };
    pen.note(
        p,
        l,
        first + 104.0,
        true,
        "Left stick",
        Some(la),
        Some(&thumb(G::LeftThumb, does[0])),
    );
    for (i, (g, name)) in [
        (G::DPadUp, "D-pad up"),
        (G::DPadDown, "D-pad down"),
        (G::DPadLeft, "D-pad left"),
        (G::DPadRight, "D-pad right"),
    ]
    .into_iter()
    .enumerate()
    {
        pen.note(p, l, first + 152.0 + i as f32 * 27.0, true, name, of(g), None);
    }
    pen.note(p, r, first, false, "RT", of(G::RightTrigger2), None);
    pen.note(p, r, first + 40.0, false, "RB", of(G::RightTrigger), None);
    for (i, (g, name)) in [(G::North, "Y"), (G::East, "B"), (G::West, "X"), (G::South, "A")]
        .into_iter()
        .enumerate()
    {
        pen.note(p, r, first + 86.0 + i as f32 * 27.0, false, name, of(g), None);
    }
    pen.note(
        p,
        r,
        first + 206.0,
        false,
        "Right stick",
        Some(ra),
        Some(&thumb(G::RightThumb, does[1])),
    );
}

/// What to press now, and what cannot be drawn on a key.
fn words(p: &mut ChildSpawnerCommands, pen: Pen, page: &Pads, b: &Binds) {
    let act = Act::ALL.get(page.row).map_or("", |a| a.name());
    let how = if let Some(pick) = page.pick {
        format!(
            "Click what {} should do, here or in the list      Esc / B: never mind",
            pick.press.name()
        )
    } else if page.listen && page.box_page {
        format!("Press a box button for \u{201c}{act}\u{201d}, or click one. Press again to remove.    Esc / Start: cancel")
    } else if page.listen {
        format!(
            "Press a key or button for \u{201c}{act}\u{201d}, or click one. Press one it has to take it off.    Esc / Start: never mind"
        )
    } else if page.box_page {
        "Click a button to remap it      Enter / A: change this line      Backspace / X: clear buttons      Esc / B: back".into()
    } else if rows(false)[page.row] == Row::Keys {
        "Enter / A: restore recommended keyboard and mouse controls      Esc / B: back".into()
    } else if rows(false)[page.row] == Row::Pad {
        "Enter / A: switch layout      Backspace / X: reset this layout      Esc / B: back".into()
    } else {
        "Click a key to change it      Enter / A: change this line      Backspace / X: take all off      Esc / B: back".into()
    };
    let tint = if page.listen { Color::srgb(1.0, 0.86, 0.30) } else { PALE };
    p.spawn(pen.at(540.0, 768.0, 1030.0, 24.0)).with_child(pen.text(how, 17.0, tint));
    p.spawn(pen.at(540.0, 740.0, 1030.0, 24.0))
        .with_child(pen.text(page.said.clone(), 17.0, Color::srgb(0.6, 0.82, 1.0)));
    for (i, (what, how)) in [
        (
            "Special",
            "bolt.  To the side: rush.  Up, or with jump: lightning rise.  Down: discharge".to_string(),
        ),
        ("Attack in flight", "spin.  To the side: lance.  Up: arc.  Down: drop".to_string()),
        (
            "Attack",
            b.fill("Flick and attack to smash. Hold a direction to tilt, or hold {Tilt} to tilt right away."),
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let mut node = pen.at(540.0, 804.0 + i as f32 * 26.0, 1030.0, 24.0);
        node.column_gap = px(12.0 * pen.k);
        p.spawn(node).with_children(|p| {
            p.spawn(pen.text(what, 16.0, Color::srgb(0.6, 0.82, 1.0)));
            p.spawn(pen.text(how, 16.0, SOFT));
        });
    }
}

/// For pictures of the page: open it with something chosen, waiting for a key or not.
pub fn pose(row: usize, listen: bool, pick: Option<(Press, Vec2)>) -> Pads {
    Pads {
        row,
        listen,
        pick: pick.map(|(press, place)| Pick { press, place, at: row }),
        old: true,
        ..default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::state::app::StatesPlugin;

    /// Opened, changed and left by every way out, with nothing left behind.
    #[test]
    fn the_page_opens_and_closes() {
        for (out, row) in [(KeyCode::Escape, Row::Act(Act::Up)), (KeyCode::Enter, Row::Done)] {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()))
                .init_asset::<Font>()
                .init_asset::<Image>()
                .add_plugins(plugin)
                .init_state::<Screen>()
                .init_resource::<ButtonInput<KeyCode>>()
                .init_resource::<ButtonInput<MouseButton>>()
                .init_resource::<Binds>()
                .init_resource::<Art>()
                .add_message::<Play>();
            app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Menu);
            app.update();
            let find = |r: Row| rows(false).iter().position(|x| *x == r).unwrap();
            app.world_mut().resource_mut::<Binds>().give(Act::Jump, Press::Key(KeyCode::KeyG));
            app.insert_resource(Pads {
                row: find(Row::Keys),
                ..default()
            });
            app.update();
            let press = |app: &mut App, k: KeyCode| {
                let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
                keys.reset_all();
                keys.press(k);
                app.update();
                app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
            };
            press(&mut app, KeyCode::ArrowLeft);
            assert_eq!(app.world().resource::<Binds>().of(Press::Key(KeyCode::KeyG)), Some(Act::Jump));
            press(
                &mut app,
                if out == KeyCode::Escape {
                    KeyCode::Backspace
                } else {
                    KeyCode::Enter
                },
            );
            assert_eq!(*app.world().resource::<Binds>(), Binds::default());
            let row = find(row);
            app.world_mut().resource_mut::<Pads>().row = row;
            press(&mut app, out);
            app.update();
            assert!(!app.world().contains_resource::<Pads>(), "{out:?}");
        }
    }

    /// Click a key in the drawing, then what it is for.
    #[test]
    fn a_key_is_changed_from_the_drawing() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, AssetPlugin::default()))
            .init_asset::<Font>()
            .init_asset::<Image>()
            .add_systems(Update, work.run_if(resource_exists::<Pads>))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<ButtonInput<MouseButton>>()
            .init_resource::<Binds>()
            .add_message::<Play>();
        app.insert_resource(Pads { old: true, ..default() });
        let click = |app: &mut App, c: Click| {
            app.world_mut().resource_mut::<Pads>().clicked = Some(c);
            app.update();
        };
        let of = |app: &App, k: KeyCode| app.world().resource::<Binds>().of(Press::Key(k));
        let nth = |act: Act| Act::ALL.into_iter().position(|a| a == act).unwrap();
        let key = |k: KeyCode| Click::Press(Press::Key(k), Vec2::ZERO);
        // One that does nothing yet, from the menu beside it and from the list.
        for (k, by_list) in [(KeyCode::KeyG, false), (KeyCode::KeyH, true)] {
            assert_eq!(of(&app, k), None);
            click(&mut app, key(k));
            assert!(app.world().resource::<Pads>().pick.is_some());
            let i = nth(Act::Jump);
            click(&mut app, if by_list { Click::Row(i) } else { Click::Choice(i) });
            assert_eq!(of(&app, k), Some(Act::Jump));
            assert!(app.world().resource::<Pads>().pick.is_none());
        }
        // To something else, to nothing, and never mind.
        click(&mut app, key(KeyCode::KeyG));
        let i = nth(Act::Grab);
        click(&mut app, Click::Choice(i));
        assert_eq!(of(&app, KeyCode::KeyG), Some(Act::Grab));
        click(&mut app, key(KeyCode::KeyG));
        let nothing = Act::ALL.len();
        click(&mut app, Click::Choice(nothing));
        assert_eq!(of(&app, KeyCode::KeyG), None);
        click(&mut app, key(KeyCode::Space));
        click(&mut app, Click::Off);
        assert!(app.world().resource::<Pads>().pick.is_none());
        assert_eq!(of(&app, KeyCode::Space), Some(Act::CDown));
        let row = |r| Click::Row(rows(false).iter().position(|x| *x == r).unwrap());
        click(&mut app, row(Row::CStick(true)));
        click(&mut app, row(Row::Pad));
        assert!(!app.world().resource::<Binds>().c_tilt(true));
        click(&mut app, row(Row::CStick(false)));
        click(&mut app, row(Row::Pad));
        let binds = app.world().resource::<Binds>();
        assert!(binds.key_tilt && binds.c_tilt(true));
        click(&mut app, row(Row::Keys));
        let binds = app.world().resource::<Binds>();
        assert!(!binds.key_tilt && binds.c_tilt(true));
        assert_eq!(of(&app, KeyCode::AltRight), Some(Act::Attack));
        assert_eq!(of(&app, KeyCode::KeyH), None);
        // The list still works the other way round.
        let i = nth(Act::Shield);
        click(&mut app, Click::Row(i));
        click(&mut app, key(KeyCode::KeyT));
        assert_eq!(of(&app, KeyCode::KeyT), Some(Act::Shield));
        let e = app.world_mut().spawn_empty().id();
        app.world_mut().resource_mut::<Binds>().connected.insert(
            e,
            crate::binds::Controller {
                key: "xbox/1".into(),
                name: "Xbox".into(),
                detected: None,
            },
        );
        click(&mut app, row(Row::Switch));
        let profile = Click::Row(rows(true).iter().position(|r| *r == Row::Profile).unwrap());
        click(&mut app, profile);
        assert!(app.world().resource::<Binds>().is_box(e));
        let z = Press::Box(GamepadButton::RightTrigger);
        click(&mut app, Click::Press(z, Vec2::ZERO));
        click(&mut app, Click::Choice(nth(Act::Attack)));
        let b = app.world().resource::<Binds>();
        assert_eq!(b.of(z), Some(Act::Attack));
        assert_eq!(b.of(Press::Pad(GamepadButton::RightTrigger)), Some(Act::Grab));
        click(&mut app, Click::Clear(nth(Act::Attack)));
        let b = app.world().resource::<Binds>();
        assert_eq!(b.of(z), None);
        assert_eq!(b.of(Press::Key(KeyCode::AltRight)), Some(Act::Attack));
        click(&mut app, Click::Row(rows(true).iter().position(|r| *r == Row::ResetBox).unwrap()));
        assert_eq!(app.world().resource::<Binds>().of(z), Some(Act::Grab));
    }
}
