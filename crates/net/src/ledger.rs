//! What the player has been shown of a past that may still change. A rollback plays the last few frames
//! again, and most of what happens in them has been seen and heard already.

use dreamland_fight::Event;
use dreamland_fight::fighter::Cue;
use std::mem::discriminant;

/// The same thing this many frames earlier or later is still the same thing.
const NEAR: u32 = 8;
/// Something that is gone may turn up again a moment later, so wait this long before taking it back.
const PATIENCE: u32 = 3;

struct Shown {
    frame: u32,
    event: Event,
    /// Since when it is not true any more.
    gone: Option<u32>,
}

#[derive(Default)]
pub struct Ledger {
    shown: Vec<Shown>,
    /// Not to be taken back, so they wait until they are certain.
    later: Vec<(u32, Event)>,
}

/// What to do about it.
#[derive(Default, Debug, PartialEq)]
pub struct News {
    pub show: Vec<Event>,
    /// These were shown, and never happened.
    pub undo: Vec<Event>,
}

/// Too big to take back: a stock, and the end.
fn grave(e: &Event) -> bool {
    matches!(e, Event::Ko { .. } | Event::Over { .. })
}

/// Whether two events are one, seen a little differently.
fn same(a: &Event, b: &Event) -> bool {
    match (a, b) {
        (Event::Fighter { who, cue }, Event::Fighter { who: w, cue: c }) => {
            who == w
                && match (cue, c) {
                    (Cue::Swing(m), Cue::Swing(n)) => m == n,
                    _ => discriminant(cue) == discriminant(c),
                }
        }
        (Event::Hit { who, .. }, Event::Hit { who: w, .. })
        | (Event::Block { who, .. }, Event::Block { who: w, .. })
        | (Event::ShieldBreak { who }, Event::ShieldBreak { who: w })
        | (Event::Grab { who, .. }, Event::Grab { who: w, .. })
        | (Event::Ko { who, .. }, Event::Ko { who: w, .. }) => who == w,
        (Event::Fizzle { .. }, Event::Fizzle { .. }) | (Event::Over { .. }, Event::Over { .. }) => true,
        _ => false,
    }
}

impl Ledger {
    /// Frames after `since` were played, some of them again, up to `now`, and these events were in them.
    /// Nothing up to `sure` can change any more.
    pub fn note(&mut self, since: u32, now: u32, sure: u32, events: Vec<(u32, Event)>) -> News {
        let mut news = News::default();
        self.later.retain(|(f, _)| *f <= since);
        for s in &mut self.shown {
            if s.frame > since && s.gone.is_none() {
                s.gone = Some(now);
            }
        }
        for (frame, event) in events {
            if grave(&event) {
                self.later.push((frame, event));
                continue;
            }
            let old = self
                .shown
                .iter_mut()
                .filter(|s| s.gone.is_some() && s.frame.abs_diff(frame) <= NEAR && same(&s.event, &event))
                .min_by_key(|s| s.frame.abs_diff(frame));
            match old {
                Some(s) => (s.frame, s.gone) = (frame, None),
                None => {
                    news.show.push(event);
                    self.shown.push(Shown { frame, event, gone: None });
                }
            }
        }
        self.later.retain(|(f, e)| {
            if *f <= sure {
                news.show.push(*e);
            }
            *f > sure
        });
        self.shown.retain(|s| match s.gone {
            Some(g) if now >= g + PATIENCE => {
                news.undo.push(s.event);
                false
            }
            Some(_) => true,
            None => s.frame > sure,
        });
        news
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_fight::{Move, Vec3};

    fn hit(who: usize) -> Event {
        Event::Hit {
            by: 1 - who,
            who,
            at: Vec3::ZERO,
            damage: 5.0,
            knock: 50.0,
            away: Vec3::X,
            lag: 5,
            electric: false,
            strung: 1,
        }
    }

    fn cue(cue: Cue) -> Event {
        Event::Fighter { who: 0, cue }
    }

    fn news(show: &[Event], undo: &[Event]) -> News {
        News {
            show: show.to_vec(),
            undo: undo.to_vec(),
        }
    }

    #[test]
    fn a_hit_that_stays_is_shown_once() {
        let mut l = Ledger::default();
        assert_eq!(l.note(9, 10, 4, vec![(10, hit(0))]), news(&[hit(0)], &[]));
        // Rolled back over it twice, and it lands a frame later the second time.
        assert_eq!(l.note(7, 11, 7, vec![(10, hit(0))]), news(&[], &[]));
        assert_eq!(l.note(8, 12, 8, vec![(11, hit(0))]), news(&[], &[]));
        for now in 13..40 {
            assert_eq!(l.note(now - 1, now, now - 2, vec![]), News::default());
        }
        assert!(l.shown.is_empty(), "it is certain, so there is nothing left to remember");
    }

    #[test]
    fn a_hit_that_never_was_is_taken_back() {
        let mut l = Ledger::default();
        l.note(9, 10, 4, vec![(10, hit(0))]);
        let block = Event::Block {
            who: 0,
            at: Vec3::ZERO,
            perfect: false,
        };
        assert_eq!(l.note(8, 11, 8, vec![(10, block)]), news(&[block], &[]));
        assert_eq!(l.note(11, 12, 9, vec![]), News::default());
        assert_eq!(l.note(12, 13, 10, vec![]), News::default());
        assert_eq!(l.note(13, 14, 11, vec![]), news(&[], &[hit(0)]));
        assert_eq!(l.note(14, 15, 12, vec![]), News::default());
    }

    #[test]
    fn what_comes_a_moment_later_is_not_played_again() {
        let mut l = Ledger::default();
        l.note(9, 10, 4, vec![(10, cue(Cue::Jump))]);
        // Now the jump is not in the frames so far, but it is in the next.
        assert_eq!(l.note(8, 10, 8, vec![]), News::default());
        assert_eq!(l.note(10, 11, 9, vec![(11, cue(Cue::Jump))]), News::default());
        for now in 12..30 {
            assert_eq!(l.note(now - 1, now, now - 2, vec![]), News::default());
        }
    }

    #[test]
    fn two_blows_are_two_blows() {
        let mut l = Ledger::default();
        // Both sides hit at once, then again: nothing was rolled back, so nothing is a repeat.
        assert_eq!(l.note(9, 10, 9, vec![(10, hit(0)), (10, hit(1))]).show.len(), 2);
        assert_eq!(l.note(12, 13, 9, vec![(13, hit(0))]).show.len(), 1);
        // Both of the first one's are in the frames again, and stay two.
        assert_eq!(l.note(9, 14, 9, vec![(10, hit(0)), (10, hit(1)), (13, hit(0))]), News::default());
        let swings = [cue(Cue::Swing(Move::Jab1)), cue(Cue::Swing(Move::Jab2))];
        assert_eq!(l.note(14, 15, 9, swings.map(|s| (15, s)).to_vec()).show.len(), 2);
    }

    #[test]
    fn a_lost_stock_waits_until_it_is_certain() {
        let mut l = Ledger::default();
        let ko = Event::Ko { who: 1, at: Vec3::ZERO };
        assert_eq!(l.note(9, 10, 5, vec![(10, ko)]), News::default());
        // Saved after all, and lost two frames later.
        assert_eq!(l.note(8, 11, 8, vec![]), News::default());
        assert_eq!(l.note(11, 12, 10, vec![(12, ko)]), News::default());
        assert_eq!(l.note(12, 13, 12, vec![]), news(&[ko], &[]));
        assert_eq!(l.note(13, 14, 13, vec![]), News::default());
    }
}
