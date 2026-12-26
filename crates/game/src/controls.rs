//! Keyboard and controller to one [`Input`] per tick.

use crate::camera::Eye;
use bevy::prelude::*;
use dreamland_fight::{Input, button as b};

pub fn plugin(app: &mut App) {
    app.init_resource::<Controls>().add_systems(Update, read);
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

fn read(mut c: ResMut<Controls>, keys: Res<ButtonInput<KeyCode>>, pads: Query<&Gamepad>, eye: Res<Eye>) {
    let axis = |neg: KeyCode, pos: KeyCode| keys.pressed(pos) as i8 as f32 - keys.pressed(neg) as i8 as f32;
    let mut stick = Vec2::new(axis(KeyCode::KeyA, KeyCode::KeyD), axis(KeyCode::KeyS, KeyCode::KeyW));
    let mut cstick = Vec2::new(
        axis(KeyCode::ArrowLeft, KeyCode::ArrowRight),
        axis(KeyCode::ArrowDown, KeyCode::ArrowUp),
    );
    // E is the up tilt: attack with the right stick held only part way.
    if keys.pressed(KeyCode::KeyE) {
        cstick = Vec2::new(0.0, 0.5);
    }
    if keys.pressed(KeyCode::AltLeft) {
        stick *= 0.5; // walk
    }
    let (mut held, mut tapped) = (0, 0);
    for (k, bit) in KEYS {
        held |= if keys.pressed(k) { bit } else { 0 };
        tapped |= if keys.just_pressed(k) { bit } else { 0 };
    }
    for pad in &pads {
        if pad.left_stick().length() > stick.length() {
            stick = pad.left_stick();
        }
        if pad.right_stick().length() > cstick.length() {
            cstick = pad.right_stick();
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
}
