//! Which keys and buttons do what. Anybody can change it on the controls page (`pads.rs`), and it is kept.

use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub fn plugin(app: &mut App) {
    app.init_resource::<Binds>().add_systems(Startup, load);
}

/// Everything a key or button can do.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug, Serialize, Deserialize)]
pub enum Act {
    Up,
    /// Crouch, fast fall, drop through platforms, low attacks. On foot, a way to go.
    Down,
    Left,
    Right,
    Attack,
    Special,
    Jump,
    Shield,
    Grab,
    #[serde(alias = "SmashUp")]
    CUp,
    #[serde(alias = "SmashDown")]
    CDown,
    #[serde(alias = "SmashLeft")]
    CLeft,
    #[serde(alias = "SmashRight")]
    CRight,
    /// A light push of the stick: a walk, and with an attack a tilt where it would be a smash.
    Tilt,
}

impl Act {
    pub const ALL: [Self; 14] = [
        Self::Up,
        Self::Down,
        Self::Left,
        Self::Right,
        Self::Attack,
        Self::Special,
        Self::Jump,
        Self::Shield,
        Self::Grab,
        Self::CUp,
        Self::CDown,
        Self::CLeft,
        Self::CRight,
        Self::Tilt,
    ];

    /// What the list on the controls page calls it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down: crouch, drop",
            Self::Left => "Move left",
            Self::Right => "Move right",
            Self::Attack => "Attack",
            Self::Special => "Special",
            Self::Jump => "Jump, hold to fly",
            Self::Shield => "Shield",
            Self::Grab => "Grab",
            Self::CUp => "C Up",
            Self::CDown => "C Down",
            Self::CLeft => "C Left",
            Self::CRight => "C Right",
            Self::Tilt => "Walk, tilt with attack",
        }
    }

    /// The same, short enough for a key.
    pub fn short(self) -> &'static str {
        match self {
            Self::Up => "Up",
            Self::Down => "Down",
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Jump => "Jump",
            Self::Tilt => "Walk",
            _ => self.name(),
        }
    }

    pub fn color(self) -> Color {
        match self {
            Self::Up | Self::Down | Self::Left | Self::Right => Color::srgb(0.30, 0.46, 0.78),
            Self::Attack => Color::srgb(0.86, 0.25, 0.22),
            Self::Special => Color::srgb(0.10, 0.62, 0.92),
            Self::Jump => Color::srgb(0.22, 0.66, 0.36),
            Self::Shield => Color::srgb(0.55, 0.36, 0.86),
            Self::Grab => Color::srgb(0.80, 0.62, 0.12),
            Self::CUp | Self::CDown | Self::CLeft | Self::CRight => Color::srgb(0.80, 0.28, 0.56),
            Self::Tilt => Color::srgb(0.90, 0.46, 0.18),
        }
    }
}

/// What a thing is on, on the keyboard and the mouse.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
struct Desk {
    keys: Vec<KeyCode>,
    mouse: Vec<MouseButton>,
}

/// A key does one thing, but a thing can have several keys. Each layout keeps its own changes.
#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Binds {
    #[serde(default)]
    desk: BTreeMap<Act, Desk>,
    pads: [BTreeMap<Act, Vec<GamepadButton>>; 2],
    /// The controller is laid out as a GameCube's, with jump on Z.
    pub cube: bool,
    /// Move with the right stick and attack with the left.
    pub swap: bool,
    #[serde(default)]
    pub key_tilt: bool,
    #[serde(default)]
    pub pad_tilt: [bool; 2],
    #[serde(default = "box_buttons")]
    pub box_buttons: BTreeMap<Act, Vec<GamepadButton>>,
    #[serde(default)]
    pub box_tilt: bool,
    #[serde(default)]
    pub box_swap: bool,
    /// Only explicit choices. XInput can hide the maker behind a generic Xbox name.
    #[serde(default)]
    pub overrides: BTreeMap<String, bool>,
    #[serde(skip)]
    pub connected: BTreeMap<Entity, Controller>,
    #[serde(skip)]
    pub last_pad: Option<Entity>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Controller {
    pub key: String,
    pub name: String,
    pub detected: Option<&'static str>,
}

type Of<T> = (Act, &'static [T]);

/// So many keys or buttons at most are a shield, on each set of controls.
const SHIELDS: usize = 2;

const KEYS: [Of<KeyCode>; 14] = {
    use KeyCode as K;
    [
        (Act::Up, &[K::Enter]),
        (Act::Down, &[K::KeyE]),
        (Act::Left, &[K::KeyW]),
        (Act::Right, &[K::KeyF]),
        (Act::Attack, &[K::AltRight]),
        (Act::Special, &[K::Semicolon]),
        (Act::Jump, &[K::BracketLeft, K::Minus]),
        (Act::Shield, &[K::KeyQ, K::KeyP]),
        (Act::Grab, &[K::BracketRight]),
        (Act::CUp, &[K::Period]),
        (Act::CDown, &[K::Space]),
        (Act::CLeft, &[K::Comma]),
        (Act::CRight, &[K::Slash]),
        (Act::Tilt, &[K::KeyV]),
    ]
};

const MOUSE: [Of<MouseButton>; 2] = [(Act::Attack, &[MouseButton::Left]), (Act::Special, &[MouseButton::Right])];

const PAD: [Of<GamepadButton>; 8] = {
    use GamepadButton as G;
    [
        (Act::Attack, &[G::South]),
        (Act::Special, &[G::East]),
        (Act::Jump, &[G::West, G::North]),
        (Act::Shield, &[G::LeftTrigger2, G::RightTrigger2]),
        (Act::Grab, &[G::RightTrigger]),
        (Act::Tilt, &[G::LeftTrigger]),
        (Act::Up, &[G::DPadUp]),
        (Act::Down, &[G::DPadDown]),
    ]
};

/// By place, which is how its adapters are read too: B is left of A, X right of it, Y above, and Z is the
/// right shoulder.
const CUBE: [Of<GamepadButton>; 7] = {
    use GamepadButton as G;
    [
        (Act::Attack, &[G::South]),
        (Act::Special, &[G::West]),
        (Act::Jump, &[G::RightTrigger, G::North]),
        (Act::Grab, &[G::East]),
        (Act::Shield, &[G::RightTrigger2, G::LeftTrigger2]),
        (Act::Up, &[G::DPadUp]),
        (Act::Down, &[G::DPadDown]),
    ]
};

fn desk() -> BTreeMap<Act, Desk> {
    let mut desk = BTreeMap::<Act, Desk>::new();
    for (a, keys) in KEYS {
        desk.entry(a).or_default().keys = keys.to_vec();
    }
    for (a, m) in MOUSE {
        desk.entry(a).or_default().mouse = m.to_vec();
    }
    desk
}

fn controller(cube: bool) -> BTreeMap<Act, Vec<GamepadButton>> {
    let buttons = if cube { &CUBE[..] } else { &PAD[..] };
    buttons.iter().map(|&(a, g)| (a, g.to_vec())).collect()
}

// XInput uses the Xbox letters, not the positions of GameCube buttons.
fn box_buttons() -> BTreeMap<Act, Vec<GamepadButton>> {
    controller(false)
}

impl Default for Binds {
    fn default() -> Self {
        Self {
            desk: desk(),
            pads: [controller(false), controller(true)],
            cube: false,
            swap: false,
            key_tilt: false,
            pad_tilt: [false; 2],
            box_buttons: box_buttons(),
            box_tilt: false,
            box_swap: false,
            overrides: default(),
            connected: default(),
            last_pad: None,
        }
    }
}

/// A key or a button.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(GamepadButton),
    Box(GamepadButton),
}

impl Press {
    /// Some are spoken for, whatever anybody wants.
    pub fn free(self) -> bool {
        !matches!(
            self,
            Self::Key(KeyCode::Escape | KeyCode::F3 | KeyCode::F11 | KeyCode::Unidentified(_))
                | Self::Pad(GamepadButton::Start | GamepadButton::Mode)
                | Self::Box(GamepadButton::Start | GamepadButton::Mode)
        )
    }

    pub fn name(self) -> String {
        match self {
            Self::Key(k) => key_name(k),
            Self::Mouse(m) => mouse_name(m),
            Self::Pad(g) => pad_name(g),
            Self::Box(g) => match g {
                GamepadButton::RightTrigger => "Z".into(),
                GamepadButton::LeftTrigger2 => "L".into(),
                GamepadButton::RightTrigger2 => "R".into(),
                _ => pad_name(g),
            },
        }
    }
}

impl Binds {
    pub fn is_box(&self, e: Entity) -> bool {
        self.connected
            .get(&e)
            .is_some_and(|p| self.overrides.get(&p.key).copied().unwrap_or(p.detected.is_some()))
    }

    pub fn box_hints(&self) -> bool {
        self.last_pad
            .or_else(|| self.connected.keys().next().copied())
            .is_some_and(|e| self.is_box(e))
    }

    pub fn reset_box(&mut self) {
        self.box_buttons = box_buttons();
        self.box_tilt = false;
        self.box_swap = false;
    }

    pub fn box_presses(&self, a: Act) -> impl Iterator<Item = Press> + '_ {
        self.box_buttons.get(&a).into_iter().flatten().copied().map(Press::Box)
    }

    pub fn hint_button(&self, a: Act) -> Option<Press> {
        if self.box_hints() {
            self.box_presses(a).next()
        } else {
            self.pad(a).first().copied().map(Press::Pad)
        }
    }

    pub fn c_tilt(&self, pad: bool) -> bool {
        if pad { self.pad_tilt[self.cube as usize] } else { self.key_tilt }
    }

    /// Restore only the layout in use.
    pub fn reset(&mut self, pad: bool) {
        if pad {
            self.pads[self.cube as usize] = controller(self.cube);
            self.pad_tilt[self.cube as usize] = false;
        } else {
            self.desk = desk();
            self.key_tilt = false;
        }
    }

    /// Whether anything on the keyboard or mouse has been changed, and on the controller in use.
    pub fn changed(&self) -> (bool, bool) {
        fn usual<T>(all: &[Of<T>], a: Act) -> &'static [T] {
            all.iter().find(|(act, _)| *act == a).map_or(&[], |(_, buttons)| *buttons)
        }
        let buttons = if self.cube { &CUBE[..] } else { &PAD[..] };
        let keys = self.key_tilt
            || KEYS
                .into_iter()
                .any(|(a, k)| self.keys(a) != k || self.mouse(a) != usual(&MOUSE, a));
        let pad = self.c_tilt(true) || Act::ALL.into_iter().any(|a| self.pad(a) != usual(buttons, a));
        (keys, pad)
    }

    pub fn keys(&self, a: Act) -> &[KeyCode] {
        self.desk.get(&a).map_or(&[], |s| &s.keys)
    }

    pub fn mouse(&self, a: Act) -> &[MouseButton] {
        self.desk.get(&a).map_or(&[], |s| &s.mouse)
    }

    pub fn pad(&self, a: Act) -> &[GamepadButton] {
        self.pads[self.cube as usize].get(&a).map_or(&[], |s| s)
    }

    /// Keys first, then mouse buttons.
    pub fn at_desk(&self, a: Act) -> impl Iterator<Item = Press> + '_ {
        let mouse = self.mouse(a).iter().map(|m| Press::Mouse(*m));
        self.keys(a).iter().map(|k| Press::Key(*k)).chain(mouse)
    }

    pub fn all(&self, a: Act) -> impl Iterator<Item = Press> + '_ {
        self.at_desk(a).chain(self.pad(a).iter().map(|g| Press::Pad(*g)))
    }

    /// What a key or button does.
    pub fn of(&self, p: Press) -> Option<Act> {
        Act::ALL.into_iter().find(|&a| match p {
            Press::Key(k) => self.keys(a).contains(&k),
            Press::Mouse(m) => self.mouse(a).contains(&m),
            Press::Pad(g) => self.pad(a).contains(&g),
            Press::Box(_) => self.box_presses(a).any(|x| x == p),
        })
    }

    /// Give `p` to `a`, whoever had it. If that was `a` itself, take it off instead.
    pub fn give(&mut self, a: Act, p: Press) {
        let had = self.of(p);
        if let Press::Pad(g) | Press::Box(g) = p {
            let pad = if matches!(p, Press::Box(_)) {
                &mut self.box_buttons
            } else {
                &mut self.pads[self.cube as usize]
            };
            if let Some(old) = had {
                pad.get_mut(&old).unwrap().retain(|x| *x != g);
            }
            if had != Some(a) {
                let buttons = pad.entry(a).or_default();
                if a == Act::Shield && buttons.len() >= SHIELDS {
                    buttons.remove(0);
                }
                buttons.push(g);
            }
            return;
        }
        if let Some(old) = had {
            let s = self.desk.get_mut(&old).unwrap();
            s.keys.retain(|x| Press::Key(*x) != p);
            s.mouse.retain(|x| Press::Mouse(*x) != p);
        }
        if had != Some(a) {
            let s = self.desk.entry(a).or_default();
            if a == Act::Shield && s.keys.len() + s.mouse.len() >= SHIELDS {
                if s.mouse.is_empty() || matches!(p, Press::Key(_)) && !s.keys.is_empty() {
                    s.keys.remove(0);
                } else {
                    s.mouse.remove(0);
                }
            }
            match p {
                Press::Key(k) => s.keys.push(k),
                Press::Mouse(m) => s.mouse.push(m),
                _ => unreachable!(),
            }
        }
    }

    pub fn clear(&mut self, a: Act) {
        self.desk.insert(a, default());
        self.pads[self.cube as usize].insert(a, default());
    }

    /// The first key and the first button for something.
    pub fn say(&self, a: Act) -> String {
        let key = self.keys(a).first().copied().map(key_name);
        let pad = self.hint_button(a).map(Press::name);
        let all: Vec<_> = key.into_iter().chain(pad).collect();
        if all.is_empty() { "not set".into() } else { all.join(" / ") }
    }

    /// What to draw on the symbol for something, on a keyboard or on a controller.
    pub fn mark(&self, a: Act, pad: bool) -> String {
        if !pad {
            return self.keys(a).first().copied().map_or_else(|| "?".into(), key_name);
        }
        let stick = matches!(a, Act::Up | Act::Down | Act::Left | Act::Right);
        if let Some(p) = self.hint_button(a).filter(|_| !stick) {
            return p.name();
        }
        let c = match (self.box_hints(), self.swap) {
            (true, _) if !self.box_swap => "C",
            (true, _) | (false, true) => "L",
            _ => "R",
        };
        match a {
            Act::Up => "\u{2191}".into(),
            Act::Down => "\u{2193}".into(),
            Act::Left => "\u{2190}".into(),
            Act::Right => "\u{2192}".into(),
            Act::CUp => format!("{c}\u{2191}"),
            Act::CDown => format!("{c}\u{2193}"),
            Act::CLeft => format!("{c}\u{2190}"),
            Act::CRight => format!("{c}\u{2192}"),
            // A stick needs no modifier: it goes part of the way.
            Act::Tilt => "\u{bd}".into(),
            _ => "?".into(),
        }
    }

    /// Fills in a hint: `{Attack}` becomes the keys for it, `{move}` and `{look}` the ones for walking
    /// and looking round, and `{use}` what a hand on the mouse has for an attack.
    pub fn fill(&self, hint: &str) -> String {
        let mut s = hint.to_string();
        for a in Act::ALL {
            let word = format!("{{{a:?}}}");
            if s.contains(&word) {
                s = s.replace(&word, &self.say(a));
            }
        }
        let four = |acts: [Act; 4]| {
            let names = acts.map(|a| self.keys(a).first().map_or("-".into(), |k| key_name(*k)));
            match names.each_ref().map(String::as_str) {
                ["\u{2191}", "\u{2190}", "\u{2193}", "\u{2192}"] => "arrow keys".into(),
                n if n.iter().all(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_alphabetic()) => names.concat(),
                _ => names.join(" "),
            }
        };
        let (left, right) = if self.box_hints() {
            if self.box_swap {
                ("C buttons", "directions")
            } else {
                ("directions", "C buttons")
            }
        } else if self.swap {
            ("right stick", "left stick")
        } else {
            ("left stick", "right stick")
        };
        s.replace("{move}", &format!("{} / {left}", four([Act::Up, Act::Left, Act::Down, Act::Right])))
            .replace("{look}", &format!("Mouse / {right}"))
            .replace("{use}", &{
                let pad = self.hint_button(Act::Attack).map(Press::name);
                let click = self.mouse(Act::Attack).first().map(|m| mouse_name(*m));
                match (click, pad) {
                    (Some(m), Some(g)) => format!("{m} / {g}"),
                    (Some(m), None) => m,
                    _ => self.say(Act::Attack),
                }
            })
    }

    fn read(text: &str) -> Result<Self, String> {
        let mut b: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        // Something newer than the file: its usual keys, if nothing else has them by now.
        let (cube, usual) = (b.cube, Self::default());
        use GamepadButton as G;
        if !b.pads[0].contains_key(&Act::Tilt) && b.pads[0].get(&Act::Grab).map(Vec::as_slice) == Some(&[G::RightTrigger, G::LeftTrigger]) {
            b.pads[0].insert(Act::Grab, vec![G::RightTrigger]);
        }
        for i in [false, true] {
            b.cube = i;
            for a in Act::ALL {
                let desk = usual.desk.get(&a).filter(|_| !b.desk.contains_key(&a)).cloned().unwrap_or_default();
                let pads = usual.pads[i as usize].get(&a).filter(|_| !b.pads[i as usize].contains_key(&a));
                let all = (desk.keys.into_iter().map(Press::Key))
                    .chain(desk.mouse.into_iter().map(Press::Mouse))
                    .chain(pads.into_iter().flatten().map(|g| Press::Pad(*g)));
                for p in all.collect::<Vec<_>>() {
                    if b.of(p).is_none() {
                        b.give(a, p);
                    }
                }
            }
        }
        b.cube = cube;
        Ok(b)
    }

    pub fn save(&self) {
        if cfg!(test) {
            return; // or a test would write over somebody's own
        }
        let text = ron::ser::to_string_pretty(self, default()).unwrap_or_default();
        if let Err(e) = crate::store::write(FILE, &text) {
            warn!("could not keep the controls: {e}");
        }
    }
}

const FILE: &str = "controls.ron";

fn load(mut binds: ResMut<Binds>, shoot: Option<Res<crate::shoot::Plan>>) {
    // Pictures should be the same for everybody.
    if shoot.is_some() {
        return;
    }
    let Some(text) = crate::store::read(FILE) else { return };
    match Binds::read(&text) {
        Ok(b) => *binds = b,
        Err(e) => warn!("could not read the controls, so they are the usual ones: {e}"),
    }
}

pub fn key_name(k: KeyCode) -> String {
    let s = format!("{k:?}");
    let short = match k {
        KeyCode::Backquote => "`",
        KeyCode::Backslash => "\\",
        KeyCode::BracketLeft => "[",
        KeyCode::BracketRight => "]",
        KeyCode::Comma => ",",
        KeyCode::Period => ".",
        KeyCode::Slash => "/",
        KeyCode::Semicolon => ";",
        KeyCode::Quote => "'",
        KeyCode::Minus => "-",
        KeyCode::Equal => "=",
        KeyCode::ShiftLeft => "Shift",
        KeyCode::ShiftRight => "R Shift",
        KeyCode::ControlLeft => "Ctrl",
        KeyCode::ControlRight => "R Ctrl",
        KeyCode::AltLeft => "Alt",
        KeyCode::AltRight => "R Alt",
        KeyCode::SuperLeft => "Super",
        KeyCode::SuperRight => "R Super",
        KeyCode::CapsLock => "Caps",
        KeyCode::ContextMenu => "Menu",
        KeyCode::ArrowUp => "\u{2191}",
        KeyCode::ArrowDown => "\u{2193}",
        KeyCode::ArrowLeft => "\u{2190}",
        KeyCode::ArrowRight => "\u{2192}",
        _ => {
            let plain = ["Key", "Digit", "Arrow"].iter().find_map(|p| s.strip_prefix(p));
            return plain.map_or(s.replace("Numpad", "Num "), String::from);
        }
    };
    short.into()
}

pub fn mouse_name(m: MouseButton) -> String {
    match m {
        MouseButton::Left => "LMB".into(),
        MouseButton::Right => "RMB".into(),
        MouseButton::Middle => "MMB".into(),
        MouseButton::Back => "M4".into(),
        MouseButton::Forward => "M5".into(),
        MouseButton::Other(n) => format!("M{n}"),
    }
}

pub fn pad_name(g: GamepadButton) -> String {
    use GamepadButton as G;
    match g {
        G::South => "A",
        G::East => "B",
        G::West => "X",
        G::North => "Y",
        G::LeftTrigger => "LB",
        G::RightTrigger => "RB",
        G::LeftTrigger2 => "LT",
        G::RightTrigger2 => "RT",
        G::LeftThumb => "L3",
        G::RightThumb => "R3",
        G::DPadUp => "D-pad up",
        G::DPadDown => "D-pad down",
        G::DPadLeft => "D-pad left",
        G::DPadRight => "D-pad right",
        _ => return format!("{g:?}"),
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_moves_to_whoever_gets_it_and_comes_off_again() {
        let mut b = Binds::default();
        for (p, was) in [
            (Press::Key(KeyCode::AltRight), Act::Attack),
            (Press::Mouse(MouseButton::Right), Act::Special),
            (Press::Pad(GamepadButton::South), Act::Attack),
        ] {
            assert_eq!(b.of(p), Some(was));
            b.give(Act::Jump, p);
            assert_eq!(b.of(p), Some(Act::Jump));
            assert!(b.all(was).all(|x| x != p));
            b.give(Act::Jump, p);
            assert_eq!(b.of(p), None);
        }
    }

    #[test]
    fn they_are_the_same_when_read_back() {
        let mut b = Binds::default();
        b.give(Act::Grab, Press::Key(KeyCode::Numpad4));
        b.give(Act::Jump, Press::Mouse(MouseButton::Other(9)));
        b.give(Act::Left, Press::Pad(GamepadButton::DPadLeft));
        b.swap = true;
        b.key_tilt = true;
        b.pad_tilt[1] = true;
        b.box_tilt = true;
        b.box_swap = true;
        b.overrides.insert("Xbox/1".into(), true);
        b.give(Act::Jump, Press::Box(GamepadButton::RightTrigger));
        b.clear(Act::Shield);
        let text = ron::ser::to_string_pretty(&b, default()).unwrap();
        assert_eq!(Binds::read(&text), Ok(b));
        assert!(Binds::read("nonsense").is_err());
    }

    #[test]
    fn something_missing_gets_its_usual_keys_if_they_are_free() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Key(KeyCode::BracketRight));
        b.desk.remove(&Act::Grab);
        b.desk.remove(&Act::Special);
        let read = Binds::read(&ron::to_string(&b).unwrap()).unwrap();
        assert!(read.keys(Act::Grab).is_empty());
        assert_eq!(read.keys(Act::Special), [KeyCode::Semicolon]);
        assert_eq!(read.of(Press::Key(KeyCode::BracketRight)), Some(Act::Jump));
    }

    #[test]
    fn old_xbox_defaults_change_but_custom_bumpers_stay() {
        use GamepadButton as G;
        let old = "(pads:({Grab:[RightTrigger,LeftTrigger]},{}),cube:false,swap:false)";
        let b = Binds::read(old).unwrap();
        assert_eq!(b.pad(Act::Grab), [G::RightTrigger]);
        assert_eq!(b.pad(Act::Tilt), [G::LeftTrigger]);
        let b = Binds::read(&old.replace("RightTrigger,LeftTrigger", "LeftTrigger")).unwrap();
        assert_eq!(b.of(Press::Pad(G::LeftTrigger)), Some(Act::Grab));
        assert_eq!(b.of(Press::Box(G::LeftTrigger)), Some(Act::Tilt));
    }

    #[test]
    fn old_smash_keys_keep_their_assignments() {
        let old = "(desk:{SmashLeft:(keys:[KeyI],mouse:[]),Attack:(keys:[KeyJ],mouse:[])},pads:({},{}),cube:false,swap:false)";
        let b = Binds::read(old).unwrap();
        assert_eq!(b.keys(Act::CLeft), [KeyCode::KeyI]);
        assert_eq!(b.of(Press::Key(KeyCode::KeyJ)), Some(Act::Attack));
        assert!(!b.key_tilt && !b.c_tilt(true));
    }

    #[test]
    fn the_active_custom_keyboard_survives_until_reset() {
        let old =
            "(desk:{Attack:(keys:[KeyG],mouse:[Left])},box_layout:true,other_desk:{},key_tilt:true,pads:({},{}),cube:false,swap:false)";
        let mut b = Binds::read(old).unwrap();
        assert_eq!(b.fill("{Attack}"), "G / A");
        assert!(b.key_tilt);
        b.reset(false);
        assert_eq!(b, Binds::default());
    }

    #[test]
    fn hints_say_the_keys_there_are() {
        let mut b = Binds::default();
        assert_eq!(
            b.fill("Move: {move}. Hit: {Attack}, {Jump}. Listen: {use}"),
            "Move: Enter W E F / left stick. Hit: R Alt / A, [ / X. Listen: LMB / A"
        );
        b.clear(Act::Attack);
        b.give(Act::Attack, Press::Mouse(MouseButton::Left));
        assert_eq!(b.fill("{Attack} / {use}"), "not set / LMB");
        assert_eq!(b.mark(Act::Attack, false), "?");
        b.give(Act::Attack, Press::Key(KeyCode::Enter));
        assert_eq!(b.fill("{Attack}"), "Enter");
    }

    #[test]
    fn every_set_has_everything_once() {
        let mut b = Binds::default();
        for i in [false, true] {
            b.cube = i;
            for a in Act::ALL {
                assert!(!b.keys(a).is_empty(), "{a:?}");
                for p in b.all(a) {
                    assert_eq!(b.of(p), Some(a), "{p:?}");
                    assert!(p.free());
                }
            }
        }
    }

    /// Changing one set leaves the others as they are, and going back and forth loses nothing.
    #[test]
    fn each_set_is_changed_by_itself() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Pad(GamepadButton::LeftThumb));
        assert_eq!(b.changed(), (false, true));
        b.cube = true;
        assert_eq!(b.changed(), (false, false));
        b.give(Act::Jump, Press::Key(KeyCode::KeyG));
        b.cube = false;
        assert_eq!(b.changed(), (true, true));
        b.reset(false);
        b.reset(true);
        assert_eq!(b, Binds::default());
    }

    /// There were two sets for the keyboard once. What was changed on the controller stays.
    #[test]
    fn an_older_file_keeps_its_controller() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Pad(GamepadButton::LeftThumb));
        let text = ron::to_string(&b).unwrap();
        let (from, to) = (text.find("desk:").unwrap(), text.find("pads:").unwrap());
        let old = format!(
            "{}desks:({{Smash:(keys:[KeyV],mouse:[Middle])}},{{}}),alone:true,{}",
            &text[..from],
            &text[to..]
        );
        assert_eq!(Binds::read(&old), Ok(b));
    }

    #[test]
    fn there_are_two_shields_at_most() {
        let mut b = Binds::default();
        for k in [KeyCode::KeyR, KeyCode::KeyT, KeyCode::KeyG] {
            b.give(Act::Shield, Press::Key(k));
            b.give(Act::Shield, Press::Pad(GamepadButton::LeftTrigger));
            assert_eq!(b.of(Press::Key(k)), Some(Act::Shield));
            assert_eq!(b.at_desk(Act::Shield).count(), 2);
            assert!(b.pad(Act::Shield).len() <= 2);
        }
        for b in [Binds::default(), Binds { cube: true, ..default() }] {
            assert!((1..=SHIELDS).contains(&b.at_desk(Act::Shield).count()));
            assert!((1..=SHIELDS).contains(&b.pad(Act::Shield).len()));
        }
    }
}
