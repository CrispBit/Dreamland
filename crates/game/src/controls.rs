//! Keyboard and controller to one [`Input`] per tick.
//!
//! A keyboard has eight directions, all the way or not at all. The rest comes from the mouse, which says
//! where things go ([`aimed`]), or for the keyboard alone from veering ([`veer`]). Either way the keys
//! turn with the fight, so that one always points straight at the opponent ([`target`]).

use crate::Match;
use crate::binds::{Act, Binds, Press};
use crate::camera::Eye;
use bevy::input::gamepad::{AxisSettings, GamepadSettings};
use bevy::input::mouse::AccumulatedMouseMotion;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use dreamland_fight::fighter::flat;
use dreamland_fight::{Action, Fighter, Input, Move, button as b};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

pub fn plugin(app: &mut App) {
    app.init_resource::<Controls>().add_systems(Update, (plug, read).chain());
}

#[derive(Resource, Default)]
pub struct Controls {
    stick: Vec2,
    cstick: Vec2,
    held: u8,
    /// Presses since the last tick, so a very quick tap is never lost.
    tapped: u8,
    /// The same for the right stick.
    flicked: Option<Vec2>,
    /// The actions held now, and the stick as it is on the screen.
    pub acts: Held,
    pub screen: Vec2,
    /// Where the mouse points from the fighter, on the screen, if it is in use.
    pub aim: Option<Vec2>,
}

impl Controls {
    /// What the next tick will see, without using it up.
    pub fn peek(&self) -> Input {
        Input::new(self.stick, self.cstick, self.held | self.tapped)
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

    pub fn take(&mut self) -> Input {
        let buttons = self.held | std::mem::take(&mut self.tapped);
        let flicked = self.flicked.take().filter(|_| self.cstick.length() < 0.6);
        Input::new(self.stick, flicked.unwrap_or(self.cstick), buttons)
    }
}

const BUTTONS: [(Act, u8); 8] = [
    (Act::Attack, b::ATTACK),
    (Act::Upward, b::ATTACK),
    (Act::Special, b::SPECIAL),
    (Act::Jump, b::JUMP),
    (Act::Shield, b::SHIELD),
    (Act::Grab, b::GRAB),
    (Act::Drop, b::DOWN),
    (Act::Smash, b::AIM),
];

/// What goes where the mouse points.
const AIMED: [Act; 4] = [Act::Attack, Act::Special, Act::Grab, Act::Smash];
/// How far the stick goes for it. All the way out of nowhere would be a dash or a smash.
const POINT: f32 = 0.78;
/// Seconds after a press that it still counts, as long as the fight remembers one.
const RECENT: f32 = 0.1;

/// The stick with the mouse to aim it. The keys say whether there is a direction at all, so a jab stays
/// a jab, and the mouse says which. A smash always has one. `now` is just after a press, and `steer`
/// for as long as what was started can be turned.
fn aimed(held: Held, stick: Vec2, aim: Option<Vec2>, now: bool, steer: bool) -> Vec2 {
    match aim {
        Some(a) if held.has(Act::Smash) => a * POINT,
        Some(a) if steer => a * stick.length(),
        Some(a) if now => a * stick.length().min(POINT),
        _ => stick,
    }
}

/// The rise is bent by the stick on its way up, and a hold waits for the way to throw.
pub fn steers(f: &Fighter) -> bool {
    matches!(f.action, Action::Attack { m: Move::Rise, .. } | Action::Holding { .. })
}

/// How far a walk is from a run.
const WALK: f32 = 0.6;

/// How far a veer turns the way you go. Half of what is between two directions, so with it there are
/// sixteen, all as far apart.
const VEER: f32 = PI / 8.0;

/// The stick the direction keys mean, `keys` being -1 to 1 each way. A veer turns it to its own left or
/// right, whichever way it goes, and never slows it down.
fn veer(keys: Vec2, left: bool, right: bool) -> Vec2 {
    Vec2::from_angle((left as i8 - right as i8) as f32 * VEER).rotate(keys.normalize_or_zero())
}

/// How far to turn the direction keys so that one of them points straight at the opponent, who is `to`
/// from here on the screen. The camera leaves them up to 22 degrees off, and a stick simply points
/// there. Bots held to what keys can do lose much more often without this, and no more often with it.
/// Halfway between two keys neither is the one, so there it lets go.
fn target(to: Vec2) -> f32 {
    const SURE: f32 = 0.5;
    let off = to.to_angle();
    let off = off - (off / FRAC_PI_2).round() * FRAC_PI_2;
    off * ((FRAC_PI_4 - off.abs()) / (FRAC_PI_4 - SURE)).clamp(0.0, 1.0)
}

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

    pub fn without(self, a: Act) -> Self {
        Self(self.0 & !(1 << a as u32))
    }

    pub fn and(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn of(all: &[Act]) -> Self {
        all.iter().fold(Self::default(), |h, a| h.with(*a))
    }

    fn buttons(self) -> u8 {
        BUTTONS.iter().filter(|(a, _)| self.has(*a)).fold(0, |all, (_, bit)| all | bit)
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
        let mut cstick = Vec2::new(axis(Act::SmashLeft, Act::SmashRight), axis(Act::SmashDown, Act::SmashUp));
        let mut stick = veer(way, self.has(Act::VeerLeft), self.has(Act::VeerRight));
        if self.has(Act::Walk) {
            stick *= WALK;
        }
        if self.has(Act::Smash) {
            cstick = Vec2::X;
        }
        // The up tilt: attack with the right stick held only part way.
        if self.has(Act::Upward) {
            cstick = Vec2::new(0.0, 0.5);
        }
        (stick, cstick)
    }

    /// What the fight would see, and the stick before the camera turned it.
    pub fn input(self, forward: Vec2, past: &mut Past, aim: Option<Vec2>, steer: bool) -> (Input, Vec2) {
        let (stick, cstick) = self.sticks(past);
        let stick = aimed(self, stick, aim, AIMED.iter().any(|a| self.has(*a)), steer);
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

/// The way from the fighter to the mouse on the screen, as if seen from straight above, so that pointing
/// at somebody's feet points at them.
fn pointing(window: &Window, cam: &Camera, at: &GlobalTransform, f: &Fighter) -> Option<Vec2> {
    let size = window.size();
    let mouse = window.cursor_position()? / size * Vec2::new(2.0, -2.0) + Vec2::new(-1.0, 1.0);
    let feet = cam.world_to_ndc(at, f.pos)?.truncate();
    let mut d = (mouse - feet) * Vec2::new(size.x / size.y, 1.0);
    // The lower the camera, the flatter the ground looks.
    d.y /= (-at.forward().y).clamp(0.3, 1.0);
    (d.length() > 0.04).then(|| d.normalize())
}

#[allow(clippy::too_many_arguments)]
fn read(
    mut c: ResMut<Controls>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    moved: Res<AccumulatedMouseMotion>,
    window: Query<&Window, With<PrimaryWindow>>,
    cam: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    m: Option<Res<Match>>,
    time: Res<Time<Real>>,
    pads: Query<&Gamepad>,
    binds: Res<Binds>,
    eye: Res<Eye>,
    mut past: Local<Past>,
    // Whether the hand is on the mouse, and when it was last used for something.
    mut hand: Local<(bool, f32)>,
    mut turn: Local<f32>,
) {
    let now = time.elapsed_secs();
    hand.0 |= moved.delta.length() > 2.0 || mouse.get_just_pressed().next().is_some();
    let (mut held, mut new) = (Held::default(), Held::default());
    for a in Act::ALL {
        for p in binds.all(a) {
            let (on, fresh) = match p {
                Press::Key(k) => (keys.pressed(k), keys.just_pressed(k)),
                Press::Mouse(m) => (mouse.pressed(m), mouse.just_pressed(m)),
                Press::Pad(g) => (pads.iter().any(|p| p.pressed(g)), pads.iter().any(|p| p.just_pressed(g))),
            };
            if on {
                held = held.with(a);
            }
            if fresh {
                new = new.with(a);
                // Attacking with a key when it could be the mouse: no hand on it, so it points nowhere.
                if matches!(a, Act::Attack | Act::Special) && !matches!(p, Press::Mouse(_)) {
                    hand.0 = false;
                }
                if AIMED.contains(&a) {
                    hand.1 = now;
                }
            }
        }
    }
    let me = m.as_ref().and_then(|m| m.human().map(|i| &m.fight.fighters[i]));
    let aim = me
        .filter(|_| hand.0 && !binds.alone)
        .and_then(|f| pointing(window.single().ok()?, cam.iter().next()?.0, cam.iter().next()?.1, f));
    let (mut stick, mut cstick) = held.sticks(&mut past);
    match m.as_ref().filter(|m| !m.hold && me.is_some()) {
        Some(m) => {
            let [a, c] = &m.fight.fighters;
            let to = flat(c.pos - a.pos);
            // Right on top of each other it could be anywhere, so it stays as it was.
            if to.length() > 1.2 && [a, c].iter().all(|f| f.action != Action::Out) {
                *turn = target(seen(to, eye.forward));
            }
        }
        None => *turn = 0.0,
    }
    stick = Vec2::from_angle(*turn).rotate(stick);
    // While being hit it is the keys that count, unless a button of the mouse says otherwise.
    let holds = AIMED.iter().any(|a| binds.mouse(*a).iter().any(|m| mouse.pressed(*m)));
    let steer = me.is_some_and(|f| steers(f) || holds && matches!(f.action, Action::Hurt { .. }));
    stick = aimed(held.and(new), stick, aim, now - hand.1 < RECENT, steer);
    for pad in &pads {
        let (mut left, mut right) = (tilt(pad.left_stick()), tilt(pad.right_stick()));
        if binds.swap {
            std::mem::swap(&mut left, &mut right);
        }
        if left.length() > stick.length() {
            stick = left;
        }
        if right.length() > cstick.length() {
            cstick = right;
        }
    }
    c.acts = held;
    c.screen = stick;
    c.stick = turned(stick, eye.forward);
    let cstick = cstick.clamp_length_max(1.0);
    if cstick.length() > 0.6 && c.cstick.length() < 0.6 {
        c.flicked = Some(cstick);
    }
    c.cstick = cstick;
    c.aim = aim;
    c.held = held.buttons();
    c.tapped |= new.buttons();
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
        binds.give(Act::Up, Press::Pad(GamepadButton::DPadUp));
        binds.swap = true;
        assert_eq!(hold(&mut app, &[KeyCode::KeyJ]).buttons, b::JUMP);
        button(&mut app, pad, GamepadButton::DPadUp, 1.0);
        assert!((hold(&mut app, &[]).stick().length() - 1.0).abs() < 0.01);
        button(&mut app, pad, GamepadButton::DPadUp, 0.0);
        axis(&mut app, pad, GamepadAxis::RightStickX, 1.0);
        let i = hold(&mut app, &[]);
        assert_eq!((i.stick().length() > 0.98, i.cstick()), (true, Vec2::ZERO));
    }

    /// The same with the keyboard that has the modifiers.
    fn alone() -> App {
        let (mut app, _) = plugged();
        app.world_mut().resource_mut::<Binds>().alone = true;
        app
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
    fn veering_makes_sixteen_even_ways_all_at_a_run() {
        use KeyCode::*;
        let mut app = alone();
        app.world_mut().resource_mut::<Eye>().forward = Vec2::NEG_Y;
        let (up, down, left, right) = (KeyW, KeyS, KeyA, KeyD);
        let mut found = vec![];
        for way in [
            vec![right],
            vec![right, up],
            vec![up],
            vec![up, left],
            vec![left],
            vec![left, down],
            vec![down],
            vec![down, right],
        ] {
            let mut of = |more: &[KeyCode]| {
                hold(&mut app, &[]);
                let s = hold(&mut app, &[&way[..], more].concat()).stick();
                assert!(s.length() > 0.98, "{way:?} {more:?}");
                Vec2::new(s.x, -s.y)
            };
            let (plain, l, r) = (of(&[]), of(&[KeyC]), of(&[KeyV]));
            // Always to the same side, whichever way that is.
            assert!((plain.angle_to(l).to_degrees() - 22.5).abs() < 0.6, "{way:?}");
            assert!((plain.angle_to(r).to_degrees() + 22.5).abs() < 0.6, "{way:?}");
            assert_eq!(of(&[KeyC, KeyV]), plain);
            found.extend([plain, l].map(|v| v.to_angle().to_degrees().rem_euclid(360.0).round() % 360.0));
        }
        found.sort_by(f32::total_cmp);
        assert_eq!(found.len(), 16);
        assert!(found.windows(2).all(|w| (w[1] - w[0] - 22.5).abs() < 1.1), "{found:?}");
    }

    #[test]
    fn a_walk_is_a_walk_any_way_and_with_a_veer() {
        use KeyCode::*;
        let mut app = alone();
        for keys in [vec![KeyD], vec![KeyD, KeyS], vec![KeyD, KeyC]] {
            let i = hold(&mut app, &[&keys[..], &[ShiftLeft]].concat());
            assert!((i.stick().length() - WALK).abs() < 0.01, "{keys:?} {}", i.stick());
        }
        // And a smash is a smash.
        assert_eq!(hold(&mut app, &[KeyD, KeyC, KeyK]).cstick(), Vec2::Y);
    }

    #[test]
    fn one_key_points_straight_at_them() {
        for deg in 0..360 {
            let way = Vec2::from_angle((deg as f32).to_radians());
            let off = (deg as f32 + 45.0) % 90.0 - 45.0;
            let miss = (0..4)
                .map(|k| Vec2::from_angle(target(way) + k as f32 * FRAC_PI_2).angle_to(way).abs())
                .fold(9.0, f32::min);
            assert!(off.abs() > 28.0 || miss < 1e-3, "{deg}: {miss}");
            // It never jumps as they go round each other.
            let next = Vec2::from_angle((deg as f32 + 1.0).to_radians());
            assert!((target(next) - target(way)).abs() < 0.05, "{deg}");
        }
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
    fn the_mouse_aims_what_the_keys_ask_for() {
        let (right, up) = (Vec2::X, Some(Vec2::from_angle(1.0)));
        let of = |acts: &[Act], stick: Vec2, now: bool, steer: bool| aimed(Held::of(acts), stick, up, now, steer);
        // Walking about has nothing to do with the mouse, and a jab stays a jab.
        assert_eq!(of(&[Act::Right], right, false, false), right);
        assert_eq!(of(&[Act::Attack], Vec2::ZERO, true, false), Vec2::ZERO);
        // Aimed, but short of what would be a dash or a smash.
        let s = of(&[Act::Right, Act::Special], right, true, false);
        assert!(
            s.angle_to(Vec2::from_angle(1.0)).abs() < 1e-3 && (0.6..0.8).contains(&s.length()),
            "{s}"
        );
        // A smash always has a way to go, and a rise is steered all the way.
        assert!(of(&[Act::Smash], Vec2::ZERO, true, false).length() > 0.6);
        assert!((of(&[Act::Right], right, false, true).length() - 1.0).abs() < 1e-3);
        assert_eq!(aimed(Held::of(&[Act::Special]), right, None, true, true), right);
    }

    /// Every button of the mouse does what it says.
    #[test]
    fn the_mouse_is_heard() {
        for (m, bit) in [
            (MouseButton::Left, b::ATTACK),
            (MouseButton::Right, b::SPECIAL),
            (MouseButton::Middle, b::AIM),
            (MouseButton::Back, b::SHIELD),
            (MouseButton::Forward, b::GRAB),
        ] {
            let (mut app, _) = plugged();
            // Not through the messages: those need a window.
            app.add_systems(
                PreUpdate,
                (move |mut b: ResMut<ButtonInput<MouseButton>>| b.press(m)).after(bevy::input::InputSystems),
            );
            app.update();
            let i = app.world_mut().resource_mut::<Controls>().take();
            assert_eq!(i.buttons, bit, "{m:?}");
            assert_eq!(i.cstick() == Vec2::X, m == MouseButton::Middle);
        }
    }
}
