//! Two players with a bad connection between them, in real time, as GGRS goes by the clock. The luck of
//! the network and the players are seeded. All of it runs side by side, so it takes as long as the
//! longest.

use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::stage::Stage;
use dreamland_fight::sum::checksum;
use dreamland_fight::{Arena, Event, Input, Kind, World};
use dreamland_net::rough::{Pipe, Weather, pipe};
use dreamland_net::round::AHEAD;
use dreamland_net::talk::{Hello, Talk};
use dreamland_net::{End, How, Wire};
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

const INTRO: u32 = 30;

struct Player {
    talk: Talk,
    bot: Bot,
    next: Duration,
    /// Seconds between two ticks: no two clocks are the same.
    pace: f64,
    /// What this player has been shown, less what was taken back.
    shown: Tally,
    undone: u32,
}

/// How often each thing happened to each fighter.
type Tally = BTreeMap<String, i32>;

fn count(t: &mut Tally, e: &Event, n: i32) {
    let what = match e {
        Event::Fighter { who, cue } => format!("{who} {cue:?}").split(['(', '{']).next().unwrap().trim().to_string(),
        Event::Hit { who, .. } => format!("{who} hit"),
        Event::Block { who, .. } => format!("{who} block"),
        Event::ShieldBreak { who } => format!("{who} broken"),
        Event::Grab { who, .. } => format!("{who} grabbed"),
        Event::Ko { who, .. } => format!("{who} out"),
        Event::Fizzle { .. } => "fizzle".into(),
        Event::Over { .. } => "over".into(),
    };
    *t.entry(what.clone()).or_default() += n;
    t.retain(|_, n| *n != 0);
}

struct Pair {
    players: [Player; 2],
    pipes: [Pipe; 2],
    start: Instant,
}

impl Pair {
    fn new(weather: Weather, seed: u64) -> Self {
        let pipes = pipe(weather, seed);
        let players = [0, 1].map(|i| Player {
            talk: Talk::new(Box::new(pipes[i].clone()), i, INTRO),
            bot: Bot::new(Level::Hard, seed as u32 * 2 + i as u32),
            next: Duration::from_millis(i as u64 * 7),
            pace: if i == 0 { 1.0 / 60.0 } else { 1.0 / 59.4 },
            shown: Tally::new(),
            undone: 0,
        });
        Self {
            players,
            pipes,
            start: Instant::now(),
        }
    }

    /// Ticks both, each by its own clock, until this is so.
    fn run(&mut self, secs: f64, play: bool, mut done: impl FnMut(&mut [Player; 2]) -> bool) -> bool {
        let end = self.start.elapsed() + Duration::from_secs_f64(secs);
        while self.start.elapsed() < end {
            let now = self.start.elapsed();
            for (i, p) in self.players.iter_mut().enumerate() {
                if now < p.next {
                    continue;
                }
                p.next = (p.next + Duration::from_secs_f64(p.pace)).max(now.saturating_sub(Duration::from_millis(50)));
                // A player reacts to what is on their own screen, guesses and all.
                let input = match p.talk.round() {
                    Some(r) if play && r.frame >= INTRO => p.bot.act(&r.state.world, i),
                    _ => Input::default(),
                };
                let news = p.talk.tick(input).news;
                news.show.iter().for_each(|e| count(&mut p.shown, e, 1));
                news.undo.iter().for_each(|e| count(&mut p.shown, e, -1));
                p.undone += news.undo.len() as u32;
            }
            if done(&mut self.players) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        false
    }

    fn meet(&mut self, kinds: [Kind; 2]) {
        assert!(self.run(20.0, false, |p| p.iter().all(|p| p.talk.met())), "they never met");
        for (p, k) in self.players.iter_mut().zip(kinds) {
            p.talk.get_ready(k);
        }
        assert!(self.run(20.0, false, |p| p.iter().all(|p| p.talk.round().is_some())), "no round");
        for p in &mut self.players {
            p.talk.round_mut().unwrap().sums = Some(vec![]);
        }
    }

    /// Both sides agree on every frame, and with a plain run of the same inputs.
    fn agree(&mut self, what: &str) -> [dreamland_net::round::Stats; 2] {
        // Hands off, until what is on both screens is certain.
        let from = self.players.iter().map(|p| p.talk.round().unwrap().frame).max().unwrap();
        let settled = self.run(60.0, false, |p| {
            p.iter().all(|p| p.talk.round().is_some_and(|r| r.sure().min(r.frame) > from + 90))
        });
        assert!(settled, "{what}: they did not go on");
        let rounds = self.players.each_ref().map(|p| p.talk.round().unwrap());
        let [a, b] = &rounds;
        assert_eq!((a.desync(), b.desync()), (None, None), "{what}");
        let sure = a.sure().min(b.sure()) as usize;
        let [sa, sb] = [a, b].map(|r| r.sums.clone().unwrap());
        for f in 0..sure {
            assert_eq!(sa[f], sb[f], "{what}: frame {f}");
        }
        assert!(a.replay().frames.iter().zip(&b.replay().frames).all(|(a, b)| a == b), "{what}");
        for (r, p) in [a, b].into_iter().zip(&self.players) {
            let mut truth = Tally::new();
            // A lost stock is only shown once it is certain, so one in the last few frames may still wait.
            let mut waits = Tally::new();
            // Without any rollback. Past the end of the replay nobody presses anything.
            let replay = r.replay();
            let mut plain = World::at(replay.arena.clone(), replay.kinds);
            let mut over = 0;
            for f in 0..r.frame {
                over += u32::from(plain.winner.is_some());
                plain.step(replay.frames.get(f as usize).copied().unwrap_or_default());
                for e in &plain.events {
                    count(&mut truth, e, 1);
                    let grave = matches!(e, Event::Ko { .. } | Event::Over { .. });
                    if grave && f + AHEAD as u32 >= r.frame {
                        count(&mut waits, e, 1);
                    }
                }
                if (f as usize) < sure {
                    let state = dreamland_net::round::State {
                        world: plain.clone(),
                        over,
                    };
                    assert_eq!(checksum(&state), sa[f as usize], "{what}: frame {f} of the plain run");
                }
            }
            assert!(plain == r.state.world, "{what}: the whole state after {} frames", r.frame);
            // Nothing was shown twice, left out, or left standing though it never happened.
            if p.shown != truth {
                waits.iter().for_each(|(e, n)| *truth.entry(e.clone()).or_default() -= n);
                truth.retain(|_, n| *n != 0);
            }
            assert_eq!(p.shown, truth, "{what}: what was shown, {waits:?} waiting");
        }
        rounds.map(|r| r.stats)
    }
}

const fn weather(delay: f32, jitter: f32, loss: f32, twice: f32) -> Weather {
    Weather {
        delay,
        jitter,
        loss,
        twice,
    }
}

/// From next door to the other side of the world over bad wireless.
const SKIES: [(&str, Weather); 7] = [
    ("same house", weather(1.0, 1.0, 0.0, 0.0)),
    ("same town", weather(12.0, 4.0, 0.2, 0.0)),
    ("same country", weather(30.0, 10.0, 1.0, 1.0)),
    ("across the sea", weather(60.0, 15.0, 2.0, 1.0)),
    ("bad wireless", weather(40.0, 60.0, 8.0, 3.0)),
    ("far and bad", weather(110.0, 60.0, 12.0, 5.0)),
    ("hopeless", weather(180.0, 120.0, 25.0, 10.0)),
];

#[test]
fn both_sides_play_the_same_fight() {
    const KINDS: [Kind; 3] = [Kind::Third, Kind::Robot, Kind::Flyer];
    std::thread::scope(|s| {
        for (n, (name, sky)) in SKIES.into_iter().enumerate() {
            for seed in 0..3u64 {
                s.spawn(move || {
                    let mut p = Pair::new(sky, n as u64 * 10 + seed);
                    p.meet([KINDS[(n + seed as usize) % 3], KINDS[(n * 2 + seed as usize) % 3]]);
                    p.run(25.0, true, |_| false);
                    let what = format!("{name}, seed {seed}");
                    let frames = p.players[0].talk.round().unwrap().frame;
                    let [a, b] = p.agree(&what);
                    println!(
                        "{what:24} {frames:5} frames  ping {:3}  again {:4}+{:4}  deepest {}  waited {}+{}  lost {}  taken back {}+{} of {}",
                        a.ping,
                        a.again,
                        b.again,
                        a.deepest.max(b.deepest),
                        a.waited,
                        b.waited,
                        p.pipes[0].lost(),
                        p.players[0].undone,
                        p.players[1].undone,
                        p.players[0].shown.values().sum::<i32>(),
                    );
                    assert!(frames > 300, "{what}: hardly moved");
                    if sky.delay >= 60.0 {
                        assert!(a.again + b.again > 100, "{what}: this does not test any rollback");
                    }
                });
            }
        }
    });
}

/// The test above would notice, and so do the players: a last digit in something nobody can see.
#[test]
fn games_that_come_apart_are_stopped() {
    std::thread::scope(|s| {
        for sky in [SKIES[0], SKIES[2], SKIES[5]] {
            s.spawn(move || come_apart(sky));
        }
    });
}

fn come_apart((name, sky): (&str, Weather)) {
    let mut p = Pair::new(sky, 5);
    p.meet([Kind::Third, Kind::Robot]);
    let spoil = |on: bool, p: &mut Pair, secs| {
        p.run(secs, true, |p| {
            let r = p[1].talk.round_mut().unwrap();
            let e = &mut r.state.world.fighters[0].energy;
            // Rolled back and spoiled again, so do it all the time.
            if on && r.frame > 400 {
                *e = e.next_up();
            }
            p.iter().all(|p| p.talk.end().is_some())
        })
    };
    assert!(!spoil(false, &mut p, 6.0), "{name}: nothing was wrong yet");
    assert!(spoil(true, &mut p, 10.0), "{name}: nobody noticed");
    for p in &p.players {
        assert!(
            matches!(p.talk.end(), Some(End::Apart { frame }) if frame > 300),
            "{:?}",
            p.talk.end()
        );
    }
    let sums = [0, 1].map(|i| p.players[i].talk.round().unwrap().sums.clone().unwrap());
    let first = sums[0].iter().zip(&sums[1]).position(|(a, b)| a != b);
    assert!(first.is_some(), "the checksums of the test see it too");
}

#[test]
fn a_whole_evening() {
    let mut p = Pair::new(SKIES[3].1, 77);
    p.meet([Kind::Third, Kind::Third]);
    p.run(4.0, true, |_| false);
    // One stops the fight, and it stops for both, at nearly the same frame.
    p.players[1].talk.pause(true);
    assert!(p.run(2.0, true, |p| p.iter().all(|p| p.talk.paused())));
    let at = |p: &Pair| [0, 1].map(|i| p.players[i].talk.round().unwrap().frame);
    let was = at(&p);
    p.run(1.5, true, |_| false);
    assert_eq!(at(&p), was, "it goes on while paused");
    // Both press at once, one to go on and one to stop again: they still agree on what is so.
    p.players[0].talk.pause(false);
    p.players[1].talk.pause(false);
    p.players[1].talk.pause(true);
    p.run(1.0, true, |_| false);
    assert_eq!(p.players[0].talk.paused(), p.players[1].talk.paused());
    p.players[0].talk.pause(false);
    p.run(2.0, true, |_| false);
    p.agree("after a pause");

    // Another one, as somebody else. Late packets of the first must not get into it.
    p.players[0].talk.get_ready(Kind::Flyer);
    p.run(1.0, true, |_| false);
    assert!(p.players[1].talk.number() == 1 && p.players[1].talk.ready()[0] == Some(Kind::Flyer));
    p.players[1].talk.get_ready(Kind::Robot);
    assert!(p.run(3.0, true, |p| {
        p.iter().all(|p| p.talk.number() == 2 && p.talk.round().unwrap().frame > 60)
    }));
    let w = &p.players[1].talk.round().unwrap().state.world;
    assert_eq!(w.fighters.each_ref().map(|f| f.kind), [Kind::Flyer, Kind::Robot]);

    // And one somewhere else.
    p.players[0].talk.choose("small");
    let small = |radius| {
        let s = Stage {
            radius,
            ..Stage::clone(&Arena::floating())
        };
        Some(Arena::from(s))
    };
    assert!(p.run(2.0, true, |p| p[1].talk.wants() && p[1].talk.stage() == "small"));
    p.players[1].talk.choose("mine");
    assert_eq!(p.players[1].talk.stage(), "small", "only one of them chooses");
    p.players[0].talk.load(small(9.0));
    for i in [0, 1] {
        p.players[i].talk.get_ready(Kind::Third);
    }
    p.run(1.0, true, |_| false);
    assert!(p.players.iter().all(|p| p.talk.number() == 2), "one of them has no stage yet");
    // Another version of it, or none at all: that must not begin either.
    p.players[1].talk.load(small(9.1));
    assert!(p.run(2.0, true, |p| p.iter().all(|p| p.talk.same() == Some(false))));
    assert!(p.players.iter().all(|p| p.talk.number() == 2 && p.talk.ready()[0].is_none()));
    p.players[0].talk.choose("none");
    p.players[0].talk.load(small(8.0));
    assert!(p.run(2.0, true, |p| p[1].talk.wants()));
    p.players[1].talk.load(None);
    assert!(p.run(2.0, true, |p| p.iter().all(|p| p.talk.same() == Some(false))));
    p.players[0].talk.choose("small");
    p.players[0].talk.load(small(9.0));
    p.players[0].talk.get_ready(Kind::Third);
    assert!(p.run(2.0, true, |p| p[1].talk.wants()));
    p.players[1].talk.load(small(9.0));
    assert!(p.run(3.0, true, |p| p.iter().all(|p| p.talk.number() == 3)));
    for p in &mut p.players {
        (p.shown, p.undone) = (Tally::new(), 0);
        p.talk.round_mut().unwrap().sums = Some(vec![]);
    }
    p.run(6.0, true, |_| false);
    p.agree("on another stage");
    assert_eq!(p.players[1].talk.round().unwrap().replay().arena.radius, 9.0);

    p.players[0].talk.bye();
    assert!(p.run(3.0, true, |p| p[1].talk.end().is_some()));
    assert_eq!(p.players[1].talk.end(), Some(End::Left));
}

#[test]
fn a_dead_line_ends_it() {
    let mut p = Pair::new(SKIES[1].1, 9);
    p.meet([Kind::Third, Kind::Robot]);
    p.run(2.0, true, |_| false);
    p.pipes[0].cut();
    assert!(
        p.run(5.0, true, |p| p.iter().all(|p| p.talk.waiting())),
        "they do not say that they wait"
    );
    assert!(p.players.iter().all(|p| p.talk.end().is_none()), "given up too early");
    assert!(p.run(12.0, true, |p| p.iter().all(|p| p.talk.end() == Some(End::Lost))));
}

#[test]
fn other_versions_are_refused() {
    let ours = Hello::ours(INTRO);
    let theirs = [
        Hello { version: 200, ..ours },
        Hello { rules: 3, ..ours },
        Hello { probe: 1, ..ours },
    ];
    for (theirs, newer) in theirs.into_iter().zip([true, false, false]) {
        let pipes = pipe(SKIES[0].1, 1);
        let mut a = Talk::new(Box::new(pipes[0].clone()), 0, INTRO);
        let mut b = Talk::with(Box::new(pipes[1].clone()), 1, INTRO, theirs);
        std::thread::sleep(Duration::from_millis(30));
        a.poll();
        b.poll();
        assert_eq!(a.end(), Some(End::Version { newer }));
        assert!(matches!(b.end(), Some(End::Version { .. })));
        a.get_ready(Kind::Third);
        assert_eq!(a.ready(), [None; 2]);
    }
}

#[test]
fn nonsense_does_no_harm() {
    let pipes = pipe(SKIES[0].1, 3);
    let mut a = Talk::new(Box::new(pipes[0].clone()), 0, INTRO);
    let mut b = pipes[1].clone();
    // A stranger who says nothing we know.
    b.send(How::Sure, vec![1, 2, 3]);
    std::thread::sleep(Duration::from_millis(30));
    a.poll();
    assert_eq!(a.end(), Some(End::Version { newer: false }));

    let mut p = Pair::new(SKIES[0].1, 4);
    p.meet([Kind::Third, Kind::Robot]);
    let mut rand = 7u32;
    for n in 0..4000u32 {
        rand = rand.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let mut junk: Vec<u8> = (0..rand % 40).map(|k| (rand >> (k % 24)) as u8 ^ k as u8).collect();
        if n.is_multiple_of(2) {
            junk.insert(0, 1); // the number of this round
        }
        p.pipes[0].send(How::Fast, junk);
        if n.is_multiple_of(40) {
            p.run(0.05, true, |_| false);
        }
    }
    p.agree("with junk in between");
}
