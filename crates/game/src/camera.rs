//! From the side in a fight, and behind the player on foot.

use crate::{Happened, Match, Screen, Tick, Undone};
use bevy::camera::Hdr;
use bevy::prelude::*;
use dreamland_engine::level::Level;
use dreamland_engine::level::walk::Walker;
use dreamland_engine::place::Places;
use dreamland_engine::quality::Focus;
use dreamland_engine::view::{Target, finish};
use dreamland_fight::{Action, Arena, Event, Input, World};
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
    /// How much of that there is to see.
    pub steady: f32,
    fresh: bool,
    pub wide: bool,
    /// How much wider the lens is where there is no room to back away.
    zoom: f32,
    /// From the side: the middle of the picture, how far off, and how fast both are changing.
    view: (Vec3, f32),
    /// Where it is content to be. It only moves on when the fighters leave the middle of the picture.
    rest: (Vec3, f32),
    drift: (Vec3, f32),
    /// How much of the way out there is before something is in the way.
    clear: f32,
    /// Metres to what is in focus, if anything is out of it.
    sharp: Option<f32>,
    /// The story is moving the camera.
    pub hold: bool,
    /// On foot, where the mouse turns the view.
    pub walk: bool,
    /// Ticks left of coming over from another view without a cut.
    swing: u32,
    /// Where that began, and through what lens.
    from: (Vec3, Vec3),
    from_lens: f32,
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
            steady: 1.0,
            rest: (at, 12.0),
            fresh: true,
            wide: false,
            zoom: 1.0,
            sharp: None,
            view: (at, 12.0),
            drift: (Vec3::ZERO, 0.0),
            clear: 1.0,
            hold: false,
            walk: false,
            swing: 0,
            from: (pos, at),
            from_lens: LENS,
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

    /// A shot of the story: what it is of is sharp, and what is behind that is not.
    pub fn film(&mut self, pos: Vec3, at: Vec3) {
        self.aim(pos, at, 1.0);
        self.sharp = Some(self.pos.distance(self.at));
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
        self.from_lens = self.lens;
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
        // Every view comes through here, and only `film` picks something.
        self.sharp = None;
        let to = self.wanted();
        self.lens = match self.swing {
            _ if cut => to,
            0 => self.lens + (to - self.lens) * 0.07,
            // Together with the rest of the move.
            n => self.from_lens + (to - self.from_lens) * smooth(1.0 - (n - 1) as f32 / SWING as f32),
        };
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
        // Shadows go by it even when it draws into a picture of its own.
        bevy::camera::ShadowLodOrigin,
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
const SWING: u32 = 96;

fn smooth(k: f32) -> f32 {
    k * k * k * (k * (k * 6.0 - 15.0) + 10.0)
}

/// Pull `x` toward `to` like a spring that never swings past it: it starts gently and arrives gently.
/// `speed` is how stiff it is, and `v` what it is doing already.
fn spring<T>(x: &mut T, v: &mut T, to: T, speed: f32)
where
    T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>,
{
    let dt = 1.0 / 60.0;
    let (off, fade) = (*x - to, (-speed * dt).exp());
    let push = (*v + off * speed) * dt;
    *v = (*v - push * speed) * fade;
    *x = to + (off + push) * fade;
}
const WIDE: f32 = 16.0 / 9.0;
/// How much from above.
const TILT: f32 = 0.05;
/// Metres beside each of them.
const ROOM: f32 = 2.3;
/// How far the picture has to go under their feet, and over them to have room above their heads.
const FOOT: f32 = 0.3;
const HEAD: f32 = 2.4;
/// Share of the picture, from the bottom, that the fighters stay out of.
const PANELS: f32 = 0.2;

fn follow(
    m: Res<Match>,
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
        eye.shake.0 = 0.0;
    }
    (eye.wide, eye.walk) = (false, false);
    let me = m.human().unwrap_or(0);
    let a = &m.fight.fighters[me];
    let (pos, at) = watch(&mut eye, &m.fight, me);
    let mut pos = pos;
    let wanted = (pos - at).length();
    if a.arena.walled {
        // Not far out of the ring, and not into whatever stands round it.
        let flat = pos.xz().clamp_length_max(a.arena.radius + 3.5);
        pos = Vec3::new(flat.x, pos.y, flat.y);
        let from = Vec3::new(at.x, at.y.max(1.2), at.z);
        let clear = places.level().sight(from, pos, 0.35);
        // Out of the way of a tree in good time, and back without a hurry.
        let k = if eye.fresh {
            1.0
        } else if clear < eye.clear {
            0.2
        } else {
            0.04
        };
        eye.clear += (clear - eye.clear) * k;
        pos = from + (pos - from) * eye.clear;
    }
    let zoom = (wanted / (pos - at).length().max(1.0)).clamp(1.0, 1.5);
    eye.zoom += (zoom - eye.zoom) * 0.06;
    for Happened(e) in happened.read() {
        match e {
            Event::Hit { knock, away, .. } if *knock > 45.0 => {
                let power = ((knock - 45.0) / 130.0).clamp(0.0, 1.0);
                // Only up and across: toward the viewer it would be a zoom.
                let deep = Vec3::new(eye.forward.x, 0.0, eye.forward.y);
                eye.jolt(0.02 + power * 0.12, *away - deep * away.dot(deep));
            }
            Event::Ko { .. } => eye.jolt(0.2, Vec3::Y),
            Event::ShieldBreak { .. } => eye.jolt(0.12, Vec3::Y),
            _ => {}
        }
    }
    eye.shake.0 *= 0.84;
    let cut = std::mem::take(&mut eye.fresh);
    eye.zoom_to(cut);
    if cut {
        eye.swing = 0;
    } else if let Some(v) = eye.between(pos, at) {
        eye.last = (eye.pos, eye.at);
        (eye.pos, eye.at) = v;
        return;
    }
    // The view is smooth already.
    eye.last = if cut { (pos, at) } else { (eye.pos, eye.at) };
    (eye.pos, eye.at) = (pos, at);
}

/// Where the view of a fight is, from the side.
fn watch(eye: &mut Eye, w: &World, me: usize) -> (Vec3, Vec3) {
    let (a, c) = (&w.fighters[me], &w.fighters[1 - me]);
    // Do not chase anyone into the blast zone.
    let seen = |p: Vec3| {
        let flat = Vec2::new(p.x, p.z).clamp_length_max(a.arena.radius * 1.55);
        Vec3::new(flat.x, p.y.clamp(-5.5, 13.0), flat.y)
    };
    // Somebody sent flying is met where they will be. Nobody else is: a dash back would turn the view too.
    let soon = |f: &dreamland_fight::Fighter| {
        let flung = matches!(f.action, Action::Hurt { tumble: true, .. });
        seen(f.pos + if flung { f.knock * 14.0 } else { Vec3::ZERO })
    };
    // Whoever is out for good is nowhere: stay with the other.
    let pa = if matches!(a.action, Action::Out) { soon(c) } else { soon(a) };
    let pc = if matches!(c.action, Action::Out) { pa } else { soon(c) };
    // A jump is seen to its top from when it begins: backing away once they are up there is too late, and has to
    // be so quick that it shows.
    let top = [a, c].map(|f| {
        let up = if f.grounded || matches!(f.action, Action::Out) {
            0.0
        } else {
            f.vel.y.max(0.0)
        };
        seen(f.pos + Vec3::Y * up * up / (2.0 * f.stats().gravity)).y
    });
    across(eye, &a.arena, [pa, pc], top[0].max(top[1]), w.line)
}

/// From the side, wide enough for both, and always square to the line they fight on, so what goes along it
/// goes straight across the picture.
fn across(eye: &mut Eye, arena: &Arena, p: [Vec3; 2], top: f32, line: Vec2) -> (Vec3, Vec3) {
    eye.forward = dreamland_fight::world::up(line);
    let fwd = Vec3::new(eye.forward.x, 0.0, eye.forward.y);
    let right = Vec3::new(-fwd.z, 0.0, fwd.x);
    let tan = (LENS * 0.5).tan();
    // The bottom of the picture belongs to the damage panels. `half` is the rest of it, for each metre away.
    let half = tan * Vec2::new(WIDE, 1.0 - PANELS);
    // A box round both of them. The view stands on its lower edge: with the feet low in the picture there is less
    // floor in it, and a jump is only somebody moving up in it.
    let d = p[1] - p[0];
    let low = p[0].y.min(p[1].y);
    let size = Vec2::new(d.dot(right).abs() * 0.5 + ROOM, (d.y.abs()).max(top - low) + HEAD + FOOT);
    let foot = (p[0] + p[1]) * 0.5 - Vec3::Y * (d.y.abs() * 0.5 + FOOT);
    let (least, most) = if arena.walled { (8.5, 18.0) } else { (8.5, 36.0) };
    // As close as it can be with all of the box in the picture, if that is so far from where the view is.
    let fit = |off: Vec2| {
        let need = Vec2::new((size.x + off.x.abs()) / half.x, (size.y + off.y.max(0.0)) * 0.5 / half.y);
        need.max_element().clamp(least, most)
    };
    // Drift with the action but keep some of the stage in view.
    let foot = if !arena.walled { foot * Vec3::new(0.85, 1.0, 0.85) } else { foot };
    if eye.fresh || eye.swing > 0 {
        eye.rest = (foot, fit(Vec2::ZERO) * 1.05);
        eye.view = eye.rest;
        eye.drift = (Vec3::ZERO, 0.0);
    } else {
        let rest = &mut eye.rest;
        // What happens inside this much of the picture does not move it. It is what makes people sick:
        // a view that sways with every step.
        let loose = rest.1 * tan * Vec2::new(WIDE * 0.16, 0.7);
        let off = foot - rest.0;
        let past = |x: f32, from: f32, to: f32| x - x.clamp(from, to);
        rest.0 += right * past(off.dot(right), -loose.x, loose.x) + Vec3::Y * past(off.y, 0.0, loose.y);
        rest.0 += fwd * off.dot(fwd);
        // Being off the middle costs room at one side.
        let off = foot - rest.0;
        let far = fit(Vec2::new(off.dot(right), off.y));
        // Backing away is asked for at once. Closing in waits until there is a good deal too much room, and
        // then goes little by little, so people coming and going do not pump the view.
        let much = (far * 1.2).min(most);
        if rest.1 > much {
            rest.1 += (much - rest.1) * 1.5 / 60.0;
        }
        rest.1 = rest.1.max(far);
        // Up and down more softly, and up most of all: a jump is over before the view has gone with it.
        let (mut up, mut lift) = (eye.view.0.y, eye.drift.0.y);
        // While it is still backing away from a high jump it looks up a little too, and whoever is down there is
        // behind the panels for a moment rather than the other one out of the picture.
        let high = (size.y * 0.5 / half.y).min(most) - eye.view.1;
        let short = (high * half.y * 1.6).clamp(0.0, eye.view.1 * tan * PANELS * 1.5);
        let to = eye.rest.0.y + short;
        let speed = if to < up { 6.0 } else { 5.5 };
        spring(&mut up, &mut lift, to, speed);
        spring(&mut eye.view.0, &mut eye.drift.0, eye.rest.0, 6.5);
        (eye.view.0.y, eye.drift.0.y) = (up, lift);
        let speed = match eye.rest.1 > eye.view.1 {
            true if high > 0.0 => 6.0,
            true => 4.5,
            false => 2.0,
        };
        // By shares, not by metres: from close by a metre is a lot.
        let mut far = eye.view.1.ln();
        spring(&mut far, &mut eye.drift.1, eye.rest.1.ln(), speed);
        eye.view.1 = far.exp();
    }
    let (foot, far) = eye.view;
    let at = foot + Vec3::Y * far * (half.y - tan * PANELS * 0.75);
    (at - fwd * far * TILT.cos() + Vec3::Y * far * TILT.sin(), at)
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
    mut focus: ResMut<Focus>,
    mut cam: Single<(&mut Transform, &mut Projection), With<Camera3d>>,
) {
    focus.set_if_neq(Focus(eye.sharp));
    let k = between.0;
    let (pos, at) = (eye.last.0.lerp(eye.pos, k), eye.last.1.lerp(eye.at, k));
    let t = time.elapsed_secs() * 60.0;
    // Mostly along the blow, with a little of everything.
    let (size, along) = (eye.shake.0 * eye.steady, eye.shake.1);
    let jolt = (along * (t * 1.9).sin() + Vec3::new((t * 1.7).sin(), (t * 2.3).cos(), 0.0) * 0.15) * size;
    *cam.0 = Transform::from_translation(pos + jolt).looking_at(at + jolt, Vec3::Y);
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
    /// How fast it is turning by itself. A view that starts to turn at once, or turns fast, makes people sick.
    pub rate: f32,
    /// How high it takes him to be, which leaves out small jumps.
    pub high: Option<f32>,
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
        let mut turning = 0.0;
        let v = w.vel.xz();
        let ahead = Vec2::new(self.yaw.sin(), -self.yaw.cos());
        if self.kept > 0 {
            self.show.1 = 0;
        } else if self.show.1 > 0 {
            self.show.1 -= 1;
            let turn = (self.show.0 - self.yaw + PI).rem_euclid(TAU) - PI;
            turning = (turn * 0.08).clamp(-0.04, 0.04);
        } else if v.length() > 1.0 {
            // Drift round behind you while you run, but not when you run at the camera.
            let turn = ahead.angle_to(v);
            if turn.abs() < 2.3 {
                turning = turn * 0.012;
            }
        }
        // Up with the ground he stands on, down with him, and up in the air only if he goes far.
        let y = w.pos.y;
        let high = self.high.filter(|h| (h - y).abs() < 4.0).unwrap_or(y);
        let k = if w.grounded || y < high || w.grip.is_some() { 0.12 } else { 0.0 };
        // Flying is up and down for long, so stay with him.
        let k = if w.wings.on { 0.25 } else { k };
        let high = (high + (y - high) * k).clamp(y - 1.1, y + 0.8);
        self.high = Some(high);
        let head = w.pos.with_y(high + 1.45);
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
                turning = self.round * (0.012 + 0.03 * (1.0 - room / ROOM));
            }
        } else {
            self.round = 0.0;
        }
        self.rate = if self.kept > 0 {
            0.0
        } else {
            self.rate + (turning - self.rate) * 0.1
        };
        self.yaw += self.rate;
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
    use dreamland_fight::Kind;

    /// Wherever it has to go, it sets off and arrives without a jerk, and does not swing past.
    #[test]
    fn the_view_moves_without_a_jerk() {
        for speed in [2.6, 6.5, 7.5] {
            let (mut x, mut v, mut steps) = (0.0f32, 0.0f32, vec![]);
            for _ in 0..240 {
                let was = x;
                spring(&mut x, &mut v, 10.0, speed);
                steps.push(x - was);
            }
            assert!((x - 10.0).abs() < 0.05 && steps.iter().all(|s| *s > -1e-4), "{x}");
            let most = steps.iter().copied().fold(0.0, f32::max);
            assert!(steps[0] < most * 0.35, "{speed}: starts with {} of {most}", steps[0]);
        }
    }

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

    /// How restless the view is, in a minute of play: the share of the picture it slides by in a second, how
    /// often it turns back, both sideways and up, and the same for its distance.
    fn unrest(mut play: impl FnMut(usize, &World) -> [Input; 2], kinds: [Kind; 2]) -> ([[f32; 2]; 3], f32) {
        let mut lost = 0.0;
        let (mut w, mut eye) = (World::new(kinds), Eye::default());
        let mut last: Option<[f32; 3]> = None;
        let (mut way, mut turn) = ([0.0f32; 3], [0.0f32; 3]);
        let (mut sum, mut turns, mut n) = ([0.0f32; 3], [0.0f32; 3], 0.0);
        for i in 0..3600 {
            let input = play(i, &w);
            w.step(input);
            if w.fighters.iter().any(|f| f.stocks == 0) {
                break;
            }
            let (pos, at) = watch(&mut eye, &w, 0);
            let look = Transform::from_translation(pos).looking_at(at, Vec3::Y).to_matrix().inverse();
            for f in &w.fighters {
                // Whoever flies off to be out is not chased all the way.
                let near = f.pos.xz().length() < f.arena.radius * 1.4 && (-4.0..11.0).contains(&f.pos.y);
                let p = look.transform_point3(f.pos + Vec3::Y);
                let shown = (p.x / p.z).abs() < (LENS * 0.5).tan() * WIDE && (p.y / p.z).abs() < (LENS * 0.5).tan();
                if near && !shown && !matches!(f.action, Action::Out | Action::Respawn) {
                    lost += 1.0;
                }
            }
            eye.fresh = false;
            let wide = eye.view.1 * (LENS * 0.5).tan() * 2.0 * WIDE;
            let right = Vec2::new(-eye.forward.y, eye.forward.x);
            let now = [eye.view.0.xz().dot(right) / wide, eye.view.0.y / wide, eye.view.1.ln()];
            if let Some(last) = last {
                n += 1.0;
                for k in 0..3 {
                    let by = now[k] - last[k];
                    sum[k] += (by * 60.0).powi(2);
                    // A turn back counts once it has gone half a hundredth of the picture that way.
                    if by * way[k] < 0.0 {
                        turn[k] += by.abs()
                    } else {
                        turn[k] = 0.0
                    }
                    if way[k] == 0.0 {
                        way[k] = by.signum()
                    }
                    if turn[k] > 0.005 {
                        (way[k], turn[k]) = (by.signum(), 0.0);
                        turns[k] += 1.0;
                    }
                }
            }
            last = Some(now);
        }
        (std::array::from_fn(|k| [(sum[k] / n).sqrt(), turns[k] / n * 60.0]), lost / n)
    }

    /// Nobody jumps out of the picture, however they jump.
    #[test]
    fn a_jump_stays_in_the_picture() {
        use dreamland_fight::button as b;
        for (name, run, twice) in [
            ("up", 0.0, false),
            ("run", 1.0, false),
            ("up twice", 0.0, true),
            ("run twice", 1.0, true),
        ] {
            for kind in [Kind::Third, Kind::Robot, Kind::Ball] {
                let (mut w, mut eye) = (World::new([kind, Kind::Third]), Eye::default());
                let mut top = f32::MIN;
                for i in 0..160 {
                    let go = if (60..110).contains(&i) { run } else { 0.0 };
                    let jump = (70..82).contains(&i) || twice && (92..100).contains(&i);
                    let side = w.fighters[0].facing * go;
                    w.step([Input::new(side, Vec2::ZERO, if jump { b::JUMP } else { 0 }), Input::default()]);
                    let (pos, at) = watch(&mut eye, &w, 0);
                    eye.fresh = false;
                    let look = Transform::from_translation(pos).looking_at(at, Vec3::Y).to_matrix().inverse();
                    let head = look.transform_point3(w.fighters[0].pos + Vec3::Y * 1.75);
                    top = top.max(-(head.y / head.z) / (LENS * 0.5).tan());
                }
                println!("{name} {kind:?}: head at {top:.2} of the way up");
                // The quickest double jump there is may hide the top of a head for a moment.
                assert!(top < if twice { 1.15 } else { 0.9 }, "{name} {kind:?} {top}");
            }
        }
    }

    /// A view that sways or pumps with every step makes people sick. Before it had a middle in which nothing
    /// moves it, it slid by a third of the picture each second and turned back seven times in a dash dance.
    #[test]
    fn the_view_is_calm() {
        use dreamland_fight::bot::{Bot, Level, Policy};
        for kinds in [[Kind::Third, Kind::Third], [Kind::Third, Kind::Robot], [Kind::Third, Kind::Flyer]] {
            let mut mean = [0.0; 4];
            // Bots with neighbouring seeds play the same.
            for seed in (1..25).step_by(2) {
                let mut bots = [Bot::new(Level::Hard, seed), Bot::new(Level::Hard, seed + 50)];
                let (u, lost) = unrest(|_, w| std::array::from_fn(|i| bots[i].act(w, i)), kinds);
                println!(
                    "{kinds:?} {seed}: across {:.3?} up {:.3?} zoom {:.3?} lost {lost:.3}",
                    u[0], u[1], u[2]
                );
                // The liveliest match there is, and below what they are like on the whole.
                assert!(u[0][0] < 0.23 && u[1][0] < 0.13 && u[2][0] < 0.33 && u.iter().all(|u| u[1] < 0.9));
                assert!(lost < 0.045, "{lost}");
                for (m, x) in mean.iter_mut().zip([u[0][0], u[1][0], u[2][0], lost]) {
                    *m += x / 12.0;
                }
            }
            println!("{kinds:?} on the whole: {mean:.3?}");
            let most = [0.18, 0.08, 0.27, 0.015];
            assert!(mean.iter().zip(most).all(|(m, most)| *m < most), "{kinds:?} {mean:?}");
        }
        for beat in [4, 8, 12, 18] {
            let (u, lost) = unrest(
                |i, w| {
                    [
                        Input::new(w.line * if i / beat % 2 == 0 { 1.0 } else { -1.0 }, Vec2::ZERO, 0),
                        Input::default(),
                    ]
                },
                [Kind::Third; 2],
            );
            println!("dash dance {beat}: across {:.3?} zoom {:.3?} lost {lost:.3}", u[0], u[2]);
            // Longer than a dash can turn back is a run, and that is followed.
            let most = if beat < 10 { 0.001 } else { 0.2 };
            // At full speed somebody may be ahead of it for a frame or two.
            let gone = if beat < 10 { 0.0 } else { 0.005 };
            assert!(u.iter().all(|u| u[0] <= most && u[1] <= most) && lost <= gone);
        }
    }
}
