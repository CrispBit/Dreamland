use dreamland_fight::num::Trig;
use dreamland_fight::shape::Solid;
use dreamland_fight::{Arena, Input, Kind, Replay, Vec3, World};
use proptest::prelude::{Strategy, any, prop, prop_assert, prop_assert_eq, proptest};
use proptest::test_runner::{Config, RngSeed};

fn input() -> impl Strategy<Value = Input> {
    (any::<[i8; 2]>(), any::<[i8; 2]>(), any::<u8>()).prop_map(|(stick, cstick, buttons)| Input { stick, cstick, buttons })
}

fn replay() -> impl Strategy<Value = Replay> {
    let kinds = prop::array::uniform2(prop::sample::select(&Kind::ALL[..]));
    let presses = prop::collection::vec(([input(), input()], 1..=10usize), 0..20);
    (kinds, presses).prop_map(|(kinds, presses)| {
        let mut r = Replay::new(Arena::floating(), kinds);
        for (pair, ticks) in presses {
            r.frames.extend(std::iter::repeat_n(pair, ticks));
        }
        r
    })
}

proptest! {
    #![proptest_config(Config { rng_seed: RngSeed::Fixed(731), ..Config::default() })]

    #[test]
    fn playback_matches_every_frame(r in replay()) {
        let back = Replay::from_bytes(&r.to_bytes()).unwrap();
        prop_assert_eq!(&back, &r);
        let mut live = World::at(r.arena, r.kinds);
        let mut frames = r.frames.into_iter();
        let end = back.play(|w| {
            live.step(frames.next().unwrap());
            assert!(live == *w, "replay drifted on frame {}", w.time);
        });
        prop_assert!(frames.next().is_none());
        prop_assert_eq!(end, live);
    }

    #[test]
    fn incomplete_or_extra_frames_are_rejected(r in replay(), cut in any::<usize>()) {
        let mut bytes = r.to_bytes();
        prop_assert!(Replay::from_bytes(&bytes[..cut % bytes.len()]).is_none());
        prop_assert!(Replay::from_bytes(&bytes[..bytes.len() - 1]).is_none());
        bytes.extend([0; 10]);
        prop_assert!(Replay::from_bytes(&bytes).is_none());
    }

    #[test]
    fn a_sweep_hits_at_the_first_contact(
        angle in -std::f32::consts::PI..std::f32::consts::PI,
        reach in 0.05f32..0.8,
        radius in 0.05f32..0.8,
        before in 0.01f32..8.0,
        after in 0.01f32..8.0,
    ) {
        let post = Solid::round(-Vec3::Y, Vec3::Y, radius);
        let (s, c) = angle.both();
        let dir = Vec3::new(c, 0.0, s);
        let half = dir.cross(Vec3::Y) * 0.4;
        let segment = |offset: f32| [dir * offset - half, dir * offset + half];
        let start = before + reach + radius;
        let end = after + reach + radius;
        let (t, point) = post.swept(segment(-start), segment(end), reach).unwrap();
        prop_assert!((t * (start + end) - before).abs() < 1e-3);
        prop_assert!(point.distance(-dir * radius) < 1e-3);
    }
}

#[test]
fn unknown_replay_format_is_rejected() {
    assert!(Replay::from_bytes(b"nope").is_none());
}
