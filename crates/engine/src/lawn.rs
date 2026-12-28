//! Short grass, thick enough to stand on. A level only has a tuft here and there, which say where grass may be and what
//! it looks like. Between those this sows the rest when the level is loaded, on the ground's own triangles, so the
//! files stay small. Near by there is all of it, further away less and less.

use crate::quality::Turf;
use crate::toon::Toon;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::VisibilityRange;
use bevy::light::NotShadowCaster;
use bevy::math::Affine3A;
use bevy::mesh::{Indices, PrimitiveTopology, VertexAttributeValues};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};

/// Blades on a square metre of good ground.
const THICK: f32 = 260.0;
/// Sides of the pieces it is cut in, in metres.
const PIECE: f32 = 4.0;
/// A tuft allows grass this far round it.
const NEAR: f32 = 0.42;
/// The share of the blades that is seen up to how many metres away.
const FAR: [(f32, f32); 3] = [(0.52, 9.0), (0.30, 18.0), (0.18, 42.0)];

/// On the root of a place that was just loaded.
#[derive(Component)]
pub struct Sow {
    pub tufts: Vec<Entity>,
    pub ground: Vec<Entity>,
}

type Pieces = Vec<(Vec3, usize, Mesh)>;

#[derive(Component)]
struct Growing(Task<Pieces>, MeshMaterial3d<Toon>);

pub fn plugin(app: &mut App) {
    // A page has one thread and a small memory, and does with the tufts.
    if cfg!(target_arch = "wasm32") {
        return;
    }
    app.add_systems(Update, (sow, grown).chain());
}

struct Corner {
    at: Vec3,
    up: Vec3,
    color: Vec4,
}

fn corners(mesh: &Mesh, to: Affine3A) -> Option<(Vec<Corner>, Vec<usize>)> {
    let at = mesh.attribute(Mesh::ATTRIBUTE_POSITION)?.as_float3()?;
    let up = mesh.attribute(Mesh::ATTRIBUTE_NORMAL)?.as_float3()?;
    let color: Vec<Vec4> = match mesh.attribute(Mesh::ATTRIBUTE_COLOR)? {
        VertexAttributeValues::Float32x4(v) => v.iter().map(|c| Vec4::from_array(*c)).collect(),
        VertexAttributeValues::Unorm16x4(v) => v.iter().map(|c| Vec4::from_array(c.map(|x| x as f32 / 65535.0))).collect(),
        VertexAttributeValues::Unorm8x4(v) => v.iter().map(|c| Vec4::from_array(c.map(|x| x as f32 / 255.0))).collect(),
        _ => return None,
    };
    let all = at.iter().zip(up).zip(color).map(|((p, n), color)| Corner {
        at: to.transform_point3(Vec3::from_array(*p)),
        up: to.transform_vector3(Vec3::from_array(*n)).normalize_or(Vec3::Y),
        color,
    });
    Some((all.collect(), mesh.indices()?.iter().collect()))
}

fn sow(
    new: Query<(Entity, &Sow, &GlobalTransform)>,
    parts: Query<(&Mesh3d, &GlobalTransform)>,
    looks: Query<&MeshMaterial3d<Toon>>,
    meshes: Res<Assets<Mesh>>,
    mut commands: Commands,
) {
    for (root, sow, place) in &new {
        let read = |e: &Entity| {
            let (mesh, at) = parts.get(*e).ok()?;
            corners(meshes.get(&mesh.0)?, place.affine().inverse() * at.affine())
        };
        let tufts: Vec<_> = sow.tufts.iter().filter_map(read).collect();
        let ground: Vec<_> = sow.ground.iter().filter_map(read).collect();
        commands.entity(root).remove::<Sow>();
        let Some(look) = sow.tufts.iter().find_map(|e| looks.get(*e).ok()) else {
            continue;
        };
        let task = AsyncComputeTaskPool::get().spawn(async move {
            // The foot of each blade hardly moves.
            let feet = tufts.iter().flat_map(|t| &t.0).filter(|c| c.color.w > 0.995).map(|c| c.at);
            grow(feet, &ground)
        });
        commands.entity(root).insert(Growing(task, look.clone()));
    }
}

fn grown(mut all: Query<(Entity, &mut Growing)>, mut meshes: ResMut<Assets<Mesh>>, mut commands: Commands) {
    for (root, mut g) in &mut all {
        let Some(pieces) = block_on(poll_once(&mut g.0)) else { continue };
        let look = g.1.clone();
        commands.entity(root).remove::<Growing>().with_children(|root| {
            for (at, share, mesh) in pieces {
                let far = FAR[share].1;
                root.spawn((
                    Mesh3d(meshes.add(mesh)),
                    look.clone(),
                    Transform::from_translation(at),
                    VisibilityRange {
                        start_margin: 0.0..0.0,
                        end_margin: far * 0.7..far,
                        use_aabb: false,
                    },
                    NotShadowCaster,
                    Turf,
                ));
            }
        });
    }
}

/// The same numbers every time.
struct Dice(u32);

impl Dice {
    fn roll(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1 << 24) as f32
    }
}

#[derive(Default)]
struct Blades {
    at: Vec<[f32; 3]>,
    up: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    color: Vec<[f32; 4]>,
    index: Vec<u32>,
}

fn grow(feet: impl Iterator<Item = Vec3>, ground: &[(Vec<Corner>, Vec<usize>)]) -> Pieces {
    let cell = |p: Vec3, size: f32| (p.x.div_euclid(size) as i32, p.z.div_euclid(size) as i32);
    let mut tufts: HashMap<(i32, i32), Vec<Vec3>> = default();
    for p in feet {
        tufts.entry(cell(p, NEAR)).or_default().push(p);
    }
    let allowed: HashSet<(i32, i32)> = tufts
        .keys()
        .flat_map(|k| (-1..=1).flat_map(move |x| (-1..=1).map(move |z| (k.0 + x, k.1 + z))))
        .collect();
    let near = |p: Vec3| {
        let k = cell(p, NEAR);
        allowed.contains(&k)
            && (-1..=1).any(|x| {
                (-1..=1).any(|z| {
                    tufts
                        .get(&(k.0 + x, k.1 + z))
                        .is_some_and(|t| t.iter().any(|t| t.distance_squared(p) < NEAR * NEAR))
                })
            })
    };
    let mut dice = Dice(0x9e37_79b9);
    let mut pieces: HashMap<(i32, i32, usize), Blades> = default();
    for (corners, index) in ground {
        for t in index.as_chunks::<3>().0 {
            let [a, b, c] = t.map(|i| &corners[i]);
            let across = (b.at - a.at).cross(c.at - a.at);
            if across.y.abs() < across.length() * 0.6 {
                continue;
            }
            let mut left = across.length() * 0.5 * THICK + dice.roll();
            while left >= 1.0 {
                left -= 1.0;
                let (mut u, mut v) = (dice.roll(), dice.roll());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                let p = a.at + (b.at - a.at) * u + (c.at - a.at) * v;
                let mix = a.color + (b.color - a.color) * u + (c.color - a.color) * v;
                // What is not grass is painted: dirt, leaves and rock.
                let grass = 1.0 - mix.truncate().max_element().clamp(0.0, 1.0);
                if dice.roll() > grass.powf(1.2) || !near(p) {
                    continue;
                }
                let up = (a.up + (b.up - a.up) * u + (c.up - a.up) * v).normalize_or(Vec3::Y);
                let (size, mut share) = (dice.roll(), 0);
                let mut pick = dice.roll();
                while share + 1 < FAR.len() && pick > FAR[share].0 {
                    pick -= FAR[share].0;
                    share += 1;
                }
                let k = cell(p, PIECE);
                let middle = Vec3::new((k.0 as f32 + 0.5) * PIECE, 0.0, (k.1 as f32 + 0.5) * PIECE);
                blade(
                    pieces.entry((k.0, k.1, share)).or_default(),
                    p - middle,
                    up,
                    size,
                    grass,
                    share,
                    &mut dice,
                );
            }
        }
    }
    let mut all: Vec<_> = pieces.into_iter().collect();
    all.sort_by_key(|p| p.0);
    all.into_iter()
        .map(|((x, z, share), b)| {
            let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.at)
                .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.up)
                .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
                .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, b.color)
                .with_inserted_indices(Indices::U32(b.index));
            (Vec3::new((x as f32 + 0.5) * PIECE, 0.0, (z as f32 + 0.5) * PIECE), share, mesh)
        })
        .collect()
}

/// As `Plant.blade` in `art/nature.py`: two corners at the foot, two half way, and a tip.
fn blade(b: &mut Blades, p: Vec3, up: Vec3, size: f32, grass: f32, share: usize, dice: &mut Dice) {
    let turn = dice.roll() * std::f32::consts::TAU;
    let to = Vec3::new(turn.cos(), 0.0, turn.sin());
    // What is still there from afar has to cover more.
    let side = Vec3::new(-to.z, 0.0, to.x) * [0.0030, 0.0038, 0.0052][share] * (0.8 + 0.5 * dice.roll());
    let high = (0.030 + 0.062 * size * size + 0.018 * dice.roll()) * (0.55 + 0.45 * grass);
    let lean = 0.25 + 0.9 * dice.roll();
    let p = p - up * 0.006;
    let mid = p + to * lean * high * 0.35 + up * high * 0.58;
    let tip = p + to * lean * high + up * high;
    let (g, dry) = (0.70 + 0.42 * dice.roll(), dice.roll().powi(4));
    let tint = Vec3::new(g * (1.0 + 0.9 * dry), g, g * 0.75);
    // Lit like the ground it stands on, a little rounded, so a lawn is not a heap of mirrors.
    let n = |s: f32| (up + side.normalize() * s * 0.45 + to * 0.2).normalize().to_array();
    let first = b.at.len() as u32;
    let row = [
        (p - side, -1.0, 0.45, 0.0, [0.83, 0.1]),
        (p + side, 1.0, 0.45, 0.0, [0.88, 0.1]),
        (mid - side * 0.72, -1.0, 0.95, high * 0.36, [0.83, 0.5]),
        (mid + side * 0.72, 1.0, 0.95, high * 0.36, [0.88, 0.5]),
        (tip, 0.0, 1.15, high, [0.85, 0.9]),
    ];
    for (at, s, bright, loose, uv) in row {
        b.at.push(at.to_array());
        b.up.push(n(s));
        b.uv.push([uv[0], 1.0 - uv[1]]);
        b.color.push((tint * bright).min(Vec3::ONE).extend(1.0 - loose).to_array());
    }
    b.index.extend([0, 1, 3, 0, 3, 2, 2, 3, 4].map(|i| first + i));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grass_grows_round_tufts_and_not_on_dirt() {
        let c = |x: f32, z: f32, dirt: f32| Corner {
            at: Vec3::new(x, 0.0, z),
            up: Vec3::Y,
            color: Vec4::new(dirt, 0.0, 0.0, 1.0),
        };
        let field = |dirt| vec![(vec![c(0.0, 0.0, dirt), c(0.0, 8.0, dirt), c(8.0, 0.0, dirt)], vec![0, 1, 2])];
        let count = |dirt, feet: Vec<Vec3>| {
            grow(feet.into_iter(), &field(dirt))
                .iter()
                .map(|p| p.2.count_vertices() / 5)
                .sum::<usize>()
        };
        let everywhere: Vec<Vec3> = (0..1600)
            .map(|i| Vec3::new((i % 40) as f32 * 0.2, 0.0, (i / 40) as f32 * 0.2))
            .collect();
        let full = count(0.0, everywhere.clone());
        assert!((full as f32 / (32.0 * THICK) - 1.0).abs() < 0.05, "{full}");
        assert_eq!(count(1.0, everywhere), 0);
        let one = count(0.0, vec![Vec3::new(2.0, 0.0, 2.0)]);
        assert!(one > 60 && one < 220, "{one}");
        assert!((FAR.iter().map(|f| f.0).sum::<f32>() - 1.0).abs() < 1e-5);
    }
}
