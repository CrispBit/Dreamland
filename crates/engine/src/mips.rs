//! Gets the pictures of models ready for the graphics card, in the background: smaller copies of each,
//! so knit and denim do not shimmer at a distance, and all of it packed to a quarter of the room at
//! the same size. The files carry only the full size, as ordinary pictures.

use crate::toon::{Soil, Toon};
use bevy::asset::RenderAssetUsages;
use bevy::image::{
    CompressedImageFormatSupport, CompressedImageFormats, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor,
};
use bevy::platform::collections::HashSet;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureDimension, TextureFormat};
use bevy::tasks::{AsyncComputeTaskPool, ComputeTaskPool, Task, TaskPool, futures::check_ready};
use block_compression::{BC7Settings, CompressionVariant, decode::decompress_blocks_as_rgba8, encode::compress_rgba8};

pub fn plugin(app: &mut App) {
    app.init_resource::<Work>().add_systems(Update, (start, finish).chain());
}

/// Pictures that are not ready yet.
#[derive(Resource, Default)]
pub struct Work(Vec<(AssetId<Image>, Task<Ready>)>);

impl Work {
    pub fn done(&self) -> bool {
        self.0.is_empty()
    }
}

struct Ready {
    data: Vec<u8>,
    levels: u32,
    format: TextureFormat,
}

fn start(
    mut events: MessageReader<AssetEvent<Image>>,
    mut images: ResMut<Assets<Image>>,
    assets: Res<AssetServer>,
    materials: Res<Assets<StandardMaterial>>,
    packed: Option<Res<CompressedImageFormatSupport>>,
    mut work: ResMut<Work>,
) {
    // A web page has one thread for everything, and packing takes too long on it.
    let packed = !cfg!(target_arch = "wasm32") && packed.is_some_and(|p| p.0.contains(CompressedImageFormats::BC));
    let mut normals: Option<HashSet<AssetId<Image>>> = None;
    for e in events.read() {
        // A model loaded a second time may take the place of the first.
        let (AssetEvent::Added { id } | AssetEvent::Modified { id }) = e else {
            continue;
        };
        // Only what came out of a model: not screens, fonts or pictures drawn here.
        let Some(path) = assets.get_path(*id) else { continue };
        let path = path.path();
        if !(path.extension().is_some_and(|x| x == "glb") || path.starts_with("ground")) {
            continue;
        }
        // Retro mode's pictures are tiny, and every speck in them is meant.
        let retro = path.components().any(|c| c.as_os_str() == "retro");
        let fits = images.get(*id).is_some_and(|i| {
            let d = &i.texture_descriptor;
            matches!(d.format, TextureFormat::Rgba8UnormSrgb | TextureFormat::Rgba8Unorm)
                && d.dimension == TextureDimension::D2
                && d.mip_level_count == 1
                && d.size.width.max(d.size.height) > 1
                && i.data.is_some()
        });
        if !fits {
            continue;
        }
        // Nobody needs to hear that it is empty for a moment.
        let Some(image) = images.get_mut_untracked(*id) else { continue };
        let Some(data) = image.data.take() else { continue };
        // That console blurred floors at a slant.
        image.sampler = sampler(if retro { 1 } else { 8 });
        let size = image.texture_descriptor.size;
        let (w, h, layers) = (
            size.width as usize,
            size.height as usize,
            size.depth_or_array_layers.max(1) as usize,
        );
        let format = image.texture_descriptor.format;
        let normals = normals.get_or_insert_with(|| {
            let maps = materials.iter().filter_map(|(_, m)| m.normal_map_texture.as_ref());
            maps.map(|h| h.id()).collect()
        });
        let kind = match () {
            _ if !packed || retro || w % 4 + h % 4 > 0 => Kind::Plain,
            _ if normals.contains(id) => Kind::Normal,
            _ => Kind::Color,
        };
        let task = AsyncComputeTaskPool::get().spawn(async move { prepare(data, w, h, layers, format, kind) });
        work.0.push((*id, task));
    }
}

fn finish(
    mut work: ResMut<Work>,
    mut images: ResMut<Assets<Image>>,
    mut standard: ResMut<Assets<StandardMaterial>>,
    mut toons: ResMut<Assets<Toon>>,
    mut soils: ResMut<Assets<Soil>>,
) {
    if work.0.is_empty() {
        return;
    }
    let mut new = HashSet::new();
    work.0.retain_mut(|(id, task)| {
        let Some(ready) = check_ready(task) else { return true };
        // It may have been let go of in the meantime.
        if let Some(mut i) = images.get_mut(*id) {
            i.data = Some(ready.data);
            i.texture_descriptor.mip_level_count = ready.levels;
            i.texture_descriptor.format = ready.format;
            // Only the graphics card needs it from here on.
            i.asset_usage = RenderAssetUsages::RENDER_WORLD;
            new.insert(*id);
        }
        false
    });
    if new.is_empty() {
        return;
    }
    // A material holds on to its pictures as they were when it was made, so have these look again.
    let uses = |m: &StandardMaterial| {
        [
            &m.base_color_texture,
            &m.normal_map_texture,
            &m.metallic_roughness_texture,
            &m.occlusion_texture,
            &m.emissive_texture,
        ]
        .into_iter()
        .flatten()
        .any(|h| new.contains(&h.id()))
    };
    again(&mut standard, uses);
    again(&mut toons, |m| uses(&m.base));
    again(&mut soils, |m| {
        new.contains(&m.extension.color.id()) || new.contains(&m.extension.shape.id())
    });
}

/// Have some materials made again.
fn again<A: Asset>(all: &mut Assets<A>, which: impl Fn(&A) -> bool) {
    let ids: Vec<_> = all.iter().filter(|(_, m)| which(m)).map(|(id, _)| id).collect();
    for id in ids {
        if let Some(mut m) = all.get_mut(id) {
            // Reaching for it is what counts as a change.
            let _: &mut A = &mut m;
        }
    }
}

fn sampler(sharp: u16) -> ImageSampler {
    ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: sharp,
        ..default()
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Left as it is.
    Plain,
    Color,
    /// Two numbers are enough: the third follows from them.
    Normal,
}

fn prepare(data: Vec<u8>, w: usize, h: usize, layers: usize, format: TextureFormat, kind: Kind) -> Ready {
    let clear = kind == Kind::Color && data.chunks_exact(4).any(|p| p[3] < 255);
    let (variant, packed) = match kind {
        Kind::Normal => (CompressionVariant::BC5, TextureFormat::Bc5RgUnorm),
        _ => {
            let how = if clear {
                BC7Settings::alpha_ultrafast()
            } else {
                BC7Settings::opaque_ultra_fast()
            };
            let srgb = format == TextureFormat::Rgba8UnormSrgb;
            let f = if srgb {
                TextureFormat::Bc7RgbaUnormSrgb
            } else {
                TextureFormat::Bc7RgbaUnorm
            };
            (CompressionVariant::BC7(how), f)
        }
    };
    let (mut out, mut levels) = (vec![], 1);
    // Each picture of a stack is followed by its own smaller copies.
    for one in data.chunks(data.len() / layers) {
        let mut one = one.to_vec();
        levels = halves(&mut one, w, h);
        if kind == Kind::Plain {
            out.append(&mut one);
            continue;
        }
        let mut from = 0;
        for l in 0..levels {
            let (w, h) = (w >> l, h >> l);
            pack(&one[from..from + w * h * 4], w, h, variant, &mut out);
            from += w * h * 4;
        }
    }
    Ready {
        data: out,
        levels,
        format: if kind == Kind::Plain { format } else { packed },
    }
}

/// Blocks of four by four. The smallest sizes are filled up to that with their own edge.
fn pack(data: &[u8], w: usize, h: usize, variant: CompressionVariant, out: &mut Vec<u8>) {
    let (pw, ph) = (w.next_multiple_of(4), h.next_multiple_of(4));
    let mut padded = vec![];
    let data = if (pw, ph) == (w, h) {
        data
    } else {
        padded.reserve(pw * ph * 4);
        for y in 0..ph {
            for x in 0..pw {
                let at = (y.min(h - 1) * w + x.min(w - 1)) * 4;
                padded.extend_from_slice(&data[at..at + 4]);
            }
        }
        &padded
    };
    let from = out.len();
    out.resize(from + variant.blocks_byte_size(pw as u32, ph as u32), 0);
    // A strip of 64 rows at a time, by whoever has time for it.
    let strip = pw * 64 * 4;
    let blocks = variant.blocks_byte_size(pw as u32, 64);
    ComputeTaskPool::get_or_init(TaskPool::default).scope(|s| {
        for (rows, to) in data.chunks(strip).zip(out[from..].chunks_mut(blocks)) {
            s.spawn(async move {
                let h = rows.len() / (pw * 4);
                compress_rgba8(variant, rows, to, pw as u32, h as u32, pw as u32 * 4);
                if let CompressionVariant::BC7(how) = variant {
                    let better = if how == BC7Settings::alpha_ultrafast() {
                        BC7Settings::alpha_very_fast()
                    } else {
                        BC7Settings::opaque_very_fast()
                    };
                    mend(rows, to, pw, h, CompressionVariant::BC7(better));
                }
            });
        }
    });
}

/// The quickest way of packing gets a few blocks badly wrong. Taking care over just those costs little.
fn mend(data: &[u8], out: &mut [u8], w: usize, h: usize, better: CompressionVariant) {
    const OFF: u8 = 16;
    let mut back = vec![0; data.len()];
    decompress_blocks_as_rgba8(better, w as u32, h as u32, out, &mut back);
    // Where the four rows of a block are.
    let rows = |block: usize| {
        let (x, y) = (block % (w / 4) * 4, block / (w / 4) * 4);
        (0..4).map(move |r| ((y + r) * w + x) * 4).map(|at| at..at + 16)
    };
    let off = |at: std::ops::Range<usize>| data[at.clone()].iter().zip(&back[at]).any(|(a, b)| a.abs_diff(*b) > OFF);
    let bad: Vec<usize> = (0..out.len() / 16).filter(|b| rows(*b).any(off)).collect();
    if bad.is_empty() {
        return;
    }
    // Side by side in one long strip.
    let long = bad.len() * 4;
    let mut strip = vec![0; long * 16];
    for (i, b) in bad.iter().enumerate() {
        for (r, at) in rows(*b).enumerate() {
            strip[(r * long + i * 4) * 4..][..16].copy_from_slice(&data[at]);
        }
    }
    let mut again = vec![0; bad.len() * 16];
    compress_rgba8(better, &strip, &mut again, long as u32, 4, long as u32 * 4);
    for (b, new) in bad.iter().zip(again.chunks(16)) {
        out[b * 16..][..16].copy_from_slice(new);
    }
}

/// Adds every smaller size to the end, and returns how many sizes there are.
fn halves(data: &mut Vec<u8>, mut w: usize, mut h: usize) -> u32 {
    let mut from = 0;
    let mut levels = 1;
    while w > 1 && h > 1 {
        let (nw, nh) = (w / 2, h / 2);
        let to = data.len();
        data.resize(to + nw * nh * 4, 0);
        let (big, small) = data.split_at_mut(to);
        let big = &big[from..];
        let some = |rows: &mut [u8], first: usize| {
            for (i, out) in rows.chunks_exact_mut(nw * 4).enumerate() {
                let y = (first + i) * 2;
                let (above, below) = (&big[y * w * 4..][..nw * 8], &big[(y + 1) * w * 4..][..nw * 8]);
                for ((o, a), b) in out.chunks_exact_mut(4).zip(above.chunks_exact(8)).zip(below.chunks_exact(8)) {
                    for c in 0..4 {
                        o[c] = ((a[c] as u16 + a[c + 4] as u16 + b[c] as u16 + b[c + 4] as u16 + 2) / 4) as u8;
                    }
                }
            }
        };
        // Loading stands still while this runs, so everyone helps with the large ones.
        if nw * nh > 1 << 16 {
            ComputeTaskPool::get_or_init(TaskPool::default).scope(|s| {
                let rows = nh.div_ceil(32);
                for (i, part) in small.chunks_mut(rows * nw * 4).enumerate() {
                    let some = &some;
                    s.spawn(async move { some(part, i * rows) });
                }
            });
        } else {
            some(small, 0);
        }
        (from, w, h) = (to, nw, nh);
        levels += 1;
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(data: Vec<u8>, w: usize, h: usize, layers: usize) -> Ready {
        prepare(data, w, h, layers, TextureFormat::Rgba8Unorm, Kind::Plain)
    }

    #[test]
    fn a_stack_keeps_its_pictures_apart() {
        let r = plain([[10u8; 64], [200u8; 64]].concat(), 4, 4, 2);
        assert_eq!(r.data.len(), 2 * (16 + 4 + 1) * 4);
        assert!(r.data[..84].iter().all(|x| *x == 10) && r.data[84..].iter().all(|x| *x == 200));
    }

    #[test]
    fn every_size_down_to_one_is_there() {
        let r = plain([10, 20, 30, 255].repeat(64), 8, 8, 1);
        assert_eq!((r.levels, r.data.len()), (4, (64 + 16 + 4 + 1) * 4));
        assert_eq!(r.data[r.data.len() - 4..], [10, 20, 30, 255]);
    }

    /// Smooth pictures with some detail come back nearly the same, at every size.
    #[test]
    fn packed_pictures_look_the_same() {
        let (w, h) = (128usize, 64usize);
        let at = |x: usize, y: usize| {
            let a = (x as f32 * 0.11).sin() * 50.0 + 120.0;
            let b = (y as f32 * 0.17).cos() * 60.0 + 120.0;
            [a as u8, b as u8, ((a + b) * 0.5) as u8, 255]
        };
        let data: Vec<u8> = (0..w * h).flat_map(|i| at(i % w, i / w)).collect();
        for (kind, parts, format) in [
            (Kind::Color, 4, TextureFormat::Bc7RgbaUnorm),
            (Kind::Normal, 2, TextureFormat::Bc5RgUnorm),
        ] {
            let raw = plain(data.clone(), w, h, 1);
            let r = prepare(data.clone(), w, h, 1, TextureFormat::Rgba8Unorm, kind);
            assert_eq!((r.format, r.levels), (format, 7));
            let v = if kind == Kind::Color {
                CompressionVariant::BC7(BC7Settings::opaque_ultra_fast())
            } else {
                CompressionVariant::BC5
            };
            let (mut from, mut raw_from) = (0, 0);
            for l in 0..r.levels {
                let (w, h) = (w >> l, h >> l);
                let (pw, ph) = (w.next_multiple_of(4) as u32, h.next_multiple_of(4) as u32);
                let n = v.blocks_byte_size(pw, ph);
                let mut back = vec![0; (pw * ph * 4) as usize];
                decompress_blocks_as_rgba8(v, pw, ph, &r.data[from..from + n], &mut back);
                let mut off = 0;
                for (y, x, c) in (0..h).flat_map(|y| (0..w).flat_map(move |x| (0..parts).map(move |c| (y, x, c)))) {
                    let (a, b) = (raw.data[raw_from + (y * w + x) * 4 + c], back[(y * pw as usize + x) * 4 + c]);
                    off += a.abs_diff(b) as usize;
                }
                // The smallest sizes are all edges, and nobody sees them up close.
                let most = if l < 2 { 3 } else { 8 };
                assert!(off <= most * w * h * parts, "size {l} is off by {off} over {w}x{h}");
                (from, raw_from) = (from + n, raw_from + w * h * 4);
            }
            // Nothing missing and nothing left over.
            assert_eq!(from, r.data.len());
        }
    }

    #[test]
    fn large_pictures_come_out_the_same() {
        let (w, h) = (1024usize, 512usize);
        let first: Vec<u8> = (0..w * h * 4).map(|i| ((i * 7919) >> 5) as u8).collect();
        let mut all = first.clone();
        assert_eq!(halves(&mut all, w, h), 10);
        for (x, y) in [(0, 0), (511, 255), (100, 37), (3, 200)] {
            for c in 0..4 {
                let at = |x: usize, y: usize| first[(y * w + x) * 4 + c] as u32;
                let sum = at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1);
                assert_eq!(all[first.len() + (y * 512 + x) * 4 + c] as u32, (sum + 2) / 4);
            }
        }
    }
}
