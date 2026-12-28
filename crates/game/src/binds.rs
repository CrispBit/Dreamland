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
    SmashUp,
    SmashDown,
    SmashLeft,
    SmashRight,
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
        Self::SmashUp,
        Self::SmashDown,
        Self::SmashLeft,
        Self::SmashRight,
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
            Self::SmashUp => "Smash up",
            Self::SmashDown => "Smash down",
            Self::SmashLeft => "Smash left",
            Self::SmashRight => "Smash right",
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
            Self::SmashUp | Self::SmashDown | Self::SmashLeft | Self::SmashRight => Color::srgb(0.80, 0.28, 0.56),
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

/// A key does one thing, but a thing can have several keys. There is one set for the keyboard and the mouse, and
/// two for the controller, each changed by itself.
#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Binds {
    #[serde(default)]
    desk: BTreeMap<Act, Desk>,
    pads: [BTreeMap<Act, Vec<GamepadButton>>; 2],
    /// The controller is laid out as a GameCube's, with jump on Z.
    pub cube: bool,
    /// Move with the right stick and smash with the left.
    pub swap: bool,
}

type Of<T> = (Act, &'static [T]);

/// So many keys or buttons at most are a shield, on each set of controls.
const SHIELDS: usize = 2;

/// The left hand moves. Its little finger holds the shield, and its thumb jumps and has what makes a walk of a
/// run and a tilt of a smash, as Mod X is on a B0XX. The right hand rests on J, K and L, with the smashes round
/// its middle finger, each on the side it goes to. On foot it has the mouse instead, to look round, so
/// whatever is needed there is by the left hand or on the mouse too.
const KEYS: [Of<KeyCode>; 14] = {
    use KeyCode as K;
    [
        (Act::Up, &[K::KeyW]),
        (Act::Down, &[K::KeyS]),
        (Act::Left, &[K::KeyA]),
        (Act::Right, &[K::KeyD]),
        (Act::Attack, &[K::KeyJ]),
        (Act::Special, &[K::KeyK]),
        (Act::Jump, &[K::Space, K::KeyP]),
        (Act::Shield, &[K::ShiftLeft, K::Semicolon]),
        (Act::Grab, &[K::KeyL, K::KeyE]),
        (Act::SmashUp, &[K::KeyI]),
        (Act::SmashDown, &[K::Comma]),
        (Act::SmashLeft, &[K::KeyU]),
        (Act::SmashRight, &[K::KeyO]),
        (Act::Tilt, &[K::KeyC]),
    ]
};

const MOUSE: [Of<MouseButton>; 2] = [(Act::Attack, &[MouseButton::Left]), (Act::Special, &[MouseButton::Right])];

const PAD: [Of<GamepadButton>; 7] = {
    use GamepadButton as G;
    [
        (Act::Attack, &[G::South]),
        (Act::Special, &[G::East]),
        (Act::Jump, &[G::West, G::North]),
        (Act::Shield, &[G::LeftTrigger2, G::RightTrigger2]),
        (Act::Grab, &[G::RightTrigger, G::LeftTrigger]),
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

/// Ctrl+W closes a page and Alt+D leaves it.
fn fits(k: KeyCode) -> bool {
    !cfg!(target_arch = "wasm32") || !matches!(k, KeyCode::ControlLeft | KeyCode::AltLeft)
}

impl Default for Binds {
    fn default() -> Self {
        let mut desk = BTreeMap::<Act, Desk>::new();
        for (a, k) in KEYS {
            desk.entry(a).or_default().keys = k.iter().copied().filter(|k| fits(*k)).collect();
        }
        for (a, m) in MOUSE {
            desk.entry(a).or_default().mouse = m.to_vec();
        }
        let pad = |all: &[Of<GamepadButton>]| all.iter().map(|(a, g)| (*a, g.to_vec())).collect();
        Self {
            desk,
            pads: [pad(&PAD), pad(&CUBE)],
            cube: false,
            swap: false,
        }
    }
}

/// A key or a button.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Key(KeyCode),
    Mouse(MouseButton),
    Pad(GamepadButton),
}

impl Press {
    /// Some are spoken for, whatever anybody wants.
    pub fn free(self) -> bool {
        !matches!(
            self,
            Self::Key(KeyCode::Escape | KeyCode::F3 | KeyCode::F11 | KeyCode::Unidentified(_))
                | Self::Pad(GamepadButton::Start | GamepadButton::Mode)
        )
    }

    pub fn name(self) -> String {
        match self {
            Self::Key(k) => key_name(k),
            Self::Mouse(m) => mouse_name(m),
            Self::Pad(g) => pad_name(g),
        }
    }
}

impl Binds {
    /// The keyboard and mouse as they first were, or the controller in use.
    pub fn reset(&mut self, pad: bool) {
        let fresh = Self::default();
        if pad {
            self.pads[self.cube as usize] = fresh.pads[self.cube as usize].clone();
        } else {
            self.desk = fresh.desk;
        }
    }

    /// Whether anything on the keyboard or mouse has been changed, and on the controller in use.
    pub fn changed(&self) -> (bool, bool) {
        let fresh = Self {
            cube: self.cube,
            ..default()
        };
        let differs = |f: &dyn Fn(&Self, Act) -> Vec<Press>| Act::ALL.into_iter().any(|a| f(self, a) != f(&fresh, a));
        (
            differs(&|b, a| b.at_desk(a).collect()),
            differs(&|b, a| b.pad(a).iter().map(|g| Press::Pad(*g)).collect()),
        )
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
        Act::ALL.into_iter().find(|a| self.all(*a).any(|x| x == p))
    }

    /// Give `p` to `a`, whoever had it. If that was `a` itself, take it off instead.
    pub fn give(&mut self, a: Act, p: Press) {
        let had = self.of(p);
        let (desk, pad) = (&mut self.desk, &mut self.pads[self.cube as usize]);
        for s in desk.values_mut() {
            s.keys.retain(|x| Press::Key(*x) != p);
            s.mouse.retain(|x| Press::Mouse(*x) != p);
        }
        pad.values_mut().for_each(|s| s.retain(|x| Press::Pad(*x) != p));
        if had != Some(a) {
            // There is room for only so many: the new one takes the place of one like it.
            if a == Act::Shield {
                if let Some(s) = desk
                    .get_mut(&a)
                    .filter(|s| !matches!(p, Press::Pad(_)) && s.keys.len() + s.mouse.len() >= SHIELDS)
                {
                    let key = matches!(p, Press::Key(_));
                    if s.mouse.is_empty() || key && !s.keys.is_empty() {
                        s.keys.remove(0);
                    } else {
                        s.mouse.remove(0);
                    }
                }
                if let Some(s) = pad.get_mut(&a).filter(|s| matches!(p, Press::Pad(_)) && s.len() >= SHIELDS) {
                    s.remove(0);
                }
            }
            match p {
                Press::Key(k) => desk.entry(a).or_default().keys.push(k),
                Press::Mouse(m) => desk.entry(a).or_default().mouse.push(m),
                Press::Pad(g) => pad.entry(a).or_default().push(g),
            }
        }
    }

    pub fn clear(&mut self, a: Act) {
        self.desk.insert(a, default());
        self.pads[self.cube as usize].insert(a, default());
    }

    /// "J / A": the first key and the first button for something.
    pub fn say(&self, a: Act) -> String {
        let key = self.at_desk(a).next().map(Press::name);
        let pad = self.pad(a).first().map(|g| pad_name(*g));
        let all: Vec<_> = key.into_iter().chain(pad).collect();
        if all.is_empty() { "not set".into() } else { all.join(" / ") }
    }

    /// What to draw on the symbol for something, on a keyboard or on a controller.
    pub fn mark(&self, a: Act, pad: bool) -> String {
        if !pad {
            return self.at_desk(a).next().map_or("?".into(), Press::name);
        }
        let stick = matches!(a, Act::Up | Act::Down | Act::Left | Act::Right);
        if let Some(g) = self.pad(a).first().filter(|_| !stick) {
            return pad_name(*g);
        }
        let smash = if self.swap { "L" } else { "R" };
        match a {
            Act::Up => "\u{2191}".into(),
            Act::Down => "\u{2193}".into(),
            Act::Left => "\u{2190}".into(),
            Act::Right => "\u{2192}".into(),
            Act::SmashUp => format!("{smash}\u{2191}"),
            Act::SmashDown => format!("{smash}\u{2193}"),
            Act::SmashLeft => format!("{smash}\u{2190}"),
            Act::SmashRight => format!("{smash}\u{2192}"),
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
                n if n.iter().all(|n| n.chars().count() == 1) => names.concat(),
                _ => names.join(" "),
            }
        };
        let (left, right) = if self.swap { ("right", "left") } else { ("left", "right") };
        s.replace(
            "{move}",
            &format!("{} / {left} stick", four([Act::Up, Act::Left, Act::Down, Act::Right])),
        )
        .replace("{look}", &format!("Mouse / {right} stick"))
        .replace("{use}", &{
            let pad = self.pad(Act::Attack).first().map(|g| pad_name(*g));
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
            (Press::Key(KeyCode::KeyJ), Act::Attack),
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
        b.clear(Act::Shield);
        let text = ron::ser::to_string_pretty(&b, default()).unwrap();
        assert_eq!(Binds::read(&text), Ok(b));
        assert!(Binds::read("nonsense").is_err());
    }

    #[test]
    fn something_missing_gets_its_usual_keys_if_they_are_free() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Key(KeyCode::KeyE));
        b.desk.remove(&Act::Grab);
        let read = Binds::read(&ron::to_string(&b).unwrap()).unwrap();
        assert_eq!(read.keys(Act::Grab), [KeyCode::KeyL]);
        assert_eq!(read.of(Press::Key(KeyCode::KeyE)), Some(Act::Jump));
    }

    #[test]
    fn hints_say_the_keys_there_are() {
        let mut b = Binds::default();
        assert_eq!(
            b.fill("Move: {move}. Hit: {Attack}, {Jump}. Listen: {use}"),
            "Move: WASD / left stick. Hit: J / A, Space / X. Listen: LMB / A"
        );
        b.clear(Act::Attack);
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
        for k in [KeyCode::KeyQ, KeyCode::KeyT, KeyCode::KeyG] {
            b.give(Act::Shield, Press::Key(k));
            b.give(Act::Shield, Press::Pad(GamepadButton::LeftTrigger));
            assert_eq!(b.of(Press::Key(k)), Some(Act::Shield));
            assert_eq!(b.at_desk(Act::Shield).count(), 2);
            assert!(b.pad(Act::Shield).len() <= 2);
        }
        for b in [Binds::default(), Binds { cube: true, ..default() }] {
            assert!(b.at_desk(Act::Shield).count() == 2 && b.pad(Act::Shield).len() == 2);
        }
    }
}
