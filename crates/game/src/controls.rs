//! Keyboard and controller to one [`Input`] per tick.
//!
//! A keyboard has eight directions, all the way or not at all. Two modifiers, MX and MY, give it the
//! rest, as on the box controllers people play Melee with. See [`angle`].

use crate::camera::Eye;
use bevy::input::gamepad::{AxisSettings, GamepadSettings};
use bevy::prelude::*;
use dreamland_fight::{Input, button as b};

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
        };
    }

    pub fn take(&mut self) -> Input {
        let buttons = self.held | std::mem::take(&mut self.tapped);
        Input::new(self.stick, self.cstick, buttons)
    }
}

const KEYS: [(KeyCode, u8); 8] = [
    (KeyCode::KeyJ, b::ATTACK),
    (KeyCode::KeyK, b::SPECIAL),
    (KeyCode::Space, b::JUMP),
    (KeyCode::KeyL, b::GRAB),
    (KeyCode::ShiftLeft, b::SHIELD),
    (KeyCode::KeyC, b::DOWN),
    (KeyCode::ControlLeft, b::DOWN),
    (KeyCode::KeyE, b::ATTACK),
];

const PAD: [(GamepadButton, u8); 9] = [
    (GamepadButton::South, b::ATTACK),
    (GamepadButton::East, b::SPECIAL),
    (GamepadButton::West, b::JUMP),
    (GamepadButton::North, b::JUMP),
    (GamepadButton::RightTrigger, b::GRAB),
    (GamepadButton::LeftTrigger, b::DOWN),
    (GamepadButton::LeftTrigger2, b::SHIELD),
    (GamepadButton::RightTrigger2, b::SHIELD),
    (GamepadButton::DPadDown, b::DOWN),
];

const MX: [KeyCode; 2] = [KeyCode::AltLeft, KeyCode::KeyX];
const MY: [KeyCode; 2] = [KeyCode::KeyV, KeyCode::KeyZ];

/// How far one direction goes with MX, with MY, and any direction with both.
const PART: (f32, f32, f32) = (0.66, 0.34, 0.5);

/// The stick a keyboard means. `keys` are the directions held, -1 to 1 each way, and `tune` the arrows.
///
/// With one direction a modifier holds back: MX most of the way, MY a third. With two it turns the
/// diagonal, at full strength: MX toward left and right, MY toward up and down. The arrows then
/// tune that, so there is an angle every 7.5 degrees all the way round. Returns whether they did.
fn angle(keys: Vec2, mx: bool, my: bool, tune: Vec2) -> (Vec2, bool) {
    let way = keys.normalize_or_zero();
    let diagonal = keys.x != 0.0 && keys.y != 0.0;
    match (mx, my) {
        (false, false) => (way, false),
        (true, true) => (way * PART.2, false),
        _ if !diagonal => (way * if mx { PART.0 } else { PART.1 }, false),
        _ => {
            // Down and left turn it nearer the modifier's own axis, up and right nearer the diagonal.
            let step: f32 = match (tune.x, tune.y) {
                (_, y) if y < 0.0 => -2.0,
                (x, _) if x < 0.0 => -1.0,
                (_, y) if y > 0.0 => 1.0,
                (x, _) if x > 0.0 => 2.0,
                _ => 0.0,
            };
            let off = (22.5 + 7.5 * step).to_radians();
            let (far, near) = (off.cos(), off.sin());
            let v = if mx { Vec2::new(far, near) } else { Vec2::new(near, far) };
            (v * keys.signum(), tune != Vec2::ZERO)
        }
    }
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

fn read(mut c: ResMut<Controls>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, eye: Res<Eye>, mut tuning: Local<bool>) {
    let axis = |neg: KeyCode, pos: KeyCode| keys.pressed(pos) as i8 as f32 - keys.pressed(neg) as i8 as f32;
    let way = Vec2::new(axis(KeyCode::KeyA, KeyCode::KeyD), axis(KeyCode::KeyS, KeyCode::KeyW));
    let mut cstick = Vec2::new(
        axis(KeyCode::ArrowLeft, KeyCode::ArrowRight),
        axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
    );
    let (mut stick, tuned) = angle(way, keys.any_pressed(MX), keys.any_pressed(MY), cstick);
    // Arrows that turned the stick are no attack, not even if they are let go last.
    *tuning = tuned || *tuning && cstick != Vec2::ZERO;
    if *tuning {
        cstick = Vec2::ZERO;
    }
    // E is the up tilt: attack with the right stick held only part way.
    if keys.pressed(KeyCode::KeyE) {
        cstick = Vec2::new(0.0, 0.5);
    }
    let (mut held, mut tapped) = (0, 0);
    for (k, bit) in KEYS {
        held |= if keys.pressed(k) { bit } else { 0 };
        tapped |= if keys.just_pressed(k) { bit } else { 0 };
    }
    for pad in &pads {
        let (left, right) = (tilt(pad.left_stick()), tilt(pad.right_stick()));
        if left.length() > stick.length() {
            stick = left;
        }
        if right.length() > cstick.length() {
            cstick = right;
        }
        for (k, bit) in PAD {
            held |= if pad.pressed(k) { bit } else { 0 };
            tapped |= if pad.just_pressed(k) { bit } else { 0 };
        }
    }
    // Up on the stick is away from the camera.
    let f = eye.forward;
    let right = Vec2::new(-f.y, f.x);
    c.stick = (right * stick.x + f * stick.y).clamp_length_max(1.0);
    c.cstick = cstick.clamp_length_max(1.0);
    c.held = held;
    c.tapped |= tapped;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::input::InputPlugin;
    use bevy::input::gamepad::*;

    /// A game with a controller in it, and nothing else.
    fn plugged() -> (App, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, plugin)).init_resource::<Eye>();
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
        for (g, bit) in PAD {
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
    fn the_modifiers_reach_every_angle() {
        use KeyCode::*;
        let (mut app, _) = plugged();
        app.world_mut().resource_mut::<Eye>().forward = Vec2::NEG_Y;
        let mut found = vec![];
        for way in [
            vec![KeyD],
            vec![KeyD, KeyW],
            vec![KeyW],
            vec![KeyW, KeyA],
            vec![KeyA],
            vec![KeyA, KeyS],
            vec![KeyS],
            vec![KeyS, KeyD],
        ] {
            for m in [None, Some(AltLeft), Some(KeyV)] {
                for t in [None, Some(ArrowUp), Some(ArrowDown), Some(ArrowLeft), Some(ArrowRight)] {
                    if t.is_some() && (m.is_none() || way.len() == 1) {
                        continue; // the arrows attack
                    }
                    hold(&mut app, &[]);
                    let i = hold(&mut app, &way.iter().copied().chain(m).chain(t).collect::<Vec<_>>());
                    assert_eq!(i.cstick(), Vec2::ZERO);
                    if m.is_none() || way.len() == 2 {
                        assert!(i.stick().length() > 0.98, "{way:?} {m:?} {t:?}");
                        found.push(i.stick().to_angle().to_degrees().rem_euclid(360.0));
                    }
                }
            }
        }
        found.sort_by(f32::total_cmp);
        assert_eq!(found.len(), 48);
        for (n, a) in found.iter().enumerate() {
            assert!((a - n as f32 * 7.5).abs() < 0.5, "{n}: {a}");
        }
    }

    #[test]
    fn the_modifiers_hold_back() {
        use KeyCode::*;
        let (mut app, _) = plugged();
        for (keys, far) in [
            (vec![KeyD, AltLeft], 0.66),
            (vec![KeyD, KeyV], 0.34),
            (vec![KeyD, KeyW, KeyX, KeyZ], 0.5),
        ] {
            let i = hold(&mut app, &keys);
            assert!((i.stick().length() - far).abs() < 0.01, "{keys:?} {}", i.stick());
        }
    }

    /// Letting go of the modifier before the arrow must not throw out a smash.
    #[test]
    fn an_arrow_that_tuned_the_angle_never_attacks() {
        use KeyCode::*;
        let (mut app, _) = plugged();
        hold(&mut app, &[KeyD, KeyW, AltLeft, ArrowUp]);
        assert_eq!(hold(&mut app, &[KeyD, KeyW, ArrowUp]).cstick(), Vec2::ZERO);
        hold(&mut app, &[KeyD, KeyW]);
        assert_eq!(hold(&mut app, &[KeyD, KeyW, ArrowUp]).cstick(), Vec2::Y);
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
}
