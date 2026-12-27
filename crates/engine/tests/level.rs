//! Levels are written here by hand, so these need no files.

use bevy::math::{Quat, Vec2, Vec3, Vec3Swizzles};
use dreamland_engine::level::live::{Live, News};
use dreamland_engine::level::walk::{Walker, Wings};
use dreamland_engine::level::{Level, LightKind, Shape};
use serde_json::{Value, json};

const P: &str = "dreamland_engine::level::part::";

fn glb(nodes: Vec<Value>, scene: Value) -> Vec<u8> {
    let roots: Vec<usize> = (0..nodes.len()).filter(|i| nodes[*i]["child"].is_null()).collect();
    let json = json!({
        "scenes": [{ "nodes": roots, "extras": scene }],
        "nodes": nodes,
        "extensions": { "KHR_lights_punctual": { "lights": [
            { "type": "point", "intensity": 1000.0, "color": [1.0, 0.5, 0.25] },
            { "type": "directional", "intensity": 19000.0 },
        ] } },
    });
    let mut text = serde_json::to_vec(&json).unwrap();
    text.resize(text.len().next_multiple_of(4), b' ');
    let word = |n: usize| (n as u32).to_le_bytes();
    let mut out = [&b"glTF"[..], &word(2), &word(20 + text.len()), &word(text.len()), b"JSON"].concat();
    out.extend(text);
    out
}

/// An object with parts on it. `half` is the size of the box from its middle.
fn thing(name: &str, at: Vec3, half: Vec3, turn: Quat, parts: Value) -> Value {
    let parts: Vec<Value> = parts
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| json!({ format!("{P}{k}"): v }))
        .collect();
    json!({
        "name": name,
        "translation": at.to_array(),
        "scale": half.to_array(),
        "rotation": turn.to_array(),
        "extras": { "skein": parts },
    })
}

fn solid(name: &str, at: Vec3, half: Vec3, turn: Quat) -> Value {
    thing(name, at, half, turn, json!({ "Solid": {} }))
}

fn floor() -> Value {
    solid("floor", Vec3::Y * -0.5, Vec3::new(30.0, 0.5, 30.0), Quat::IDENTITY)
}

fn level(mut nodes: Vec<Value>) -> Level {
    nodes.push(floor());
    let l = Level::from_glb("test", &glb(nodes, json!({}))).unwrap();
    assert_eq!(l.problems, Vec::<String>::new());
    l
}

fn walk(l: &Level, from: Vec3, stick: Vec2, ticks: u32) -> Walker {
    let mut w = Walker::new(from, Vec2::NEG_Y);
    for _ in 0..ticks {
        w.step(l, stick, false, false);
    }
    w
}

#[test]
fn a_box_is_a_box_however_it_was_made() {
    let l = level(vec![
        solid("square", Vec3::Y, Vec3::ONE, Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
        solid("turned", Vec3::X * 5.0, Vec3::ONE, Quat::from_rotation_y(0.5)),
    ]);
    let kind = |n: &str| matches!(l.solids.iter().find(|s| s.name == n).unwrap().shape, Shape::Box(..));
    assert!(kind("square") && !kind("turned"));
}

/// Run at a wall from all round: a turned wall holds as well as a square one, and you slide along it.
#[test]
fn turned_walls_stop_you() {
    let half = Vec3::new(3.0, 2.0, 0.4);
    for turn in 0..12 {
        let turn = Quat::from_rotation_y(turn as f32 * 0.27);
        let l = level(vec![solid("wall", Vec3::Y * 2.0, half, turn)]);
        for way in 0..24 {
            let d = Vec2::from_angle(way as f32 * 0.262);
            let mut w = Walker::new(Vec3::new(-d.x * 6.0, 0.0, -d.y * 6.0), d);
            for _ in 0..150 {
                w.step(&l, d, false, false);
                let p = turn.inverse() * w.pos;
                let deep = (half.xz() - p.xz().abs()).min_element();
                assert!(deep < 0.02, "{deep} into it at {} going {d}", w.pos);
                assert!(w.grounded && w.pos.y.abs() < 1e-3, "lifted to {}", w.pos);
            }
        }
    }
}

#[test]
fn a_wall_at_an_angle_can_be_run_along() {
    let l = level(vec![solid(
        "wall",
        Vec3::Y * 2.0,
        Vec3::new(20.0, 2.0, 0.4),
        Quat::from_rotation_y(0.7),
    )]);
    let w = walk(&l, Vec3::new(0.0, 0.0, 6.0), Vec2::NEG_Y, 200);
    assert!(w.pos.xz().distance(Vec2::new(0.0, 6.0)) > 6.0, "stuck at {}", w.pos);
}

/// Up one side, over the top, and down the other without leaving the ground.
#[test]
fn ramps_are_walked_up_and_down() {
    for steep in [0.2f32, 0.4, 0.6] {
        let tilt = |a: f32, z: f32| solid("ramp", Vec3::new(0.0, 0.0, z), Vec3::new(2.0, 0.1, 4.0), Quat::from_rotation_x(a));
        let reach = 4.0 * steep.cos();
        let l = level(vec![tilt(steep, reach), tilt(-steep, -reach)]);
        let mut w = Walker::new(Vec3::new(0.0, 0.0, 9.0), Vec2::NEG_Y);
        let mut top: f32 = 0.0;
        for _ in 0..220 {
            w.step(&l, Vec2::NEG_Y, false, false);
            assert!(w.grounded, "left the ground at {} on {steep}", w.pos);
            top = top.max(w.pos.y);
        }
        let high = 4.0 * steep.sin();
        assert!((top - high).abs() < 0.25, "{top} is not {high}");
        assert!(w.pos.z < -8.5 && w.pos.y < 0.01, "ended at {}", w.pos);
    }
}

#[test]
fn a_cliff_is_not_a_ramp() {
    let l = level(vec![solid(
        "steep",
        Vec3::ZERO,
        Vec3::new(4.0, 0.2, 6.0),
        Quat::from_rotation_x(1.2),
    )]);
    assert!(walk(&l, Vec3::new(0.0, 0.0, 6.0), Vec2::NEG_Y, 240).pos.y < 1.0);
}

#[test]
fn falling_fast_onto_a_slope_lands_on_it() {
    let l = level(vec![solid(
        "ramp",
        Vec3::Y * 2.0,
        Vec3::new(4.0, 0.05, 4.0),
        Quat::from_rotation_x(0.4),
    )]);
    for i in 0..20 {
        let mut w = Walker::new(Vec3::new(0.0, 12.0 + i as f32 * 0.07, 1.0), Vec2::NEG_Y);
        w.grounded = false;
        for _ in 0..90 {
            w.step(&l, Vec2::ZERO, false, false);
        }
        assert!(w.grounded && w.pos.y > 1.0, "fell through to {}", w.pos);
    }
}

#[test]
fn you_can_kick_off_a_turned_wall_but_not_one_that_says_no() {
    let up = |parts: Value| {
        let l = level(vec![thing(
            "wall",
            Vec3::Y * 4.0,
            Vec3::new(4.0, 4.0, 0.4),
            Quat::from_rotation_y(0.4),
            parts,
        )]);
        let mut w = Walker::new(Vec3::new(0.0, 0.0, 1.6), Vec2::NEG_Y);
        let mut out = false;
        for i in 0..60 {
            w.step(&l, Vec2::NEG_Y, i == 0, true);
            out |= w.on_wall();
        }
        out
    };
    assert!(up(json!({ "Solid": {} })));
    assert!(!up(json!({ "Solid": { "wall_jump": false } })));
}

#[test]
fn the_camera_does_not_look_through_turned_walls() {
    let l = level(vec![solid(
        "wall",
        Vec3::Y * 2.0,
        Vec3::new(3.0, 2.0, 0.4),
        Quat::from_rotation_y(0.3),
    )]);
    let (a, b) = (Vec3::new(0.0, 1.5, 4.0), Vec3::new(0.0, 1.5, -4.0));
    assert!((0.3..0.5).contains(&l.sight(a, b, 0.1)), "{}", l.sight(a, b, 0.1));
    assert_eq!(l.sight(a, Vec3::new(0.0, 1.5, 2.0), 0.1), 1.0);
}

#[test]
fn a_key_opens_its_door_and_the_door_lets_you_through() {
    let mut door = thing(
        "gate",
        Vec3::Z * -4.0,
        Vec3::ONE,
        Quat::IDENTITY,
        json!({ "Door": { "opens_on": "key" } }),
    );
    door["children"] = json!([1]);
    let mut leaf = solid("leaf", Vec3::Y * 1.5, Vec3::new(4.0, 1.5, 0.1), Quat::IDENTITY);
    leaf["child"] = json!(true);
    let key = thing(
        "key",
        Vec3::new(3.0, 1.0, 0.0),
        Vec3::ONE,
        Quat::IDENTITY,
        json!({ "Item": { "event": "key" } }),
    );
    let mut live = Live::new(level(vec![door, leaf, key]));
    let mut run = |w: &mut Walker, stick: Vec2| {
        let mut all = vec![];
        for _ in 0..90 {
            w.step(&live.level, stick, false, false);
            all.extend(live.step(w.pos));
        }
        all
    };
    let mut w = Walker::new(Vec3::ZERO, Vec2::NEG_Y);
    assert_eq!(run(&mut w, Vec2::NEG_Y), vec![]);
    assert!(w.pos.z > -4.0, "through a shut door");
    w.pos = Vec3::new(1.0, 0.0, 0.0);
    let news = run(&mut w, Vec2::X * 0.4);
    assert_eq!(
        news,
        [News::Taken("key".into()), News::Event("key".into()), News::Opened("gate".into())]
    );
    w.pos = Vec3::ZERO;
    run(&mut w, Vec2::NEG_Y);
    assert!(w.pos.z < -6.0, "stopped by an open door at {}", w.pos);
    live.shut("key");
    assert!(live.level.solids.iter().all(|s| !s.gone));
}

#[test]
fn zones_speak_once_each_time_you_come_in() {
    let zone = |once: bool| {
        let z = json!({ "Zone": { "event": "here", "once": once } });
        let mut live = Live::new(level(vec![thing("zone", Vec3::Y, Vec3::ONE, Quat::from_rotation_y(0.3), z)]));
        let mut n = 0;
        for i in 0..100 {
            let x = if i / 20 % 2 == 0 { 5.0 } else { 0.0 };
            n += live.step(Vec3::X * x).len();
        }
        n
    };
    assert_eq!((zone(false), zone(true)), (2, 1));
}

#[test]
fn moving_a_level_moves_all_of_it() {
    let nodes = vec![
        solid("turned", Vec3::new(6.0, 1.0, 2.0), Vec3::ONE, Quat::from_rotation_y(0.5)),
        thing("start", Vec3::new(2.0, 0.0, 0.0), Vec3::ONE, Quat::IDENTITY, json!({ "Spot": {} })),
    ];
    let still = level(nodes.clone());
    let mut live = Live::new(level(nodes));
    let by = live.centre(Vec3::new(3.0, 1.0, -7.0));
    assert_eq!(live.level.spot("start"), still.spot("start") + by);
    let (a, b) = (
        walk(&still, Vec3::new(2.0, 0.0, 2.0), Vec2::X, 100),
        walk(&live.level, Vec3::new(2.0, 0.0, 2.0) + by, Vec2::X, 100),
    );
    assert!((a.pos + by).distance(b.pos) < 1e-3, "{} and {}", a.pos + by, b.pos);
}

#[test]
fn lights_come_in_the_units_bevy_counts_in() {
    let light = |i: u32, extras: Value| json!({ "name": "l", "extras": extras, "extensions": { "KHR_lights_punctual": { "light": i } } });
    let l = level(vec![light(0, json!({ "range": 5.0, "shadow": true })), light(1, json!({}))]);
    assert!((l.lights[0].power - 12_566.4).abs() < 1.0 && l.lights[0].range == 5.0 && l.lights[0].shadow);
    assert_eq!(
        (l.lights[1].kind, l.lights[1].power, l.lights[1].dir),
        (LightKind::Sun, 19_000.0, Vec3::NEG_Z)
    );
}

#[test]
fn mistakes_are_found_and_named() {
    let bad = |nodes: Vec<Value>| Level::from_glb("test", &glb(nodes, json!({}))).unwrap().check().join("\n");
    let ok = |name: &str, at: Vec3, parts: Value| thing(name, at, Vec3::ONE, Quat::IDENTITY, parts);
    let start = |at| ok("start", at, json!({ "Spot": {} }));
    assert!(bad(vec![]).contains("nothing to stand on"));
    assert!(bad(vec![floor()]).contains("no spot called start"));
    assert!(bad(vec![floor(), start(Vec3::Y * 9.0)]).contains("you fall 9.0 m"));
    assert!(bad(vec![floor(), start(Vec3::X * 50.0)]).contains("you fall"));
    assert!(bad(vec![floor(), start(Vec3::ZERO), solid("crate", Vec3::Y, Vec3::ONE, Quat::IDENTITY)]).contains("in the way"));
    let with = |t: Value| bad(vec![floor(), start(Vec3::X * 20.0), t]);
    assert!(with(ok("way", Vec3::ZERO, json!({ "Exit": { "level": "nowhere" } }))).contains("\"nowhere\", which is not there"));
    assert!(with(ok("pit", Vec3::ZERO, json!({ "Reset": { "spot": "gone" } }))).contains("no such spot"));
    assert!(with(ok("bell", Vec3::ZERO, json!({ "Zone": {} }))).contains("no event"));
    assert!(with(ok("ring", Vec3::X * 25.0, json!({ "Ring": {} }))).contains("no floor under it"));
    assert!(with(ok("odd", Vec3::ZERO, json!({ "Ring": { "radius": "wide" } }))).contains("cannot be read"));
    assert!(with(solid("sheet", Vec3::ZERO, Vec3::new(1.0, 0.0, 1.0), Quat::IDENTITY)).contains("flat"));
    let post = solid(
        "post",
        Vec3::new(2.0, 1.0, 0.0),
        Vec3::new(0.2, 1.0, 0.2),
        Quat::from_rotation_y(0.4),
    );
    let ring = ok("ring", Vec3::ZERO, json!({ "Ring": { "radius": 8.0 } }));
    assert!(bad(vec![floor(), start(Vec3::X * 20.0), ring, post]).contains("post stands inside the ring"));
}

#[test]
fn a_ring_that_was_won_stays_quiet() {
    let ring = thing("ring", Vec3::ZERO, Vec3::ONE, Quat::IDENTITY, json!({ "Ring": { "radius": 8.0 } }));
    let mut live = Live::new(level(vec![floor(), ring]));
    let rings = |l: &mut Live, at: Vec3| l.step(at).iter().filter(|n| matches!(n, News::Ring(_))).count();
    let away = Vec3::X * 9.0;
    assert_eq!(
        [away, Vec3::ZERO, Vec3::ZERO, away, Vec3::ZERO].map(|p| rings(&mut live, p)),
        [0, 1, 0, 0, 1]
    );
    let i = live.level.things.iter().position(|t| t.name == "ring").unwrap();
    live.won(i);
    assert_eq!([away, Vec3::ZERO].map(|p| rings(&mut live, p)), [0, 0]);
}

#[test]
fn a_broken_file_is_an_error_and_not_a_crash() {
    let good = glb(vec![floor()], json!({}));
    for cut in [0, 3, 11, 19, 40, good.len() - 5] {
        assert!(Level::from_glb("test", &good[..cut]).is_err(), "{cut}");
    }
}

/// Jump at a wall 3.2 m high, push toward it for a while, then hold the stick another way.
fn at_a_wall(solid: Value, turn: f32, more: Vec<Value>, then: Vec2) -> (Walker, bool) {
    let mut nodes = vec![thing(
        "wall",
        Vec3::Y * 1.6,
        Vec3::new(4.0, 1.6, 1.0),
        Quat::from_rotation_y(turn),
        json!({ "Solid": solid }),
    )];
    nodes.extend(more);
    let l = level(nodes);
    let mut w = Walker::new(Vec3::new(0.0, 0.0, 2.0), Vec2::NEG_Y);
    let mut hung = false;
    for i in 0..150 {
        let stick = if hung { then } else { Vec2::NEG_Y };
        w.step(&l, stick, i == 0, true);
        assert!(w.pos.is_finite());
        hung |= w.grip.is_some();
        if hung && w.grounded {
            break;
        }
    }
    (w, hung)
}

#[test]
fn you_can_hang_from_an_edge_and_climb_up() {
    for turn in [0.0, 0.3, -0.7] {
        let (w, hung) = at_a_wall(json!({}), turn, vec![], Vec2::NEG_Y);
        assert!(
            hung && w.grounded && (w.pos.y - 3.2).abs() < 0.01,
            "turned {turn}: {hung} {}",
            w.pos
        );
        // Pulling away lets go.
        let (w, hung) = at_a_wall(json!({}), turn, vec![], Vec2::Y);
        assert!(hung && w.pos.y < 0.01, "turned {turn}: {}", w.pos);
        // Waiting is just hanging there.
        let (w, _) = at_a_wall(json!({}), turn, vec![], Vec2::ZERO);
        assert!(w.grip.is_some() && w.pos.y > 1.3 && w.pos.y < 1.6, "turned {turn}: {}", w.pos);
    }
}

#[test]
fn some_edges_cannot_be_hung_from() {
    let no = json!({ "ledge": false });
    assert!(!at_a_wall(no.clone(), 0.0, vec![], Vec2::NEG_Y).1);
    assert!(!at_a_wall(no, 0.3, vec![], Vec2::NEG_Y).1);
    // Nor where there is no room to stand.
    let roof = solid("roof", Vec3::Y * 4.9, Vec3::new(5.0, 0.3, 5.0), Quat::IDENTITY);
    assert!(!at_a_wall(json!({}), 0.0, vec![roof.clone()], Vec2::NEG_Y).1);
    assert!(!at_a_wall(json!({}), 0.3, vec![roof], Vec2::NEG_Y).1);
}

/// Kick off whatever is touched, whenever it is touched, and steer back to it.
#[test]
fn only_facing_walls_can_be_climbed_for_ever() {
    let tall =
        |name: &str, at: Vec3, half: Vec3| thing(name, at + Vec3::Y * 40.0, half.with_y(40.0), Quat::IDENTITY, json!({ "Solid": {} }));
    let top = |walls: Vec<Value>, ways: [Vec2; 2]| {
        let l = level(walls);
        let mut w = Walker::new(Vec3::ZERO, Vec2::X);
        let mut high: f32 = 0.0;
        let mut way = 0;
        for i in 0..600 {
            let kick = w.on_wall() && w.vel.y < 4.0;
            let spare = w.vel.y < -1.0;
            if w.step(&l, ways[way], i % 2 == 0 && (kick || spare || w.grounded), true) && kick {
                way = 1 - way;
            }
            high = high.max(w.pos.y);
        }
        high
    };
    let right = || tall("right", Vec3::X * 2.0, Vec3::new(0.5, 0.0, 4.0));
    let left = tall("left", Vec3::X * -2.0, Vec3::new(0.5, 0.0, 4.0));
    let back = tall("back", Vec3::Z * -2.0, Vec3::new(4.0, 0.0, 0.5));
    let shaft = top(vec![right(), left], [Vec2::X, Vec2::NEG_X]);
    let one = top(vec![right()], [Vec2::X, Vec2::X]);
    let corner = top(vec![right(), back], [Vec2::X, Vec2::NEG_Y]);
    assert!(shaft > 14.0, "a shaft only goes up {shaft}");
    assert!(one < 9.0 && corner < 9.0, "one wall {one}, a corner {corner}");
}

#[test]
fn whoever_has_wings_flies_until_the_ground_is_back() {
    let l = level(vec![solid(
        "wall",
        Vec3::new(12.0, 2.0, 0.0),
        Vec3::new(1.0, 2.0, 8.0),
        Quat::IDENTITY,
    )]);
    // Jump, jump again, and a third time.
    let presses = [0, 20, 40];
    let up = |can: bool| {
        let mut w = walk(&l, Vec3::Y * 0.01, Vec2::ZERO, 5);
        if can {
            w.wings = Wings::up_to(16.0);
        }
        for t in 0..60 {
            let on = presses.iter().any(|p| (*p..p + 8).contains(&t));
            w.step(&l, Vec2::ZERO, presses.contains(&t), on);
        }
        w
    };
    assert!(!up(false).wings.on);
    let mut w = up(true);
    assert!(w.wings.on);
    // Without a hand on anything it stays where it is.
    for _ in 0..60 {
        w.step(&l, Vec2::ZERO, false, false);
    }
    let y = w.pos.y;
    for _ in 0..120 {
        w.step(&l, Vec2::ZERO, false, false);
    }
    assert!((w.pos.y - y).abs() < 0.01 && w.wings.on, "{y} {}", w.pos);
    // Up to where it ends, and over a wall in the way.
    for _ in 0..150 {
        w.step(&l, Vec2::X, false, true);
    }
    assert!((14.0..16.1).contains(&w.pos.y) && w.pos.x > 14.0, "{}", w.pos);
    w.wings.sink = true;
    for _ in 0..240 {
        w.step(&l, Vec2::ZERO, false, false);
    }
    assert!(w.grounded && !w.wings.on && w.pos.y.abs() < 0.01, "{}", w.pos);
}

#[test]
fn a_wall_stops_flying() {
    let l = level(vec![solid(
        "wall",
        Vec3::new(6.0, 5.0, 0.0),
        Vec3::new(1.0, 5.0, 8.0),
        Quat::IDENTITY,
    )]);
    let mut w = Walker::new(Vec3::Y * 2.0, Vec2::X);
    w.grounded = false;
    w.wings = Wings {
        on: true,
        ..Wings::up_to(9.0)
    };
    for _ in 0..120 {
        w.step(&l, Vec2::X, false, false);
    }
    assert!(w.pos.x < 4.75 && w.wings.on && (w.pos.y - 2.0).abs() < 0.01, "{}", w.pos);
}

#[test]
fn a_flight_ends_where_the_level_does() {
    // The floor is 30 m to each side.
    let l = level(vec![]);
    let mut w = Walker::new(Vec3::Y * 3.0, Vec2::X);
    w.grounded = false;
    w.wings = Wings {
        on: true,
        ..Wings::up_to(9.0)
    };
    for _ in 0..400 {
        w.step(&l, Vec2::new(0.8, 0.3), false, false);
    }
    // It goes on along the edge.
    assert!(w.pos.x > 29.0 && w.pos.x < 30.1 && w.pos.z > 15.0 && w.wings.on, "{}", w.pos);
}
