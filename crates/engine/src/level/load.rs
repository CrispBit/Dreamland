//! Reads a level out of the `.glb` Blender exports. It takes what you collide with, stand on and
//! trigger; drawing the same file is up to Bevy.

use super::hull::Hull;
use super::part::{self, Door, Ground, Ring};
use super::{Level, Light, LightKind, Shape, Solid, Spot, Terrain, Thing};
use bevy::asset::AssetServer;
use bevy::math::{Mat4, Quat, Vec2, Vec3, Vec3Swizzles};
use bevy::reflect::TypePath;
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Where the game's files are: next to the program, unless `BEVY_ASSET_ROOT` says otherwise.
pub fn assets() -> PathBuf {
    let root = std::env::var_os("BEVY_ASSET_ROOT").map(PathBuf::from);
    let beside = || std::env::current_exe().ok()?.parent().map(Path::to_path_buf);
    root.or_else(beside).unwrap_or_default().join("assets")
}

/// Where a level's file is, from the assets folder.
pub fn file(name: &str, retro: bool) -> String {
    format!("levels/{}{name}.glb", if retro { "retro/" } else { "" })
}

/// Whether a level has its plain look for retro mode. One that somebody still works on may not.
pub fn plain(name: &str) -> bool {
    // On the page they all do, and it cannot look.
    cfg!(target_arch = "wasm32") || assets().join(file(name, true)).exists()
}

/// Makes sure that a level can be read: at once from a disk, while a page has to fetch it first. Ask again
/// until it says true. After a mistake, asking again tries again.
#[cfg(not(target_arch = "wasm32"))]
pub fn fetch(_: &str, _: &AssetServer) -> Result<bool, String> {
    Ok(true)
}

/// Has the browser get a file already, so that it is quickly there when it is needed.
#[cfg(not(target_arch = "wasm32"))]
pub fn warm(_: &str, _: &AssetServer) {}

#[cfg(target_arch = "wasm32")]
pub use page::{fetch, warm};

/// Levels on the web page. What there is to walk on is kept, the rest is left to Bevy, which asks for
/// the same file once more and gets it from the browser's own store.
#[cfg(target_arch = "wasm32")]
mod page {
    use super::*;
    use bevy::asset::io::Reader;
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        /// Nothing yet while it is on its way.
        static HERE: RefCell<HashMap<String, Option<Result<Level, String>>>> = RefCell::default();
    }

    async fn get(path: &str, assets: &AssetServer) -> Result<Vec<u8>, String> {
        let source = assets
            .get_source(bevy::asset::io::AssetSourceId::Default)
            .map_err(|e| e.to_string())?;
        let mut from = source.reader().read(Path::new(path)).await.map_err(|e| e.to_string())?;
        let mut data = vec![];
        from.read_to_end(&mut data).await.map_err(|e| e.to_string())?;
        Ok(data)
    }

    pub fn fetch(name: &str, assets: &AssetServer) -> Result<bool, String> {
        let is = HERE.with_borrow(|h| {
            h.get(name)
                .map(|l| l.as_ref().map(|r| r.as_ref().map(|_| ()).map_err(String::clone)))
        });
        match is {
            Some(None) => Ok(false),
            Some(Some(Ok(()))) => Ok(true),
            Some(Some(Err(e))) => {
                HERE.with_borrow_mut(|h| h.remove(name));
                Err(e)
            }
            None => {
                HERE.with_borrow_mut(|h| h.insert(name.into(), None));
                let (name, assets) = (name.to_string(), assets.clone());
                bevy::tasks::IoTaskPool::get()
                    .spawn(async move {
                        let level = get(&file(&name, false), &assets).await.and_then(|d| Level::from_glb(&name, &d));
                        HERE.with_borrow_mut(|h| h.insert(name, Some(level)));
                    })
                    .detach();
                Ok(false)
            }
        }
    }

    pub fn warm(path: &str, assets: &AssetServer) {
        let (path, assets) = (path.to_string(), assets.clone());
        bevy::tasks::IoTaskPool::get()
            .spawn(async move { drop(get(&path, &assets).await) })
            .detach();
    }

    pub fn read(name: &str) -> Result<Level, String> {
        HERE.with_borrow(|h| h.get(name).cloned().flatten())
            .unwrap_or_else(|| Err(format!("{name} has not arrived yet")))
    }
}

/// Every level there is a file for.
pub fn all() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(assets().join("levels"))
        .into_iter()
        .flatten()
        .filter_map(|f| f.ok()?.file_name().to_str()?.strip_suffix(".glb").map(String::from))
        .collect();
    names.sort();
    names
}

/// Whether a level's file has some words in it. Reads only the start of it, not the pictures.
pub fn mentions(name: &str, words: &str) -> bool {
    use std::io::Read;
    let read = || {
        let mut f = std::fs::File::open(assets().join(file(name, false))).ok()?;
        let mut head = [0; 20];
        f.read_exact(&mut head).ok()?;
        let long = u32::from_le_bytes(head[12..16].try_into().ok()?);
        let mut text = String::new();
        f.take(long.into()).read_to_string(&mut text).ok()?;
        Some(text.contains(words))
    };
    read().unwrap_or(false)
}

struct File<'a> {
    json: Value,
    bin: &'a [u8],
}

impl File<'_> {
    fn list(&self, what: &str) -> &[Value] {
        self.json[what].as_array().map_or(&[], |v| v)
    }

    /// The raw numbers behind an accessor: the bytes, how far apart they are, how many, and their type.
    fn accessor(&self, i: u64) -> Option<(&[u8], usize, usize, u64)> {
        let a = self.list("accessors").get(i as usize)?;
        let view = self.list("bufferViews").get(a["bufferView"].as_u64()? as usize)?;
        let kind = a["componentType"].as_u64()?;
        let size = match kind {
            5121 => 1,
            5123 => 2,
            _ => 4,
        } * if a["type"] == "VEC3" { 3 } else { 1 };
        let from = view["byteOffset"].as_u64().unwrap_or(0) + a["byteOffset"].as_u64().unwrap_or(0);
        let stride = view["byteStride"].as_u64().unwrap_or(size as u64) as usize;
        let count = a["count"].as_u64()? as usize;
        let data = self.bin.get(from as usize..)?;
        (count == 0 || data.len() >= stride * (count - 1) + size).then_some((data, stride, count, kind))
    }

    /// All points and triangles of a mesh, whatever they are painted with.
    fn mesh(&self, i: u64) -> Option<(Vec<Vec3>, Vec<[usize; 3]>)> {
        let (mut points, mut triangles) = (vec![], vec![]);
        for p in self.list("meshes").get(i as usize)?["primitives"].as_array()? {
            let base = points.len();
            let (data, stride, count, kind) = self.accessor(p["attributes"]["POSITION"].as_u64()?)?;
            if kind != 5126 {
                return None;
            }
            let float = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
            points.extend((0..count).map(|i| {
                let b = &data[i * stride..];
                Vec3::new(float(b), float(&b[4..]), float(&b[8..]))
            }));
            let index: Vec<usize> = match p["indices"].as_u64() {
                None => (0..count).collect(),
                Some(i) => {
                    let (data, stride, count, kind) = self.accessor(i)?;
                    let one = |b: &[u8]| match kind {
                        5121 => b[0] as usize,
                        5123 => u16::from_le_bytes([b[0], b[1]]) as usize,
                        _ => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
                    };
                    (0..count).map(|i| one(&data[i * stride..])).collect()
                }
            };
            if index.iter().any(|i| *i >= count) {
                return None;
            }
            triangles.extend(index.chunks_exact(3).map(|t| [t[0] + base, t[1] + base, t[2] + base]));
        }
        Some((points, triangles))
    }
}

fn floats<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let v: Vec<f32> = v.as_array()?.iter().filter_map(|x| Some(x.as_f64()? as f32)).collect();
    v.try_into().ok()
}

fn local(node: &Value) -> Mat4 {
    if let Some(m) = floats::<16>(&node["matrix"]) {
        return Mat4::from_cols_array(&m);
    }
    Mat4::from_scale_rotation_translation(
        floats(&node["scale"]).map_or(Vec3::ONE, Vec3::from_array),
        floats(&node["rotation"]).map_or(Quat::IDENTITY, Quat::from_array),
        floats(&node["translation"]).map_or(Vec3::ZERO, Vec3::from_array),
    )
}

/// The parts written on something, by their full names.
fn parts(extras: &Value) -> Map<String, Value> {
    let list = extras["skein"].as_array().map_or(&[][..], |v| v);
    list.iter()
        .filter_map(Value::as_object)
        .flatten()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn part<T: serde::de::DeserializeOwned + TypePath>(parts: &Map<String, Value>, name: &str, problems: &mut Vec<String>) -> Option<T> {
    serde_json::from_value(parts.get(T::type_path())?.clone())
        .map_err(|e| problems.push(format!("{name}: its {} cannot be read: {e}", T::short_type_path())))
        .ok()
}

/// The eight corners of a box and its sides.
fn cube(m: Mat4) -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let bit = |i: usize, b: usize| if i & b != 0 { 1.0 } else { -1.0 };
    let points = (0..8)
        .map(|i| m.transform_point3(Vec3::new(bit(i, 1), bit(i, 2), bit(i, 4))))
        .collect();
    let sides = [[0, 1, 3, 2], [4, 5, 7, 6], [0, 1, 5, 4], [2, 3, 7, 6], [0, 2, 6, 4], [1, 3, 7, 5]];
    (
        points,
        sides.iter().flat_map(|s| [[s[0], s[1], s[2]], [s[0], s[2], s[3]]]).collect(),
    )
}

const SUN_REACH: f32 = 1e6;

/// How far a lamp reaches if nobody says: until it is too weak to see.
fn reach(lumens: f32) -> f32 {
    11.0 * (lumens / 85_000.0).sqrt().clamp(0.2, 3.0)
}

impl Level {
    #[cfg(target_arch = "wasm32")]
    pub fn read(name: &str) -> Result<Self, String> {
        page::read(name)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn read(name: &str) -> Result<Self, String> {
        let path = assets().join(file(name, false));
        let data = std::fs::read(&path).map_err(|e| format!("cannot read {}: {e}", path.display()))?;
        Self::from_glb(name, &data)
    }

    pub fn from_glb(name: &str, data: &[u8]) -> Result<Self, String> {
        let word = |at: usize| Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
        let broken = || format!("{name} is not a whole .glb file");
        if data.get(..4) != Some(b"glTF") {
            return Err(broken());
        }
        let long = word(12).ok_or_else(broken)?;
        let json = data.get(20..20 + long).ok_or_else(broken)?;
        let json = serde_json::from_slice(json).map_err(|e| format!("{}: {e}", broken()))?;
        let bin = match word(20 + long) {
            Some(size) => data.get(28 + long..28 + long + size).ok_or_else(broken)?,
            None => &[],
        };
        let f = File { json, bin };
        let mut l = Self {
            name: name.into(),
            ..Default::default()
        };
        let scene = &f.json["scenes"][f.json["scene"].as_u64().unwrap_or(0) as usize];
        l.air = part(&parts(&scene["extras"]), "the scene", &mut l.problems).unwrap_or_default();
        for n in scene["nodes"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            l.node(&f, n as usize, Mat4::IDENTITY, None, 0);
        }
        Ok(l)
    }

    fn node(&mut self, f: &File, i: usize, parent: Mat4, mut door: Option<usize>, depth: u32) {
        let Some(node) = f.list("nodes").get(i).filter(|_| depth < 64) else {
            return;
        };
        let m = parent * local(node);
        let name = node["name"].as_str().unwrap_or("something").to_string();
        let parts = parts(&node["extras"]);
        let pos = m.transform_point3(Vec3::ZERO);
        // Forward in Blender is +Y, and that is -Z here.
        let facing = m.transform_vector3(Vec3::NEG_Z).xz().normalize_or(Vec2::NEG_Y);
        let has = |p: &str| parts.contains_key(p);
        let mesh = node["mesh"].as_u64();
        let shape = |problems: &mut Vec<String>| {
            let (points, triangles) = match mesh {
                None => cube(m),
                Some(i) => {
                    let (p, t) = f.mesh(i).unwrap_or_default();
                    (p.iter().map(|p| m.transform_point3(*p)).collect(), t)
                }
            };
            match Hull::new(&points, &triangles) {
                Ok(h) if h.is_box() => Some(Shape::Box(h.lo, h.hi)),
                Ok(h) => Some(Shape::Hull(h)),
                Err(e) => {
                    problems.push(format!("{name}: {e}"));
                    None
                }
            }
        };
        let volume = [part::Zone::type_path(), part::Exit::type_path(), part::Reset::type_path()]
            .iter()
            .any(|p| has(p));
        // Rings, doors and the like are about where they are. Anything only the game knows is a thing too.
        let own = [
            part::Solid::type_path(),
            Ground::type_path(),
            part::Spot::type_path(),
            part::Hidden::type_path(),
        ];
        if parts.keys().any(|k| !own.contains(&k.as_str())) {
            let shape = if volume { shape(&mut self.problems) } else { None };
            part::<Ring>(&parts, &name, &mut self.problems);
            if part::<Door>(&parts, &name, &mut self.problems).is_some() {
                door = Some(self.things.len());
            }
            self.things.push(Thing {
                name: name.clone(),
                node: i,
                pos,
                facing,
                shape,
                parts: parts.clone(),
            });
        }
        if let Some(s) = part::<part::Solid>(&parts, &name, &mut self.problems)
            && let Some(shape) = shape(&mut self.problems)
        {
            self.solids.push(Solid {
                name: name.clone(),
                shape,
                wall_jump: s.wall_jump,
                blocks_camera: s.blocks_camera,
                ledge: s.ledge,
                door,
                gone: false,
            });
        }
        if has(Ground::type_path()) {
            let (points, triangles) = mesh.and_then(|i| f.mesh(i)).unwrap_or_default();
            let points: Vec<_> = points.iter().map(|p| m.transform_point3(*p)).collect();
            let g = Terrain::new(&points, &triangles);
            if g.is_empty() {
                self.problems.push(format!("{name}: a Ground needs a mesh with a side facing up"));
            } else {
                if g.steep() > 0.02 {
                    let share = g.steep() * 100.0;
                    self.problems.push(format!(
                        "{name}: {share:.0}% of this Ground is steeper than anyone can walk. Put a Solid there"
                    ));
                }
                self.ground.push(g);
            }
        }
        if has(part::Spot::type_path()) && self.spots.insert(name.clone(), Spot { pos, facing }).is_some() {
            self.problems.push(format!("{name}: there are two spots with this name"));
        }
        if let Some(light) = node["extensions"]["KHR_lights_punctual"]["light"].as_u64() {
            let l = &f.json["extensions"]["KHR_lights_punctual"]["lights"][light as usize];
            let power = l["intensity"].as_f64().unwrap_or(1.0) as f32;
            let sun = l["type"] == "directional";
            // The file counts candela, Bevy counts lumens all round.
            let power = if sun { power } else { power * 4.0 * std::f32::consts::PI };
            let range = node["extras"]["range"].as_f64().or(l["range"].as_f64()).map(|r| r as f32);
            self.lights.push(Light {
                kind: if sun { LightKind::Sun } else { LightKind::Lamp },
                pos,
                dir: m.transform_vector3(Vec3::NEG_Z).normalize_or(Vec3::NEG_Y),
                color: floats(&l["color"]).map_or(Vec3::ONE, Vec3::from_array),
                power,
                range: if sun { SUN_REACH } else { range.unwrap_or(reach(power)) },
                shadow: node["extras"]["shadow"].as_bool().unwrap_or(sun),
            });
        }
        for c in node["children"].as_array().into_iter().flatten().filter_map(Value::as_u64) {
            self.node(f, c as usize, m, door, depth + 1);
        }
    }
}
