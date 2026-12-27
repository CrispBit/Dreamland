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
    /// With an attack: a tilt, where it would be a smash.
    Tilt,
    /// A smash to where the mouse points.
    Smash,
}

impl Act {
    pub const ALL: [Self; 15] = [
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
        Self::Smash,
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
            Self::Tilt => "Tilt, with attack",
            Self::Smash => "Smash, aimed",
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
            Self::Tilt => "Tilt",
            Self::Smash => "Smash",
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
            Self::SmashUp | Self::SmashDown | Self::SmashLeft | Self::SmashRight | Self::Smash => Color::srgb(0.80, 0.28, 0.56),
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

/// A key does one thing, but a thing can have several keys. There are two sets for the keyboard and two
/// for the controller, each changed by itself, and one of each is in use.
#[derive(Resource, Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Binds {
    desks: [BTreeMap<Act, Desk>; 2],
    pads: [BTreeMap<Act, Vec<GamepadButton>>; 2],
    /// Keyboard only. Otherwise the mouse aims.
    pub alone: bool,
    /// The controller is laid out as a GameCube's, with jump on Z.
    pub cube: bool,
    /// Move with the right stick and smash with the left.
    pub swap: bool,
}

type Of<T> = (Act, &'static [T]);

/// So many keys or buttons at most are a shield, on each set of controls.
const SHIELDS: usize = 2;

/// With a mouse: the left hand moves, the right aims. The little finger holds the shield, and the thumb has
/// what makes a tilt, as Mod X is on a B0XX. The keys from J on, and the arrows, are spare, for
/// whoever has no mouse at hand.
const KEYS: [Of<KeyCode>; 15] = {
    use KeyCode as K;
    [
        (Act::Up, &[K::KeyW]),
        (Act::Down, &[K::KeyS]),
        (Act::Left, &[K::KeyA]),
        (Act::Right, &[K::KeyD]),
        (Act::Attack, &[K::KeyJ]),
        (Act::Special, &[K::KeyK]),
        (Act::Jump, &[K::Space]),
        (Act::Shield, &[K::ShiftLeft]),
        (Act::Grab, &[K::KeyE, K::KeyF, K::KeyL]),
        (Act::Smash, &[K::KeyV]),
        (Act::SmashUp, &[K::ArrowUp]),
        (Act::SmashDown, &[K::ArrowDown]),
        (Act::SmashLeft, &[K::ArrowLeft]),
        (Act::SmashRight, &[K::ArrowRight]),
        (Act::Tilt, &[K::KeyC]),
    ]
};

const MOUSE: [Of<MouseButton>; 5] = {
    use MouseButton as M;
    [
        (Act::Attack, &[M::Left]),
        (Act::Special, &[M::Right]),
        (Act::Smash, &[M::Middle]),
        // The two by the thumb.
        (Act::Shield, &[M::Back]),
        (Act::Grab, &[M::Forward]),
    ]
};

/// The right hand has what it has in b0xx-ahk. The left one moves with four keys of its own, as up is
/// something to hold here, and on a B0XX it is by the right thumb.
const BOX: [Of<KeyCode>; 14] = {
    use KeyCode as K;
    [
        (Act::Up, &[K::KeyW]),
        (Act::Down, &[K::KeyS]),
        (Act::Left, &[K::KeyA]),
        (Act::Right, &[K::KeyD]),
        (Act::Attack, &[K::KeyM]),
        (Act::Special, &[K::KeyO]),
        (Act::Jump, &[K::KeyP, K::Digit0]),
        (Act::Shield, &[K::ShiftLeft, K::Digit9]),
        (Act::Grab, &[K::BracketLeft]),
        (Act::SmashUp, &[K::KeyK]),
        (Act::SmashDown, &[K::Space]),
        (Act::SmashLeft, &[K::KeyN]),
        (Act::SmashRight, &[K::Comma]),
        (Act::Tilt, &[K::KeyC]),
    ]
};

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
        let desk = |keys: &[Of<KeyCode>], mouse: &[Of<MouseButton>]| {
            let mut all = BTreeMap::<Act, Desk>::new();
            for (a, k) in keys {
                all.entry(*a).or_default().keys = k.iter().copied().filter(|k| fits(*k)).collect();
            }
            for (a, m) in mouse {
                all.entry(*a).or_default().mouse = m.to_vec();
            }
            all
        };
        let pad = |all: &[Of<GamepadButton>]| all.iter().map(|(a, g)| (*a, g.to_vec())).collect();
        Self {
            desks: [desk(&KEYS, &MOUSE), desk(&BOX, &[])],
            pads: [pad(&PAD), pad(&CUBE)],
            alone: false,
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
            Self::Key(KeyCode::Escape | KeyCode::F3 | KeyCode::Unidentified(_)) | Self::Pad(GamepadButton::Start | GamepadButton::Mode)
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
    fn desk(&self) -> &BTreeMap<Act, Desk> {
        &self.desks[self.alone as usize]
    }

    /// The keyboard in use as it first was, or the controller.
    pub fn reset(&mut self, pad: bool) {
        let fresh = Self::default();
        if pad {
            self.pads[self.cube as usize] = fresh.pads[self.cube as usize].clone();
        } else {
            self.desks[self.alone as usize] = fresh.desks[self.alone as usize].clone();
        }
    }

    /// Whether anything on the keyboard in use has been changed, and on the controller.
    pub fn changed(&self) -> (bool, bool) {
        let fresh = Self {
            alone: self.alone,
            cube: self.cube,
            ..default()
        };
        let differs = |f: &dyn Fn(&Self, Act) -> Vec<Press>| Act::ALL.into_iter().any(|a| f(self, a) != f(&fresh, a));
        (
            differs(&|b, a| b.at_desk(a).collect()),
            differs(&|b, a| b.pad(a).iter().map(|g| Press::Pad(*g)).collect()),
        )
    }

    /// Everything there is to do with the keyboard in use: only one of them has the mouse to aim a smash.
    pub fn acts(&self) -> impl Iterator<Item = Act> + use<> {
        let alone = self.alone;
        Act::ALL.into_iter().filter(move |a| !alone || *a != Act::Smash)
    }

    pub fn keys(&self, a: Act) -> &[KeyCode] {
        self.desk().get(&a).map_or(&[], |s| &s.keys)
    }

    pub fn mouse(&self, a: Act) -> &[MouseButton] {
        self.desk().get(&a).map_or(&[], |s| &s.mouse)
    }

    pub fn pad(&self, a: Act) -> &[GamepadButton] {
        self.pads[self.cube as usize].get(&a).map_or(&[], |s| s)
    }

    /// Mouse buttons first, then keys. The two by the thumb come last, as not every mouse has them.
    pub fn at_desk(&self, a: Act) -> impl Iterator<Item = Press> + '_ {
        let mouse = |rare: bool| {
            let all = self.mouse(a).iter().copied();
            all.filter(move |m| rare != matches!(m, MouseButton::Left | MouseButton::Right | MouseButton::Middle))
                .map(Press::Mouse)
        };
        mouse(false).chain(self.keys(a).iter().map(|k| Press::Key(*k))).chain(mouse(true))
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
        let (desk, pad) = (&mut self.desks[self.alone as usize], &mut self.pads[self.cube as usize]);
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
        self.desks[self.alone as usize].insert(a, default());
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
            Act::SmashRight | Act::Smash => format!("{smash}\u{2192}"),
            // A stick needs no modifier: it goes part of the way.
            Act::Tilt => "\u{bd}".into(),
            _ => "?".into(),
        }
    }

    /// Fills in a hint: `{Attack}` becomes the keys for it, `{move}` and `{look}` the ones for walking
    /// and looking round.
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
        .replace(
            "{look}",
            &format!(
                "{} / {right} stick",
                if self.alone {
                    four([Act::SmashUp, Act::SmashLeft, Act::SmashDown, Act::SmashRight])
                } else {
                    "Mouse".into()
                }
            ),
        )
    }

    fn read(text: &str) -> Result<Self, String> {
        let mut b: Self = ron::from_str(text).map_err(|e| e.to_string())?;
        // Something newer than the file: its usual keys, if nothing else has them by now.
        let (alone, cube, usual) = (b.alone, b.cube, Self::default());
        for i in [false, true] {
            (b.alone, b.cube) = (i, i);
            let k = i as usize;
            let new = |a: &Act| (!b.desks[k].contains_key(a), !b.pads[k].contains_key(a));
            for (a, (desk, pad)) in Act::ALL.map(|a| (a, new(&a))) {
                let keys = usual.desks[k].get(&a).filter(|_| desk).cloned().unwrap_or_default();
                let buttons = usual.pads[k].get(&a).filter(|_| pad).cloned().unwrap_or_default();
                let all = (keys.keys.into_iter().map(Press::Key))
                    .chain(keys.mouse.into_iter().map(Press::Mouse))
                    .chain(buttons.into_iter().map(Press::Pad));
                for p in all {
                    if b.of(p).is_none() {
                        b.give(a, p);
                    }
                }
            }
        }
        (b.alone, b.cube) = (alone, cube);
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
        (b.swap, b.alone) = (true, true);
        b.clear(Act::Shield);
        let text = ron::ser::to_string_pretty(&b, default()).unwrap();
        assert_eq!(Binds::read(&text), Ok(b));
        assert!(Binds::read("nonsense").is_err());
    }

    #[test]
    fn something_missing_gets_its_usual_keys_if_they_are_free() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Key(KeyCode::KeyF));
        b.desks[0].remove(&Act::Grab);
        let read = Binds::read(&ron::to_string(&b).unwrap()).unwrap();
        assert_eq!(read.keys(Act::Grab), [KeyCode::KeyE, KeyCode::KeyL]);
        assert_eq!(read.of(Press::Key(KeyCode::KeyF)), Some(Act::Jump));
    }

    #[test]
    fn hints_say_the_keys_there_are() {
        let mut b = Binds::default();
        assert_eq!(
            b.fill("Move: {move}. Hit: {Attack}, {Jump}"),
            "Move: WASD / left stick. Hit: LMB / A, Space / X"
        );
        b.alone = true;
        assert_eq!(b.fill("{Attack}"), "M / A");
        b.clear(Act::Attack);
        b.give(Act::Attack, Press::Key(KeyCode::Enter));
        assert_eq!(b.fill("{Attack}"), "Enter");
    }

    #[test]
    fn every_set_has_everything_once() {
        let mut b = Binds::default();
        for i in [false, true] {
            (b.alone, b.cube) = (i, i);
            for a in Act::ALL {
                assert_eq!(b.at_desk(a).next().is_some(), b.acts().any(|x| x == a), "{a:?}");
                for p in b.all(a) {
                    assert_eq!(b.of(p), Some(a), "{p:?}");
                    assert!(p.free());
                }
            }
        }
    }

    /// Changing one set leaves the other as it is, and going back and forth loses nothing.
    #[test]
    fn each_set_is_changed_by_itself() {
        let mut b = Binds::default();
        b.give(Act::Jump, Press::Key(KeyCode::KeyG));
        assert_eq!(b.changed(), (true, false));
        b.alone = true;
        assert_eq!(b.changed(), (false, false));
        assert_eq!(b.of(Press::Key(KeyCode::KeyG)), None);
        b.alone = false;
        assert_eq!(b.of(Press::Key(KeyCode::KeyG)), Some(Act::Jump));
        b.reset(false);
        assert_eq!(b, Binds::default());
    }

    #[test]
    fn there_are_two_shields_at_most() {
        for alone in [false, true] {
            let mut b = Binds { alone, ..default() };
            for k in [KeyCode::KeyQ, KeyCode::KeyT, KeyCode::KeyG] {
                b.give(Act::Shield, Press::Key(k));
                b.give(Act::Shield, Press::Pad(GamepadButton::LeftTrigger));
                assert_eq!(b.of(Press::Key(k)), Some(Act::Shield));
                assert_eq!(b.at_desk(Act::Shield).count(), 2);
                assert!(b.pad(Act::Shield).len() <= 2);
            }
        }
        for b in [
            Binds::default(),
            Binds {
                alone: true,
                cube: true,
                ..default()
            },
        ] {
            assert!(b.at_desk(Act::Shield).count() == 2 && b.pad(Act::Shield).len() == 2);
        }
    }
}
