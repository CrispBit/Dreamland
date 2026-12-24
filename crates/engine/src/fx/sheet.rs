//! The picture every effect is cut from, drawn at startup. White shapes with soft edges: colour
//! and brightness come from whoever draws them.

use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use std::f32::consts::TAU;

const CELL: usize = 256;
const GRID: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Cell {
    Glow,
    /// Many sharp points of uneven length: the middle of a hit.
    Burst,
    /// Four long points, for glints.
    Star,
    Ring,
    /// Fades toward both ends along u.
    Streak,
    /// Even along u, bright in the middle of v. For ribbons.
    Beam,
    /// A sharp bright edge at v = 0 that fades away behind it. For swings.
    Swoosh,
    /// A torn ring, for shockwaves and dust seen from above.
    Shock,
    Puff0,
    Puff1,
    Puff2,
    Puff3,
    Shard,
}

pub fn puff(i: u32) -> Cell {
    [Cell::Puff0, Cell::Puff1, Cell::Puff2, Cell::Puff3][i as usize % 4]
}

impl Cell {
    /// Corner and size in texture space, kept off the neighbours.
    pub fn uv(self) -> (Vec2, f32) {
        let i = self as usize;
        let pad = 2.0 / (CELL * GRID) as f32;
        let at = Vec2::new((i % GRID) as f32, (i / GRID) as f32) / GRID as f32;
        (at + pad, 1.0 / GRID as f32 - pad * 2.0)
    }
}

fn hash(x: i32, y: i32, s: i32) -> f32 {
    let mut h = (x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ s.wrapping_mul(1_274_126_177)) as u32;
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65535.0
}

fn noise(p: Vec2, seed: i32) -> f32 {
    let i = p.floor();
    let f = p - i;
    let f = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let (x, y) = (i.x as i32, i.y as i32);
    let row = |y: i32| hash(x, y, seed) + (hash(x + 1, y, seed) - hash(x, y, seed)) * f.x;
    row(y) + (row(y + 1) - row(y)) * f.y
}

fn fbm(mut p: Vec2, seed: i32) -> f32 {
    let (mut sum, mut amp) = (0.0, 0.5);
    for _ in 0..5 {
        sum += noise(p, seed) * amp;
        p *= 2.03;
        amp *= 0.5;
    }
    sum / 0.97
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// (brightness, alpha) at p, which runs from -1 to 1 both ways.
fn paint(cell: usize, p: Vec2) -> (f32, f32) {
    let r = p.length();
    let a = p.y.atan2(p.x);
    let edge = smooth(1.0, 0.86, r);
    let spikes = |n: i32, sharp: f32, seed: i32| {
        let x = (a / TAU + 0.5) * n as f32;
        let i = x.floor() as i32 % n;
        let mid = (x.fract() - 0.5).abs() * 2.0;
        let long = 0.45 + 0.55 * hash(i, 7, seed);
        // Needles, widest a little way out from the middle.
        let wide = (1.0 - r / long).max(0.0).powf(sharp) * 0.62;
        smooth(wide, wide * 0.3, mid) * smooth(long, long * 0.4, r)
    };
    let one = |x: f32| (1.0, x.clamp(0.0, 1.0));
    match cell {
        0 => one(((-r * r * 5.0).exp() - 0.0067).max(0.0) * edge),
        1 => one((spikes(23, 1.0, 1) * 0.8 + spikes(13, 0.9, 2) + (-r * r * 34.0).exp()) * edge),
        2 => {
            let arm = |x: f32, y: f32| (1.0 - x.abs()).max(0.0).powi(2) * (-(y / (0.035 * (1.05 - x.abs()))).powi(2)).exp();
            one(arm(p.x, p.y) + arm(p.y, p.x) + (-r * r * 40.0).exp())
        }
        3 => one((-((r - 0.82) / 0.055).powi(2)).exp() + 0.35 * smooth(0.35, 0.82, r) * smooth(0.86, 0.8, r)),
        4 => one((-(p.y / 0.22).powi(2)).exp() * smooth(1.0, 0.1, p.x.abs())),
        5 => one((-(p.y / 0.34).powi(2)).exp() - 0.0002),
        6 => {
            let v = (p.y + 1.0) * 0.5;
            let grain = 0.72 + 0.28 * fbm(Vec2::new(p.x * 1.2, p.y * 9.0), 5);
            one(smooth(0.0, 0.05, v) * (1.0 - v).powf(1.7) * grain)
        }
        7 => {
            let torn = fbm(Vec2::new(a.cos(), a.sin()) * 3.2 + r * 1.7, 9);
            let body = smooth(0.30, 0.86, r) * smooth(0.99, 0.88, r);
            one(body * smooth(0.28, 0.72, torn) * 1.2)
        }
        8..=11 => {
            let seed = cell as i32 * 13;
            let warp = Vec2::new(fbm(p * 1.8 + 7.0, seed), fbm(p * 1.8 + 19.0, seed + 1)) - 0.5;
            let q = p + warp * 0.75;
            let body = 1.0 - q.length() * 1.18;
            let detail = fbm(p * 3.4 + 3.0, seed + 2);
            let dense = smooth(0.02, 0.42, body + (detail - 0.5) * 0.7) * edge;
            // Lit from above, darker in the folds.
            let up = fbm((p + Vec2::new(0.07, -0.13)) * 3.4 + 3.0, seed + 2);
            let light = (0.72 + (detail - up) * 2.2 - p.y * 0.22).clamp(0.35, 1.0);
            (light, dense)
        }
        12 => {
            // A long splinter.
            let half = 0.30 * (1.0 - (p.x + 0.2).abs() / 1.15).max(0.0);
            one(smooth(half, half * 0.6, p.y.abs()) * (0.55 + 0.45 * smooth(-0.1, 0.1, p.y)))
        }
        _ => (1.0, 0.0),
    }
}

pub fn draw() -> Image {
    let side = CELL * GRID;
    let mut data = vec![0u8; side * side * 4];
    for y in 0..side {
        for x in 0..side {
            let cell = y / CELL * GRID + x / CELL;
            let at = |v: usize| ((v % CELL) as f32 + 0.5) / CELL as f32 * 2.0 - 1.0;
            let (light, alpha) = paint(cell, Vec2::new(at(x), at(y)));
            let c = (light * 255.0) as u8;
            let i = (y * side + x) * 4;
            data[i..i + 4].copy_from_slice(&[c, c, c, (alpha.clamp(0.0, 1.0) * 255.0) as u8]);
        }
    }
    let size = Extent3d {
        width: side as u32,
        height: side as u32,
        depth_or_array_layers: 1,
    };
    Image::new(
        size,
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    )
}
