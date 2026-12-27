//! Bots against each other, to see how the numbers in `data/` play out:
//!
//!   ./dev cargo run --release -p dreamland-fight --example balance [matches] [ball]
//!
//! With a name (`robot`, `flyer`, `ball`) at the end that one takes the third's place.

use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::fighter::Cue;
use dreamland_fight::{Event, Kind, World};

const PAIRS: [(Level, Level); 4] = [
    (Level::Easy, Level::Easy),
    (Level::Normal, Level::Normal),
    (Level::Hard, Level::Hard),
    (Level::Hard, Level::Easy),
];

fn main() {
    let n: u32 = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(300);
    let me = match std::env::args().nth(2).as_deref() {
        Some("robot") => Kind::Robot,
        Some("flyer") => Kind::Flyer,
        Some("ball") => Kind::Ball,
        _ => Kind::Third,
    };
    // Every pairing on its own thread.
    std::thread::scope(|s| {
        let all: Vec<_> = Kind::ALL
            .into_iter()
            .flat_map(|foe| PAIRS.map(|(mine, theirs)| s.spawn(move || play(n, [me, foe], mine, theirs))))
            .collect();
        for t in all {
            println!("{}", t.join().unwrap());
        }
    });
}

fn play(n: u32, kinds: [Kind; 2], mine: Level, theirs: Level) -> String {
    let [me, foe] = kinds;
    let (mut wins, mut done, mut time, mut hits, mut blocks) = (0, 0, 0, [0; 2], 0);
    // Swings, and time when nobody has touched anybody for five seconds.
    let (mut swings, mut dull, mut touch) = ([0; 2], 0, 0);
    // Strings of two hits or more, all their hits, and the longest, by each.
    let (mut strings, mut links, mut longest) = ([0u32; 2], [0u32; 2], [0; 2]);
    // Blackouts of the third: empty, and overcharged.
    let mut out = [0; 2];
    // Stocks lost, those lost long after the last hit, and the damage they had.
    let (mut lost, mut fell, mut hurt) = ([0; 2], [0; 2], [0.0; 2]);
    for seed in 0..n {
        let mut w = World::new(kinds);
        let mut bots = [Bot::new(mine, seed * 2 + 1), Bot::new(theirs, seed * 2 + 90_001)];
        let mut last = [0; 2];
        while w.winner.is_none() && w.time < 60 * 60 * 5 {
            let percent = w.fighters.each_ref().map(|f| f.percent);
            let inputs = [bots[0].act(&w, 0), bots[1].act(&w, 1)];
            w.step(inputs);
            for (n, f) in swings.iter_mut().zip(&w.fighters) {
                *n += u32::from(f.frame == 1 && f.hitlag == 0 && f.move_data().is_some());
            }
            if w.time < touch
                || w.events
                    .iter()
                    .any(|e| matches!(e, Event::Hit { .. } | Event::Block { .. } | Event::Ko { .. }))
            {
                touch = w.time;
            }
            dull += u32::from(w.time - touch > 300);
            for e in &w.events {
                match e {
                    Event::Hit { by, who, strung, .. } => {
                        strings[*by] += u32::from(*strung == 2);
                        links[*by] += u32::from(*strung > 1) + u32::from(*strung == 2);
                        longest[*by] = longest[*by].max(*strung);
                        hits[*by] += 1;
                        last[*who] = w.time;
                    }
                    Event::Ko { who, .. } => {
                        lost[*who] += 1;
                        fell[*who] += u32::from(w.time - last[*who] > 150);
                        hurt[*who] += percent[*who];
                    }
                    Event::Block { .. } => blocks += 1,
                    Event::Fighter {
                        who: 0,
                        cue: Cue::Blackout { over },
                    } => out[usize::from(*over)] += 1,
                    _ => {}
                }
            }
        }
        time += w.time;
        done += u32::from(w.winner.is_some());
        wins += u32::from(w.winner == Some(0));
    }
    let share = |i: usize| (100.0 * fell[i] as f32 / lost[i].max(1) as f32, hurt[i] / lost[i].max(1) as f32);
    let each = |x: u32| x as f32 / n as f32;
    format!(
        "{me:?} {mine:?} vs {foe:?} {theirs:?}: wins {:.0}% of {done}, {:.0} s, stocks lost {:.1} to {:.1}, hits {:.0} to {:.0}, blocks {:.0}, \
         falls {:.0}% / {:.0}%, dies at {:.0} / {:.0}, blackouts {:.1} empty {:.1} over, \
         combos {:.1} of {:.1} up to {} / {:.1} of {:.1} up to {}, swings that hit {:.0}% / {:.0}%, dull {:.0}% of the time",
        100.0 * wins as f32 / done.max(1) as f32,
        each(time) / 60.0,
        each(lost[0]),
        each(lost[1]),
        each(hits[0]),
        each(hits[1]),
        each(blocks),
        share(0).0,
        share(1).0,
        share(0).1,
        share(1).1,
        each(out[0]),
        each(out[1]),
        each(strings[0]),
        links[0] as f32 / strings[0].max(1) as f32,
        longest[0],
        each(strings[1]),
        links[1] as f32 / strings[1].max(1) as f32,
        longest[1],
        100.0 * hits[0] as f32 / swings[0].max(1) as f32,
        100.0 * hits[1] as f32 / swings[1].max(1) as f32,
        100.0 * dull as f32 / time.max(1) as f32,
    )
}
