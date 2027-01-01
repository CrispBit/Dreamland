//! Keyboard and controller to one [`Input`] per tick.
//!
//! A fight is a flat picture (`World::steer`), so keys lose nothing against a stick, and it is fought with them
//! alone. The fight times flicks on both devices. The mouse turns the view on foot.

use crate::Match;
use crate::binds::{Act, Binds, Press};
use crate::camera::Eye;
use crate::select::Device;
use bevy::input::gamepad::{AxisSettings, GamepadSettings};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::{CursorGrabMode, CursorOptions, PrimaryWindow};
use dreamland_fight::{Input, button as b};

pub fn plugin(app: &mut App) {
    app.init_resource::<Controls>().init_resource::<Second>().add_systems(
        RunFixedMainLoop,
        // Before the fight moves on, or everything pressed would wait for the next picture.
        (plug, read, catch).chain().in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop),
    );
}

#[derive(Resource, Default)]
pub struct Controls {
    stick: Vec2,
    cstick: Vec2,
    held: u8,
    /// Presses since the last tick, so a very quick tap is never lost.
    tapped: u8,
    /// Direction of a key press already released by the time the picture was drawn.
    direction: Option<Vec2>,
    /// The same for the right stick.
    flicked: Option<Vec2>,
    wait_for_center: bool,
    /// The actions held now, and the stick as it is on the screen.
    pub acts: Held,
    pub screen: Vec2,
    /// How far the mouse has turned the view on foot, in radians, since it was last asked.
    look: Vec2,
    /// Held since before it meant anything, so it means nothing until it is let go.
    numb: Held,
    /// The browser has just let go of the mouse: somebody pressed Esc.
    pub freed: bool,
}

impl Controls {
    /// What the next tick will see, without using it up.
    pub fn peek(&self) -> Input {
        let stick = self.direction.unwrap_or(self.stick);
        let flick = self.flicked.filter(|_| !Input::c_active(self.cstick));
        Input::new(stick, flick.unwrap_or(self.cstick), self.held | self.tapped)
    }

    /// Stand in for the player.
    pub fn play(&mut self, i: Input) {
        *self = Self {
            stick: i.stick(),
            cstick: i.cstick(),
            held: i.buttons,
            tapped: 0,
            ..default()
        };
    }

    pub fn looked(&mut self) -> Vec2 {
        std::mem::take(&mut self.look)
    }

    /// Forget what is pressed: it was for a menu.
    pub fn let_go(&mut self) {
        *self = Self {
            numb: self.acts,
            wait_for_center: self.wait_for_center || Input::c_active(self.cstick),
            acts: self.acts,
            freed: self.freed,
            ..default()
        };
    }

    pub fn take(&mut self) -> Input {
        let input = self.peek();
        (self.tapped, self.direction, self.flicked) = (0, None, None);
        input
    }
}

const BUTTONS: [(Act, u8); 5] = [
    (Act::Attack, b::ATTACK),
    (Act::Special, b::SPECIAL),
    (Act::Jump, b::JUMP),
    (Act::Shield, b::SHIELD),
    (Act::Grab, b::GRAB),
];

/// A walk is just short of a dash.
const WALK: f32 = 0.6;

/// From the ground to the screen, where up is away from the camera.
pub fn seen(way: Vec2, forward: Vec2) -> Vec2 {
    Vec2::new(way.dot(Vec2::new(-forward.y, forward.x)), way.dot(forward))
}

/// A stick is dead in the middle and full a little before its rim, which worn ones never reach.
const REST: f32 = 0.12;
const RIM: f32 = 0.95;
/// The fight takes less than this for nothing, so the lightest tilt starts there.
const LEAST: f32 = 0.26;

/// A controller's stick: any angle as it is, any strength from [`LEAST`] to all the way.
fn tilt(raw: Vec2) -> Vec2 {
    let far = raw.length();
    if far < REST {
        return Vec2::ZERO;
    }
    let k = ((far - REST) / (RIM - REST)).min(1.0);
    raw / far * LEAST.lerp(1.0, k)
}

/// Bevy rounds small values off on each axis by itself, which bends every angle near up, down, left
/// and right. [`tilt`] does it by distance instead.
fn plug(mut pads: Query<&mut GamepadSettings, Added<GamepadSettings>>) {
    for mut s in &mut pads {
        if let Ok(raw) = AxisSettings::new(-1.0, 0.0, 0.0, 1.0, 0.0) {
            s.default_axis_settings = raw;
        }
    }
}

/// Which actions are held, as a set.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Held(pub u32);

impl Held {
    pub fn has(self, a: Act) -> bool {
        self.0 & (1 << a as u32) != 0
    }

    pub fn with(self, a: Act) -> Self {
        Self(self.0 | 1 << a as u32)
    }

    pub fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn of(all: &[Act]) -> Self {
        all.iter().fold(Self::default(), |h, a| h.with(*a))
    }

    fn buttons(self) -> u8 {
        let light = if self.has(Act::Attack) && self.has(Act::Tilt) { b::TILT } else { 0 };
        BUTTONS.iter().filter(|(a, _)| self.has(*a)).fold(light, |all, (_, bit)| all | bit)
    }

    /// Both sticks as keys mean them, up being away from the camera.
    fn sticks(self, past: &mut Past) -> (Vec2, Vec2) {
        let axis = |neg: Act, pos: Act| self.has(pos) as i8 as f32 - self.has(neg) as i8 as f32;
        // Of two opposite directions the later one counts, as on a B0XX: no need to let go to turn round.
        let later = |neg: Act, pos: Act, was: f32| match (self.has(neg) && self.has(pos), past.both(neg, pos)) {
            (false, _) => axis(neg, pos),
            (true, true) => was,
            (true, false) => -was,
        };
        let way = Vec2::new(later(Act::Left, Act::Right, past.way.x), later(Act::Down, Act::Up, past.way.y));
        (past.held, past.way) = (self, way);
        let cstick = Vec2::new(axis(Act::CLeft, Act::CRight), axis(Act::CDown, Act::CUp));
        let mut stick = way.normalize_or_zero();
        if self.has(Act::Tilt) {
            stick.x *= WALK;
        }
        (stick, cstick)
    }

    /// What the fight would see, and the stick before the camera turned it.
    pub fn input(self, forward: Vec2, past: &mut Past) -> (Input, Vec2) {
        let (stick, cstick) = self.sticks(past);
        (
            Input::new(turned(stick, forward), cstick.clamp_length_max(1.0), self.buttons()),
            stick,
        )
    }
}

/// What the keys were doing just before.
#[derive(Default)]
pub struct Past {
    held: Held,
    way: Vec2,
}

impl Past {
    fn both(&self, a: Act, b: Act) -> bool {
        self.held.has(a) && self.held.has(b)
    }
}

/// From the screen, where up is away from the camera, to the ground.
fn turned(stick: Vec2, forward: Vec2) -> Vec2 {
    let right = Vec2::new(-forward.y, forward.x);
    (right * stick.x + forward * stick.y).clamp_length_max(1.0)
}

/// Radians for each step of the mouse.
const LOOK: f32 = 0.0028;

/// On foot the mouse turns the view, so it must not run into the edge of the screen. In a fight and in
/// the menus it points again.
fn catch(
    eye: Res<Eye>,
    paused: Option<Res<crate::pause::Pause>>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut c: ResMut<Controls>,
    mut had: Local<bool>,
    mut windows: Query<(&Window, &mut CursorOptions), With<PrimaryWindow>>,
) {
    for (w, mut o) in &mut windows {
        let on = eye.walk && w.focused && paused.is_none();
        // A page may be refused the mouse, and loses it again on Esc. A click asks once more.
        let has = held_by_page();
        let lost = on && has == Some(false);
        c.freed |= lost && std::mem::take(&mut *had);
        *had |= has == Some(true);
        *had &= on;
        if lost && mouse.get_just_pressed().next().is_some() && o.grab_mode != CursorGrabMode::None {
            o.grab_mode = CursorGrabMode::None;
        } else if o.visible == on || (on && o.grab_mode == CursorGrabMode::None) {
            o.visible = !on;
            o.grab_mode = if on { CursorGrabMode::Locked } else { CursorGrabMode::None };
        }
    }
}

/// Whether the page has the mouse to itself. Nothing where that is not a question.
fn held_by_page() -> Option<bool> {
    #[cfg(target_arch = "wasm32")]
    return Some(web_sys::window()?.document()?.pointer_lock_element().is_some());
    #[cfg(not(target_arch = "wasm32"))]
    None
}

/// The second player's, when there are two.
#[derive(Resource, Default)]
pub struct Second(pub Controls);

/// What is remembered of the hands on a device.
#[derive(Default)]
pub struct Grip {
    past: Past,
    clicks: Held,
    /// A controller that is there, so that one that goes missing is noticed.
    there: bool,
}

/// Everything there is to press.
struct Things<'a> {
    keys: &'a ButtonInput<KeyCode>,
    mouse: &'a ButtonInput<MouseButton>,
    moved: Vec2,
    pads: Vec<(Entity, &'a Gamepad)>,
    binds: &'a Binds,
    eye: &'a Eye,
}

#[allow(clippy::too_many_arguments)]
pub fn read(
    mut c: ResMut<Controls>,
    mut second: ResMut<Second>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    moved: Res<AccumulatedMouseMotion>,
    m: Option<Res<Match>>,
    pads: Query<(Entity, &Gamepad)>,
    binds: Res<Binds>,
    eye: Res<Eye>,
    mut grips: Local<[Grip; 2]>,
) {
    let all = Things {
        keys: &keys,
        mouse: &mouse,
        moved: moved.delta,
        pads: pads.iter().collect(),
        binds: &binds,
        eye: &eye,
    };
    let [one, two] = &mut *grips;
    match m.as_ref().and_then(|m| m.seats) {
        Some(seats) => {
            sit(seats[0], &mut c, one, &all);
            sit(seats[1], &mut second.0, two, &all);
            // Either may lose their controller, and one place looks for it.
            c.freed |= std::mem::take(&mut second.0.freed);
        }
        None => sit(Device::Any, &mut c, one, &all),
    }
}

/// One player at their device.
fn sit(d: Device, c: &mut Controls, grip: &mut Grip, all: &Things) {
    let Things {
        keys, mouse, binds, eye, ..
    } = *all;
    let desk = matches!(d, Device::Any | Device::Desk);
    let pads = || {
        all.pads
            .iter()
            .filter(move |(e, _)| d == Device::Any || d == Device::Pad(*e))
            .map(|(_, p)| *p)
    };
    if let Device::Pad(_) = d {
        // Its plug came out: that stops the fight, the same as Esc.
        let there = pads().next().is_some();
        c.freed |= grip.there && !there;
        grip.there = there;
    }
    let (mut held, mut new, mut clicks) = (Held::default(), Held::default(), Held::default());
    let mut pad_c = false;
    let mut shielding = false;
    let mut press = |a: Act, on: bool, fresh: bool| {
        shielding |= a == Act::Shield && on && !fresh;
        if on {
            held = held.with(a);
        }
        if fresh {
            new = new.with(a);
        }
    };
    for a in Act::ALL {
        for p in binds.all(a) {
            match p {
                Press::Key(k) if desk => press(a, keys.pressed(k), keys.just_pressed(k)),
                Press::Mouse(m) if desk && eye.walk => {
                    let fresh = mouse.just_pressed(m);
                    let down = mouse.pressed(m) && (fresh || grip.clicks.has(a));
                    if down {
                        clicks = clicks.with(a);
                    }
                    press(a, down, fresh);
                }
                Press::Pad(g) => {
                    let (on, fresh) = (pads().any(|p| p.pressed(g)), pads().any(|p| p.just_pressed(g)));
                    pad_c |= (on || fresh) && matches!(a, Act::CUp | Act::CDown | Act::CLeft | Act::CRight);
                    press(a, on, fresh);
                }
                _ => {}
            }
        }
    }
    grip.clicks = clicks;
    let every = held;
    c.numb.0 &= held.0;
    held.0 &= !c.numb.0;
    new.0 &= !c.numb.0;
    let down = held.and(new);
    let tap = (down != held).then(|| down.sticks(&mut grip.past));
    let (mut stick, mut cstick) = held.sticks(&mut grip.past);
    let aiming = new.has(Act::Attack) || new.has(Act::Special);
    let pending = c.tapped & (b::ATTACK | b::SPECIAL) != 0;
    if let Some((_, flick)) = tap
        && flick != cstick
        && Input::c_active(flick)
    {
        c.flicked = Some(flick);
        if binds.c_tilt(pad_c) {
            c.tapped |= b::TILT;
        }
    }
    let mut way = tap.map_or(stick, |(way, _)| way);
    if eye.walk {
        if held.has(Act::Tilt) {
            stick = stick.clamp_length_max(WALK);
        }
        if down.has(Act::Tilt) {
            way = way.clamp_length_max(WALK);
        }
    }
    let mut off_center = false;
    for pad in pads() {
        let (mut left, mut right) = (tilt(pad.left_stick()), tilt(pad.right_stick()));
        if binds.swap {
            std::mem::swap(&mut left, &mut right);
        }
        // Whichever is further, each way by itself, so that the buttons for up and down go with the stick.
        stick = Vec2::select(left.abs().cmpgt(stick.abs()), left, stick);
        way = Vec2::select(left.abs().cmpgt(way.abs()), left, way);
        off_center |= Input::c_active(right);
        if !c.wait_for_center && right.length_squared() > cstick.length_squared() {
            cstick = right;
            pad_c = true;
        }
    }
    c.wait_for_center &= off_center;
    c.acts = every;
    c.screen = stick;
    c.stick = turned(stick, eye.forward);
    let cstick = cstick.clamp_length_max(1.0);
    c.held = held.buttons();
    c.tapped |= new.buttons();
    if shielding && new.has(Act::Shield) {
        c.tapped |= b::RESHIELD;
    }
    if aiming || !pending && way != Vec2::ZERO {
        c.direction = Some(if way == stick { c.stick } else { turned(way, eye.forward) });
    }
    if new.has(Act::Attack) && down.has(Act::Tilt) {
        c.tapped |= b::TILT;
    }
    if Input::c_active(cstick) {
        let tilt = binds.c_tilt(pad_c);
        if !Input::c_active(c.cstick) {
            c.flicked = Some(cstick);
            if tilt {
                c.tapped |= b::TILT;
            }
        }
        if tilt && !down.has(Act::Attack) {
            c.held |= b::TILT;
        }
    }
    c.cstick = cstick;
    c.look = if eye.walk { c.look + all.moved * LOOK } else { Vec2::ZERO };
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use bevy::input::gamepad::*;

    /// A game with a controller in it, and nothing else.
    fn plugged() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, plugin))
            .init_resource::<Eye>()
            .init_resource::<Binds>();
        let pad = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(GamepadConnectionEvent::new(
            pad,
            GamepadConnection::Connected {
                name: "test".into(),
                vendor_id: None,
                product_id: None,
            },
        ));
        app.update();
        (app, pad)
    }

    fn button(app: &mut App, pad: Entity, g: GamepadButton, v: f32) {
        app.world_mut()
            .write_message(RawGamepadEvent::Button(RawGamepadButtonChangedEvent::new(pad, g, v)));
    }

    fn axis(app: &mut App, pad: Entity, a: GamepadAxis, v: f32) {
        app.world_mut()
            .write_message(RawGamepadEvent::Axis(RawGamepadAxisChangedEvent::new(pad, a, v)));
    }

    #[test]
    fn every_controller_button_does_its_job() {
        for (g, bit) in BUTTONS
            .iter()
            .flat_map(|(a, bit)| Binds::default().pad(*a).to_vec().into_iter().map(|g| (g, *bit)))
        {
            let (mut app, pad) = plugged();
            button(&mut app, pad, g, 1.0);
            app.update();
            let held = app.world_mut().resource_mut::<Controls>().take();
            assert_eq!(held.buttons, bit, "{g:?}");
            button(&mut app, pad, g, 0.0);
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().buttons, 0, "{g:?} let go");
        }
    }

    /// Two players: what one presses is nothing to the other.
    #[test]
    fn each_has_their_own_device() {
        use bevy::input::ButtonState;
        use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
        let (mut app, pad) = plugged();
        let kind = dreamland_fight::Kind::Third;
        let mut m = Match::new([kind; 2], [None, None]);
        // Seen from the side, the first on the left.
        let right = m.fight.fighters[0].facing;
        let right = Vec2::new(right.x, right.y);
        app.world_mut().resource_mut::<Eye>().forward = Vec2::new(right.y, -right.x);
        m.seats = Some([Device::Desk, Device::Pad(pad)]);
        app.insert_resource(m);
        let key = |app: &mut App, key_code, state| {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        };
        button(&mut app, pad, GamepadButton::South, 1.0);
        app.update();
        let take = |app: &mut App| {
            [
                app.world_mut().resource_mut::<Controls>().take(),
                app.world_mut().resource_mut::<Second>().0.take(),
            ]
        };
        assert_eq!(take(&mut app).map(|i| i.buttons), [0, b::ATTACK]);
        button(&mut app, pad, GamepadButton::South, 0.0);
        key(&mut app, KeyCode::KeyW, ButtonState::Pressed);
        app.update();
        let [a, c] = take(&mut app).map(|i| i.stick());
        assert!(a.dot(right) < -0.9 && c == Vec2::ZERO, "{a} {c}");
        key(&mut app, KeyCode::KeyW, ButtonState::Released);
        axis(&mut app, pad, GamepadAxis::LeftStickX, 1.0);
        app.update();
        let [a, c] = take(&mut app).map(|i| i.stick());
        assert!(a == Vec2::ZERO && c.dot(right) > 0.9, "{a} {c}");
        // A controller that goes missing stops the fight.
        assert!(!app.world().resource::<Controls>().freed);
        app.world_mut().entity_mut(pad).remove::<Gamepad>();
        app.update();
        assert!(app.world().resource::<Controls>().freed);
    }

    /// Down and up again between two ticks still counts, once.
    #[test]
    fn a_quick_tap_is_not_lost() {
        let (mut app, pad) = plugged();
        button(&mut app, pad, GamepadButton::South, 1.0);
        app.update();
        button(&mut app, pad, GamepadButton::South, 0.0);
        app.update();
        let mut c = app.world_mut().resource_mut::<Controls>();
        assert_eq!(c.take().buttons, b::ATTACK);
        assert_eq!(c.take().buttons, 0);
    }

    #[test]
    fn the_sticks_reach_all_the_way_and_rest_at_nothing() {
        let (mut app, pad) = plugged();
        app.world_mut().resource_mut::<Eye>().forward = Vec2::NEG_Y;
        // Worn sticks do not rest quite in the middle.
        axis(&mut app, pad, GamepadAxis::LeftStickX, 0.04);
        axis(&mut app, pad, GamepadAxis::LeftStickY, -0.04);
        app.update();
        assert_eq!(app.world().resource::<Controls>().peek().stick(), Vec2::ZERO);
        axis(&mut app, pad, GamepadAxis::LeftStickX, 0.0);
        axis(&mut app, pad, GamepadAxis::LeftStickY, 1.0);
        axis(&mut app, pad, GamepadAxis::RightStickX, -1.0);
        app.update();
        let i = app.world().resource::<Controls>().peek();
        assert!(i.stick().distance(Vec2::NEG_Y) < 0.02, "{}", i.stick());
        assert!(i.cstick().distance(Vec2::NEG_X) < 0.02, "{}", i.cstick());
    }

    #[test]
    fn changed_controls_are_obeyed() {
        use crate::binds::Press;
        let (mut app, pad) = plugged();
        let mut binds = app.world_mut().resource_mut::<Binds>();
        binds.give(Act::Jump, Press::Key(KeyCode::KeyJ));
        binds.give(Act::Left, Press::Pad(GamepadButton::DPadLeft));
        binds.swap = true;
        assert_eq!(hold(&mut app, &[KeyCode::KeyJ]).buttons, b::JUMP);
        button(&mut app, pad, GamepadButton::DPadLeft, 1.0);
        assert!((hold(&mut app, &[]).stick().length() - 1.0).abs() < 0.01);
        button(&mut app, pad, GamepadButton::DPadLeft, 0.0);
        axis(&mut app, pad, GamepadAxis::RightStickX, 1.0);
        let i = hold(&mut app, &[]);
        assert_eq!((i.stick().length() > 0.98, i.cstick()), (true, Vec2::ZERO));
    }

    fn hold(app: &mut App, held: &[KeyCode]) -> Input {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.reset_all();
        for k in held {
            keys.press(*k);
        }
        app.update();
        app.world_mut().resource_mut::<Controls>().take()
    }

    #[test]
    fn the_walk_key_forces_tilts_without_faking_a_c_stick() {
        use KeyCode::*;
        let mut app = plugged().0;
        for k in [Enter, KeyE, KeyW, KeyF] {
            let a = hold(&mut app, &[k, AltRight]);
            assert_eq!((a.buttons, a.cstick()), (b::ATTACK, Vec2::ZERO));
            let light = hold(&mut app, &[k, KeyV, AltRight]);
            assert_eq!((light.buttons, light.cstick()), (b::ATTACK | b::TILT, Vec2::ZERO));
            assert!(light.stick().dot(a.stick()) > 0.55);
        }
        let walk = hold(&mut app, &[KeyF, KeyV]).stick().length();
        assert!((walk - WALK).abs() < 0.02 && walk < dreamland_fight::fighter::GO);
        app.world_mut().resource_mut::<Eye>().walk = true;
        assert!((hold(&mut app, &[Enter, KeyV]).stick().length() - WALK).abs() < 0.02);
    }

    #[test]
    fn neutral_attacks_are_separate_from_the_c_keys() {
        use KeyCode::*;
        let mut app = plugged().0;
        for jump in [BracketLeft, Minus] {
            let air = hold(&mut app, &[jump, AltRight]);
            assert_eq!(
                (air.buttons, air.stick(), air.cstick()),
                (b::JUMP | b::ATTACK, Vec2::ZERO, Vec2::ZERO)
            );
        }
        let drift = hold(&mut app, &[KeyF, Comma]);
        assert_eq!((drift.stick(), drift.cstick()), (Vec2::X, Vec2::NEG_X));
        for (key, button) in [
            (Semicolon, b::SPECIAL),
            (BracketRight, b::GRAB),
            (KeyQ, b::SHIELD),
            (KeyP, b::SHIELD),
        ] {
            assert_eq!(hold(&mut app, &[key]).buttons, button);
        }
    }

    #[test]
    fn a_second_shield_key_is_a_new_press() {
        use bevy::input::ButtonState::{self, *};
        use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
        let (mut app, pad) = plugged();
        let key = |app: &mut App, key_code, state: ButtonState| {
            app.world_mut().write_message(KeyboardInput {
                key_code,
                logical_key: Key::Unidentified(NativeKey::Unidentified),
                state,
                text: None,
                repeat: false,
                window: Entity::PLACEHOLDER,
            });
        };
        let next = |app: &mut App| {
            app.update();
            app.world_mut().resource_mut::<Controls>().take().buttons
        };
        for (first, second) in [(KeyCode::KeyQ, KeyCode::KeyP), (KeyCode::KeyP, KeyCode::KeyQ)] {
            key(&mut app, first, Pressed);
            assert_eq!(next(&mut app), b::SHIELD);
            key(&mut app, second, Pressed);
            assert_eq!(next(&mut app), b::SHIELD | b::RESHIELD);
            assert_eq!(next(&mut app), b::SHIELD);
            key(&mut app, second, Released);
            assert_eq!(next(&mut app), b::SHIELD);
            // Down and up again between two pictures.
            key(&mut app, second, Pressed);
            key(&mut app, second, Released);
            assert_eq!(next(&mut app), b::SHIELD | b::RESHIELD);
            key(&mut app, first, Released);
            assert_eq!(next(&mut app), 0);
        }
        button(&mut app, pad, GamepadButton::LeftTrigger2, 1.0);
        assert_eq!(next(&mut app), b::SHIELD);
        button(&mut app, pad, GamepadButton::RightTrigger2, 1.0);
        assert_eq!(next(&mut app), b::SHIELD | b::RESHIELD);
    }

    #[test]
    fn c_keys_and_the_controllers_attack_stick_can_disagree() {
        use KeyCode::*;
        let (mut app, pad) = plugged();
        for tilt in [false, true] {
            let mut binds = app.world_mut().resource_mut::<Binds>();
            binds.key_tilt = tilt;
            binds.pad_tilt[0] = !tilt;
            for (key, dir) in [(Period, Vec2::Y), (Space, Vec2::NEG_Y), (Comma, Vec2::NEG_X), (Slash, Vec2::X)] {
                let i = hold(&mut app, &[key]);
                assert_eq!((i.cstick(), i.held(b::TILT)), (dir, tilt));
                hold(&mut app, &[]);
            }
            for swap in [false, true] {
                app.world_mut().resource_mut::<Binds>().swap = swap;
                let x = if swap { GamepadAxis::LeftStickX } else { GamepadAxis::RightStickX };
                axis(&mut app, pad, x, -0.4);
                app.update();
                axis(&mut app, pad, x, -1.0);
                app.update();
                axis(&mut app, pad, x, 0.0);
                let i = hold(&mut app, &[]);
                assert_eq!((i.cstick(), i.held(b::TILT)), (Vec2::NEG_X, !tilt));
                assert_eq!(hold(&mut app, &[]), Input::default());
            }
        }
    }

    #[test]
    fn holding_a_tilt_key_does_not_turn_the_next_flick_and_attack_into_a_tilt() {
        use KeyCode::*;
        let (mut app, _) = plugged();
        app.world_mut().resource_mut::<Binds>().key_tilt = true;
        assert!(hold(&mut app, &[Comma]).held(b::TILT));
        assert_eq!(hold(&mut app, &[Comma, KeyF, AltRight]).buttons, b::ATTACK);
    }

    #[test]
    fn a_stick_gives_every_angle_and_strength() {
        let (mut app, pad) = plugged();
        app.world_mut().resource_mut::<Eye>().forward = Vec2::NEG_Y;
        for deg in (0..360).step_by(3) {
            let way = Vec2::from_angle((deg as f32).to_radians());
            for far in [0.2, 0.5, 0.8, 1.0] {
                axis(&mut app, pad, GamepadAxis::LeftStickX, way.x * far);
                axis(&mut app, pad, GamepadAxis::LeftStickY, way.y * far);
                app.update();
                let s = app.world().resource::<Controls>().peek().stick();
                // Up on the stick is away from the camera, so -Y here.
                let off = Vec2::new(s.x, -s.y).angle_to(way).to_degrees().abs();
                assert!(off < 1.5, "{deg} at {far}: {s}, {off} off");
                let want = LEAST.lerp(1.0, ((far - REST) / (RIM - REST)).min(1.0));
                assert!((s.length() - want).abs() < 0.01, "{deg} at {far}: {} for {want}", s.length());
            }
        }
    }

    #[test]
    fn the_later_of_two_opposite_keys_counts() {
        let mut past = Past::default();
        let mut x = |acts: &[Act]| Held::of(acts).sticks(&mut past).0.x;
        assert_eq!(x(&[Act::Left]), -1.0);
        assert_eq!(x(&[Act::Left, Act::Right]), 1.0);
        assert_eq!(x(&[Act::Left, Act::Right]), 1.0);
        assert_eq!(x(&[Act::Left]), -1.0);
        assert_eq!(x(&[]), 0.0);
        assert_eq!(x(&[Act::Left, Act::Right]), 0.0);
    }

    #[test]
    fn the_mouse_turns_the_view_only_on_foot() {
        for walk in [true, false] {
            let (mut app, _) = plugged();
            app.world_mut().resource_mut::<Eye>().walk = walk;
            app.add_systems(
                PreUpdate,
                (|mut m: ResMut<AccumulatedMouseMotion>| m.delta = Vec2::X * 100.0).after(bevy::input::InputSystems),
            );
            app.update();
            let look = app.world_mut().resource_mut::<Controls>().looked();
            assert_eq!(look.x > 0.1, walk);
        }
    }

    #[test]
    fn a_directional_attack_between_pictures_counts_for_one_tick() {
        let (mut app, _) = plugged();
        app.add_systems(
            PreUpdate,
            (|mut keys: ResMut<ButtonInput<KeyCode>>| {
                for key in [KeyCode::Enter, KeyCode::AltRight] {
                    keys.press(key);
                    keys.release(key);
                }
            })
            .after(bevy::input::InputSystems),
        );
        app.update();
        let mut pad = app.world_mut().resource_mut::<Controls>();
        let first = pad.take();
        assert_eq!((first.buttons, first.cstick()), (b::ATTACK, Vec2::ZERO));
        assert!(first.stick().length() > 0.98);
        assert_eq!(pad.take(), Input::default());
    }

    #[test]
    fn a_direction_held_between_ticks_reaches_one_tick() {
        let (mut app, _) = plugged();
        let key = KeyCode::KeyF;
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
        app.update();
        let mut pad = app.world_mut().resource_mut::<Controls>();
        assert_eq!(pad.take().stick(), Vec2::X);
        assert_eq!(pad.take(), Input::default());
    }

    #[test]
    fn leaving_a_menu_with_the_attack_stick_held_does_not_attack() {
        for swap in [false, true] {
            let (mut app, pad) = plugged();
            app.world_mut().resource_mut::<Binds>().swap = swap;
            let axis_x = if swap { GamepadAxis::LeftStickX } else { GamepadAxis::RightStickX };
            axis(&mut app, pad, axis_x, 1.0);
            app.update();
            app.world_mut().resource_mut::<Controls>().let_go();
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take(), Input::default());
            axis(&mut app, pad, axis_x, 0.0);
            app.update();
            axis(&mut app, pad, axis_x, -1.0);
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().cstick(), Vec2::NEG_X);
        }
    }

    #[test]
    fn mouse_buttons_act_only_on_foot() {
        for (m, bit) in [(MouseButton::Left, b::ATTACK), (MouseButton::Right, b::SPECIAL)] {
            let (mut app, _) = plugged();
            // Not through the messages: those need a window.
            app.add_systems(
                PreUpdate,
                (move |mut b: ResMut<ButtonInput<MouseButton>>| b.press(m)).after(bevy::input::InputSystems),
            );
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().buttons, 0);
            app.world_mut().resource_mut::<Eye>().walk = true;
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().buttons, 0, "held since the menu");
            app.world_mut().resource_mut::<ButtonInput<MouseButton>>().release(m);
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().buttons, bit, "{m:?}");
            app.world_mut().resource_mut::<Controls>().let_go();
            app.update();
            assert_eq!(app.world_mut().resource_mut::<Controls>().take().buttons, 0);
        }
    }
}
