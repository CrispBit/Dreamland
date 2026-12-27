//! Behind the player and always turned to the opponent. With nobody playing it watches from the side.

use crate::{Happened, Match, Screen, Setup, Tick, Undone, View};
use bevy::camera::Hdr;
use bevy::prelude::*;
use dreamland_engine::level::Level;
use dreamland_engine::level::walk::Walker;
use dreamland_engine::place::Places;
use dreamland_engine::view::{Target, finish};
use dreamland_fight::{Action, Arena, Event, Input};
use std::f32::consts::{PI, TAU};

pub fn plugin(app: &mut App) {
    app.init_resource::<Eye>()
        .add_systems(Startup, spawn)
        .add_systems(FixedUpdate, follow.in_set(Tick).after(crate::tick))
        .add_systems(Update, (idle.run_if(in_state(Screen::Menu)), place).chain());
}

#[derive(Resource)]
pub struct Eye {
    /// Level direction the camera looks in, (x, z).
    pub forward: Vec2,
    pub pos: Vec3,
    pub at: Vec3,
    last: (Vec3, Vec3),
    /// How hard, and along what.
    shake: (f32, Vec3),
    /// Leaning in on a hit: where, ticks left, how much.
    punch: (Vec3, f32, f32),
    fresh: bool,
    pub wide: bool,
    /// How much wider the lens is where there is no room to back away.
    zoom: f32,
    /// From the side: the middle of the picture, how far off, and how much from above.
    view: (Vec3, f32, f32),
    /// The story is moving the camera.
    pub hold: bool,
    /// On foot, where the mouse turns the view.
    pub walk: bool,
    /// Ticks left of coming over from another view without a cut.
    swing: u32,
    /// Where that began.
    from: (Vec3, Vec3),
    lens: f32,
}

impl Default for Eye {
    fn default() -> Self {
        let (pos, at) = (Vec3::new(0.0, 3.0, 12.0), Vec3::Y);
        Self {
            forward: Vec2::NEG_Y,
            pos,
            at,
            last: (pos, at),
            shake: (0.0, Vec3::Y),
            punch: default(),
            fresh: true,
            wide: false,
            zoom: 1.0,
            view: (at, 12.0, 0.17),
            hold: false,
            walk: false,
            swing: 0,
            from: (pos, at),
            lens: LENS,
        }
    }
}

impl Eye {
    /// Move toward a view: 1 jumps there.
    pub fn aim(&mut self, pos: Vec3, at: Vec3, k: f32) {
        self.wide = true;
        self.walk = false;
        let cut = std::mem::take(&mut self.fresh);
        let k = if cut { 1.0 } else { k };
        self.zoom_to(cut);
        self.last = (self.pos, self.at);
        if cut {
            self.swing = 0;
        } else if let Some(v) = self.between(pos, at) {
            (self.pos, self.at) = v;
            return;
        }
        self.pos = self.pos.lerp(pos, k);
        self.at = self.at.lerp(at, (k * 1.3).min(1.0));
        if k == 1.0 && (self.pos - self.last.0).length() > 1.0 {
            self.last = (self.pos, self.at);
        }
    }

    /// The next view is a new shot, not a pan.
    pub fn cut(&mut self) {
        self.fresh = true;
    }

    /// The heading from the camera to a point, as the walking camera counts it.
    pub fn forward_to(&self, p: Vec3) -> f32 {
        let d = p - self.pos;
        d.x.atan2(-d.z)
    }

    fn jolt(&mut self, size: f32, along: Vec3) {
        if size > self.shake.0 {
            self.shake = (size, along.normalize_or(Vec3::Y));
        }
    }

    /// Come over to the next view in one move.
    pub fn swing(&mut self) {
        self.swing = SWING;
        self.from = (self.pos, self.at);
    }

    /// While it comes over: the place on the way to that view. It goes round what it looks at, as straight
    /// across would lose the fighters on the way.
    fn between(&mut self, pos: Vec3, at: Vec3) -> Option<(Vec3, Vec3)> {
        self.swing = self.swing.checked_sub(1)?;
        let k = smooth(1.0 - self.swing as f32 / SWING as f32);
        let (a, b) = (self.from.0 - self.from.1, pos - at);
        let (from, to) = (a.xz().normalize_or(b.xz()), b.xz().normalize_or(a.xz()));
        let way = Vec2::from_angle(from.angle_to(to) * k).rotate(from);
        let mix = |a: f32, b: f32| a + (b - a) * k;
        let (out, up) = (mix(a.xz().length(), b.xz().length()), mix(a.y, b.y));
        let at = self.from.1.lerp(at, k);
        Some((at + Vec3::new(way.x * out, up, way.y * out), at))
    }

    fn zoom_to(&mut self, cut: bool) {
        let to = self.wanted();
        self.lens += (to - self.lens) * if cut || self.swing == 0 { 1.0 } else { 0.08 };
    }

    /// The world was moved under it.
    pub fn shift(&mut self, by: Vec3) {
        for p in [
            &mut self.pos,
            &mut self.at,
            &mut self.last.0,
            &mut self.last.1,
            &mut self.from.0,
            &mut self.from.1,
        ] {
            *p += by;
        }
    }

    /// Stop dead while paused.
    pub fn still(&mut self) {
        self.walk = false;
        self.last = (self.pos, self.at);
    }

    /// The story and the walk use a wider view than the fight.
    fn wanted(&self) -> f32 {
        if self.wide {
            0.85
        } else {
            2.0 * ((LENS * 0.5).tan() * self.zoom).atan()
        }
    }

    pub fn look(&mut self, pos: Vec3, at: Vec3) {
        self.wide = true;
        self.walk = false;
        (self.pos, self.at, self.last) = (pos, at, (pos, at));
        self.zoom_to(true);
    }
}

fn spawn(mut commands: Commands, target: Option<Res<Target>>) {
    let mut e = commands.spawn((
        Camera3d::default(),
        Hdr,
        finish(),
        Projection::Perspective(PerspectiveProjection { fov: LENS, ..default() }),
        Transform::default(),
        IsDefaultUiCamera,
    ));
    if dreamland_engine::WEBGL {
        // It has room for only so many lamps in so many parts of the picture, and ours are few.
        e.insert(bevy::light::cluster::ClusterConfig::Single);
    }
    if let Some(t) = target {
        e.insert(bevy::camera::RenderTarget::Image(t.0.clone().into()));
    }
}

/// How the screen is filled: narrow, like a long lens, so depth does not distort the fighters.
const LENS: f32 = 0.62;
/// Ticks from one kind of view to the other.
const SWING: u32 = 60;

fn smooth(k: f32) -> f32 {
    k * k * (3.0 - 2.0 * k)
}
const WIDE: f32 = 16.0 / 9.0;
/// Share of the picture, from the bottom, that the fighters stay out of.
const PANELS: f32 = 0.2;

fn follow(
    m: Res<Match>,
    lesson: Option<Res<crate::training::Training>>,
    setup: Res<Setup>,
    places: Res<Places>,
    mut eye: ResMut<Eye>,
    mut happened: MessageReader<Happened>,
    mut undone: MessageReader<Undone>,
) {
    if eye.hold {
        happened.clear();
        return;
    }
    if undone
        .read()
        .any(|Undone(e)| matches!(e, Event::Hit { .. } | Event::ShieldBreak { .. }))
    {
        (eye.shake.0, eye.punch.1) = (0.0, 0.0);
    }
    (eye.wide, eye.walk) = (false, false);
    let f = &m.fight.fighters;
    let me = m.human().unwrap_or(0);
    let (a, c) = (&f[me], &f[1 - me]);
    // Do not chase anyone into the blast zone.
    let seen = |p: Vec3| {
        let flat = Vec2::new(p.x, p.z).clamp_length_max(a.arena.radius * 1.55);
        Vec3::new(flat.x, p.y.clamp(-5.5, 13.0), flat.y)
    };
    // The view trails its target by several frames, so aim where a fast mover is about to be.
    let soon = |f: &dreamland_fight::Fighter| {
        let v = if f.hitlag > 0 { Vec3::ZERO } else { f.vel + f.knock };
        seen(f.pos + (v * Vec3::new(3.0, 7.0, 3.0)).clamp_length_max(2.6))
    };
    // Whoever is out for good is nowhere: stay with the other.
    let pa = if matches!(a.action, Action::Out) { soon(c) } else { soon(a) };
    let behind = m.human().is_some() && m.seats.is_none() && setup.view == View::Behind && lesson.is_none();
    let pc = if matches!(c.action, Action::Out) { pa } else { soon(c) };
    let to = Vec2::new(pc.x - pa.x, pc.z - pa.z);
    let (pos, at) = if behind {
        over_shoulder(&mut eye, pa, pc, to)
    } else {
        across(&mut eye, &a.arena, [pa, pc], m.fight.line)
    };
    let mut pos = pos;
    let wanted = (pos - at).length();
    if a.arena.walled {
        // Not far out of the ring, and not into whatever stands round it.
        let flat = pos.xz().clamp_length_max(a.arena.radius + 3.5);
        pos = Vec3::new(flat.x, pos.y, flat.y);
        let from = Vec3::new(at.x, at.y.max(1.2), at.z);
        pos = from + (pos - from) * places.level().sight(from, pos, 0.35);
    }
    let zoom = (wanted / (pos - at).length().max(1.0)).clamp(1.0, 1.5);
    eye.zoom += (zoom - eye.zoom) * 0.12;
    for Happened(e) in happened.read() {
        match e {
            Event::Hit { knock, away, lag, at, .. } if *knock > 45.0 => {
                let power = ((knock - 45.0) / 130.0).clamp(0.0, 1.0);
                eye.jolt(0.05 + power * 0.3, *away);
                if power > 0.35 {
                    // Lean in on a heavy blow for as long as it freezes.
                    eye.punch = (*at, *lag as f32 + 5.0, power);
                }
            }
            Event::Ko { .. } => eye.jolt(0.55, Vec3::Y),
            Event::ShieldBreak { .. } => eye.jolt(0.3, Vec3::Y),
            _ => {}
        }
    }
    eye.shake.0 *= 0.87;
    let (mut pos, mut at) = (pos, at);
    let cut = std::mem::take(&mut eye.fresh);
    eye.zoom_to(cut);
    let mut k = match cut {
        true => 1.0,
        // The view from the side is smooth by itself.
        _ if !behind => 0.5,
        _ => 0.11,
    };
    if eye.punch.1 > 0.0 {
        eye.punch.1 -= 1.0;
        let (spot, _, power) = eye.punch;
        at = at.lerp(spot, 0.45 * power);
        pos = pos.lerp(at, 0.24 * power);
        k = 0.3;
    }
    // Quick to back away, slow to close in, so nobody leaves the picture.
    let near = |p: Vec3, q: Vec3| (p - q).length();
    if k < 0.2 && near(pos, at) > near(eye.pos, eye.at) + 0.5 {
        k = 0.2;
    }
    if cut {
        eye.swing = 0;
    } else if let Some(v) = eye.between(pos, at) {
        eye.last = (eye.pos, eye.at);
        (eye.pos, eye.at) = v;
        return;
    }
    eye.last = if k == 1.0 { (pos, at) } else { (eye.pos, eye.at) };
    eye.pos = eye.pos.lerp(pos, k);
    eye.at = eye.at.lerp(at, k);
}

/// From the side, wide enough for both, and always square to the line they fight on. So what goes along it
/// goes straight across the picture, and one step round the other turns the view with it.
fn across(eye: &mut Eye, arena: &Arena, p: [Vec3; 2], line: Vec2) -> (Vec3, Vec3) {
    eye.forward = dreamland_fight::world::up(line);
    let fwd = Vec3::new(eye.forward.x, 0.0, eye.forward.y);
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let mid = (p[0] + p[1]) * 0.5 + Vec3::Y * 1.0;
    let d = p[1] - p[0];
    let tan = (LENS * 0.5).tan();
    let (wide, high, deep) = (d.dot(right).abs() * 0.5 + 2.0, d.y.abs() * 0.5 + 1.75, d.dot(fwd).abs() * 0.5);
    // The bottom of the picture belongs to the damage panels.
    let fit = (wide / (tan * WIDE)).max(high / (tan * (1.0 - PANELS))) + deep;
    let (least, most) = if arena.walled { (8.2, 18.0) } else { (8.0, 36.0) };
    let far = fit.clamp(least, most);
    // Look down a little more when one stands behind the other, to tell them apart.
    let tilt = 0.17 + (deep / 9.0).min(0.16);
    // Drift with the action but keep some of the stage in view.
    let at = if !arena.walled { mid * Vec3::new(0.94, 1.0, 0.94) } else { mid };
    let at = at - Vec3::Y * (far * tan * PANELS * 0.75);
    // Each eases by itself. Easing the camera's place instead would cut the corner whenever it comes round.
    let v = &mut eye.view;
    let k = if eye.fresh || eye.swing > 0 { 1.0 } else { 0.13 };
    // Quick to back away, slow to close in, so nobody leaves the picture.
    let back = if eye.fresh || eye.swing > 0 || far <= v.1 { k } else { 0.22 };
    *v = (v.0.lerp(at, k), v.1 + (far - v.1) * back, v.2 + (tilt - v.2) * k);
    let (at, far, tilt) = *v;
    (at - fwd * far * tilt.cos() + Vec3::Y * far * tilt.sin(), at)
}

fn over_shoulder(eye: &mut Eye, pa: Vec3, pc: Vec3, to: Vec2) -> (Vec3, Vec3) {
    let gap = (pc - pa).length();
    // Turn slower when close, or jumping over someone would whip the view around.
    if to.length() > 0.3 {
        let rate = (to.length() * 0.035).clamp(0.015, 0.11);
        let angle = eye.forward.angle_to(to.normalize());
        eye.forward = Vec2::from_angle(angle * rate).rotate(eye.forward).normalize();
    }
    let fwd = Vec3::new(eye.forward.x, 0.0, eye.forward.y);
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let above = pc.y - pa.y;
    let back = 5.6 + gap * 0.3 + above.abs() * 0.7;
    let at = pa.lerp(pc, if above < 0.0 { 0.38 } else { 0.45 }) + right * 0.35 + Vec3::Y * 0.85;
    let pos = pa - fwd * back + right * (2.8 - gap * 0.2).max(1.3) + Vec3::Y * (2.2 + gap * 0.09 + (-above).max(0.0) * 0.3);
    (pos, at)
}

fn idle(time: Res<Time>, mut eye: ResMut<Eye>) {
    // Low and close, with the pair on the right of the picture and the sunset behind them.
    let t = time.elapsed_secs() * 0.25;
    eye.pos = Vec3::new(-0.7 + t.sin() * 0.22, 1.0 + (t * 0.7).sin() * 0.06, 4.6);
    eye.at = Vec3::new(-1.15 + t.sin() * 0.05, 1.12, 0.0);
    eye.last = (eye.pos, eye.at);
    eye.forward = Vec2::NEG_Y;
    eye.fresh = true;
    eye.hold = false;
    (eye.wide, eye.walk, eye.swing) = (true, false, 0);
    eye.zoom_to(true);
}

fn place(
    eye: Res<Eye>,
    between: Res<crate::pace::Between>,
    time: Res<Time>,
    mut cam: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    let k = between.0;
    let (pos, at) = (eye.last.0.lerp(eye.pos, k), eye.last.1.lerp(eye.at, k));
    let t = time.elapsed_secs() * 60.0;
    // Mostly along the blow, with a little of everything.
    let (size, along) = eye.shake;
    let jolt = (along * (t * 1.9).sin() + Vec3::new((t * 1.7).sin(), (t * 2.3).cos(), (t * 1.1).sin()) * 0.35) * size;
    *cam.0 = Transform::from_translation(pos + jolt).looking_at(at + jolt * 0.8, Vec3::Y);
    if let Projection::Perspective(p) = &mut *cam.1
        && p.fov != eye.lens
    {
        p.fov = eye.lens;
    }
}

/// On foot: behind you, turned by the right stick or the mouse, and never inside a wall.
#[derive(Default)]
pub struct Orbit {
    pub yaw: f32,
    pub pitch: f32,
    /// Something worth seeing, and how many frames are left to turn to it.
    pub show: (f32, u32),
    /// Which way it is coming round a corner.
    pub round: f32,
    /// Ticks left in which it stays the way the player turned it.
    pub kept: u32,
}

impl Orbit {
    /// The way the camera looks already.
    pub fn from(eye: &Eye) -> Self {
        Self::behind(eye.forward)
    }

    pub fn behind(facing: Vec2) -> Self {
        Self {
            yaw: heading(facing),
            pitch: 0.1,
            ..default()
        }
    }

    /// Turn to look that way, unless the player is looking round.
    pub fn show(&mut self, way: Vec2) {
        self.show = (heading(way), 80);
    }

    pub fn follow(&mut self, eye: &mut Eye, w: &Walker, level: &Level, input: Input, look: Vec2) {
        let c = input.cstick();
        self.yaw += c.x * 0.045 + look.x;
        self.pitch = (self.pitch - c.y * 0.03 + look.y).clamp(-0.35, 1.0);
        self.kept = if c != Vec2::ZERO || look != Vec2::ZERO {
            45
        } else {
            self.kept.saturating_sub(1)
        };
        let v = w.vel.xz();
        let ahead = Vec2::new(self.yaw.sin(), -self.yaw.cos());
        if self.kept > 0 {
            self.show.1 = 0;
        } else if self.show.1 > 0 {
            self.show.1 -= 1;
            let turn = (self.show.0 - self.yaw + PI).rem_euclid(TAU) - PI;
            self.yaw += (turn * 0.08).clamp(-0.045, 0.045);
        } else if v.length() > 1.0 {
            // Drift round behind you while you run, but not when you run at the camera.
            let turn = ahead.angle_to(v);
            if turn.abs() < 2.3 {
                self.yaw += turn * 0.012;
            }
        }
        let head = w.pos + Vec3::Y * 1.45;
        let back = |yaw: f32, pitch: f32| {
            let (sin, cos) = pitch.min(1.35).sin_cos();
            let want = head + Vec3::new(-yaw.sin() * cos, sin, yaw.cos() * cos) * 4.2;
            (level.sight(head, want, 0.3), want)
        };
        // Until then, look down over his head.
        let look = |yaw: f32| {
            let mut best = (0.0, head);
            for up in [0.0, 0.3, 0.6, 0.9] {
                let new = back(yaw, self.pitch + up);
                if new.0 > best.0 + 0.08 {
                    best = new;
                }
                if best.0 > 0.45 {
                    break;
                }
            }
            best
        };
        const ROOM: f32 = 0.62;
        let room = back(self.yaw, self.pitch + 0.2).0;
        // While he faces the other way, what is in front of him matters more.
        let toward = w.facing.dot(ahead) < 0.3;
        if room < ROOM && toward && self.kept == 0 {
            // Come round to where there is more, the same way as before if that will do.
            let worth = |off: f32| {
                let same = if off * self.round > 0.0 { 0.2 } else { 0.0 };
                back(self.yaw + off, self.pitch + 0.2).0 - off.abs() * 0.12 + same
            };
            let ways = [0.5, -0.5, 1.0, -1.0, 1.6, -1.6, 2.3, -2.3, 3.0, -3.0];
            let way = ways.into_iter().max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(0.0);
            if worth(way) > room + 0.1 {
                self.round = way.signum();
                self.yaw += self.round * (0.02 + 0.07 * (1.0 - room / ROOM));
            }
        } else {
            self.round = 0.0;
        }
        let best = look(self.yaw);
        let ahead = Vec2::new(self.yaw.sin(), -self.yaw.cos());
        let (k, want) = best;
        eye.forward = ahead;
        eye.aim(
            head + (want - head) * (k * 0.96),
            // Close up, a look past him would lose him.
            head + Vec3::new(ahead.x, 0.0, ahead.y) * 0.8 * k,
            0.22,
        );
        eye.walk = true;
    }
}

fn heading(way: Vec2) -> f32 {
    way.x.atan2(-way.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// From behind him to the side of the fight: both of them are in the picture all the way.
    #[test]
    fn the_swing_into_a_fight_keeps_them_in_the_picture() {
        let (you, foe) = (Vec3::new(0.0, 1.0, 4.0), Vec3::new(0.0, 1.0, -4.0));
        let mut eye = Eye::default();
        eye.aim(you + Vec3::new(0.0, 0.9, 4.2), you - Vec3::Z * 0.8, 1.0);
        eye.swing();
        for side in 0..SWING {
            let (pos, at) = eye.between(Vec3::new(-14.0, 2.6, 0.0), Vec3::new(0.0, 0.4, 0.0)).unwrap();
            let look = Transform::from_translation(pos).looking_at(at, Vec3::Y).to_matrix().inverse();
            let shown = |p: Vec3| {
                let p = look.transform_point3(p);
                p.z < -1.0 && (p.x / p.z).abs() < (LENS * 0.5).tan() * WIDE
            };
            assert!(shown(you), "{side}");
            assert!(shown(foe), "{side}");
        }
        assert_eq!(eye.between(Vec3::ONE, Vec3::ZERO), None);
    }
}
