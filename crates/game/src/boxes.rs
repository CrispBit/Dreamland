//! Shows what the fight sees: hurtboxes in yellow, hitboxes in red with where they came from in
//! orange, grabs in purple, and in green the diamond that meets the stage and the edges that can be
//! hung from. F3, or `--boxes`.

use crate::Match;
use bevy::prelude::*;
use dreamland_fight::World as Fight;
use dreamland_fight::shape::Solid;

#[derive(Resource)]
struct Show(bool);

pub fn plugin(app: &mut App) {
    app.insert_resource(Show(std::env::args().any(|a| a == "--boxes")))
        .add_systems(Startup, |mut store: ResMut<GizmoConfigStore>| {
            let (config, _) = store.config_mut::<DefaultGizmoConfigGroup>();
            config.depth_bias = -1.0;
            config.line.width = 2.0;
        })
        .add_systems(Update, (toggle, draw).chain().run_if(resource_exists::<Match>));
}

fn toggle(keys: Option<Res<ButtonInput<KeyCode>>>, mut show: ResMut<Show>) {
    if keys.is_some_and(|k| k.just_pressed(KeyCode::F3)) {
        show.0 = !show.0;
    }
}

fn draw(show: Res<Show>, m: Res<Match>, mut g: Gizmos) {
    if !show.0 {
        return;
    }
    let (hurt, safe) = (Color::srgb(1.0, 0.9, 0.2), Color::srgb(0.3, 0.7, 1.0));
    let green = Color::srgb(0.2, 1.0, 0.4);
    let ring = |g: &mut Gizmos, c: Vec3, r: f32, n: u32| {
        let at = |i: u32| c + r * (Quat::from_rotation_y(i as f32 / n as f32 * std::f32::consts::TAU) * Vec3::X);
        g.linestrip((0..=n).map(at), green);
    };
    for d in m.fight.fighters[0].arena.ledges() {
        ring(&mut g, d.at + Vec3::Y * 0.02, d.radius, 64);
    }
    for f in m.fight.fighters.iter().filter(|f| f.alive()) {
        let e = f.ecb;
        let up = |y: f32| f.pos + Vec3::Y * y;
        let middle = up((e.low + e.high) / 2.0);
        ring(&mut g, middle, e.wide, 20);
        for side in [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z] {
            g.linestrip([up(e.low), middle + side * e.wide, up(e.high)], green);
        }
    }
    for f in m.fight.fighters.iter().filter(|f| f.alive()) {
        for h in f.body.hurtboxes(f.kind, f.pos) {
            outline(&mut g, &h, if f.intangible() { safe } else { hurt });
        }
        for l in Fight::live_hits(f) {
            let r = l.hit.radius;
            if l.was != l.now {
                outline(&mut g, &Solid::round(l.was[0], l.was[1], r), Color::srgba(1.0, 0.5, 0.1, 0.5));
            }
            outline(&mut g, &Solid::round(l.now[0], l.now[1], r), Color::srgb(1.0, 0.1, 0.1));
        }
        if let Some([a, b]) = Fight::live_grab(f) {
            outline(
                &mut g,
                &Solid::round(a, b, dreamland_fight::data::GRAB_RADIUS),
                Color::srgb(0.8, 0.2, 1.0),
            );
        }
    }
    for p in &m.fight.bolts {
        let [a, b] = p.ends();
        outline(&mut g, &Solid::round(a, b, p.radius()), Color::srgb(1.0, 0.1, 0.1));
    }
}

/// Rings and lengthwise lines on the surface.
fn outline(g: &mut Gizmos, s: &Solid, color: Color) {
    use std::f32::consts::{PI, TAU};
    // In the space where the round part is a ball, everything is simple.
    let shape = s.axes * Mat3::from_diagonal(s.half);
    let along = (shape.inverse() * (s.b - s.a)).normalize_or(Vec3::Y);
    let (u, v) = along.any_orthonormal_pair();
    let on = |c: Vec3, d: Vec3| c + shape * d;
    for c in [s.a, s.b] {
        g.linestrip(
            (0..=20).map(|i| {
                let a = i as f32 / 20.0 * TAU;
                on(c, u * a.cos() + v * a.sin())
            }),
            color,
        );
    }
    for side in [u, v] {
        let arc = |c: Vec3, up: f32| {
            (0..=10).map(move |i| on(c, side * (i as f32 / 10.0 * PI).cos() + along * up * (i as f32 / 10.0 * PI).sin()))
        };
        g.linestrip(arc(s.b, 1.0), color);
        g.linestrip(arc(s.a, -1.0), color);
        for k in [side, -side] {
            g.line(on(s.a, k), on(s.b, k), color);
        }
    }
}
