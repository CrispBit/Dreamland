//! One fight between two machines, with rollback. Each side plays on with a guess at what the other is
//! pressing, and plays the last few frames again when the guess was wrong. GGRS keeps the inputs, the
//! guesses and the saved states, and compares checksums. Here is what it needs to know about our fight.

use crate::ledger::{Ledger, News};
use dreamland_fight::sum::checksum;
use dreamland_fight::{Arena, Input, Kind, Replay, World, button as b};
use ggrs::{
    DesyncDetection, GgrsError, GgrsEvent, GgrsRequest, Message, NonBlockingSocket, P2PSession, PlayerType, PredictRepeatLast,
    SessionBuilder, SessionState,
};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Our own presses count this many frames later. The rest of the way to the other side is hidden by
/// guessing: a press should feel as it does offline.
pub const DELAY: usize = 1;
/// The most frames to guess ahead. Then the fight waits.
pub const AHEAD: usize = 8;
/// Frames between two checksums that are compared.
const CHECK: u32 = 10;
/// Frames between two waits of one frame, for whoever is ahead.
const EASE: u32 = 15;

/// Everything that a rollback brings back.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct State {
    pub world: World,
    /// Frames since somebody won.
    pub over: u32,
}

impl State {
    fn step(&mut self, frame: u32, intro: u32, inputs: [Input; 2]) -> [Input; 2] {
        // Before GO and after the end nobody can do anything.
        let still = frame < intro || self.world.winner.is_some();
        let inputs = if still { Default::default() } else { inputs };
        self.over += u32::from(self.world.winner.is_some());
        self.world.step(inputs);
        inputs
    }
}

fn carry(kept: Input, next: Input) -> Input {
    let attacking = |i: Input| i.held(b::ATTACK | b::SPECIAL) || Input::c_active(i.cstick());
    let aim = if attacking(kept) && !attacking(next) { kept } else { next };
    Input {
        buttons: aim.buttons | (kept.buttons | next.buttons) & !(b::ATTACK | b::SPECIAL | b::TILT),
        ..aim
    }
}

struct Rules;

impl ggrs::Config for Rules {
    type Input = Input;
    type InputPredictor = PredictRepeatLast;
    type State = State;
    type Address = u8;
}

/// What GGRS wants sent, and what came for it.
#[derive(Default)]
struct Post {
    out: Vec<Vec<u8>>,
    come: Vec<Message>,
}

#[derive(Clone, Default)]
struct Mailbox(Arc<Mutex<Post>>);

impl Mailbox {
    fn open<T>(&self, f: impl FnOnce(&mut Post) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl NonBlockingSocket<u8> for Mailbox {
    fn send_to(&mut self, msg: &Message, _: &u8) {
        if let Ok(data) = postcard::to_allocvec(msg) {
            self.open(|p| p.out.push(data));
        }
    }

    fn receive_all_messages(&mut self) -> Vec<(u8, Message)> {
        self.open(|p| p.come.drain(..).map(|m| (0, m)).collect())
    }
}

/// How the connection is doing.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Stats {
    /// There and back, in milliseconds.
    pub ping: u32,
    /// Frames played again so far, the most at once, and how often.
    pub again: u32,
    pub deepest: u32,
    pub times: u32,
    /// Ticks on which the fight had to wait for the other side.
    pub waited: u32,
}

/// What one tick did.
#[derive(Default, Debug)]
pub struct Tick {
    /// The fight moved on. If not, it waits for the other side.
    pub moved: bool,
    /// Frames that were played again.
    pub back: u32,
    pub news: News,
}

pub struct Round {
    session: P2PSession<Rules>,
    post: Mailbox,
    me: usize,
    pub state: State,
    /// Frames played so far.
    pub frame: u32,
    /// Frames before GO.
    pub intro: u32,
    replay: Replay,
    ledger: Ledger,
    /// Pressed on a tick that did not count.
    kept: Input,
    eased: u32,
    /// Ticks in a row without moving on.
    pub stuck: u32,
    pub stats: Stats,
    desync: Option<u32>,
    /// For tests: the checksum after every frame.
    pub sums: Option<Vec<u64>>,
}

impl Round {
    /// `me` is the fighter played here. Both sides have to pass the same of everything else.
    pub fn new(arena: Arena, kinds: [Kind; 2], me: usize, intro: u32) -> Self {
        let post = Mailbox::default();
        let world = World::at(arena.clone(), kinds);
        let replay = Replay::new(arena, kinds);
        let make = || -> Result<_, GgrsError> {
            SessionBuilder::<Rules>::new()
                .with_max_prediction_window(AHEAD)
                .with_input_delay(DELAY)
                .with_desync_detection_mode(DesyncDetection::On { interval: CHECK })
                // `Talk` decides when the other side is lost.
                .with_disconnect_timeout(Duration::from_secs(1 << 20))
                .with_disconnect_notify_delay(Duration::from_secs(1 << 19))
                .add_player(PlayerType::Local, me)?
                .add_player(PlayerType::Remote(0), 1 - me)?
                .start_p2p_session(post.clone())
        };
        Self {
            session: make().expect("two players, one here and one there"),
            post,
            me,
            state: State { world, over: 0 },
            frame: 0,
            intro,
            replay,
            ledger: Ledger::default(),
            kept: Input::default(),
            eased: 0,
            stuck: 0,
            stats: Stats::default(),
            desync: None,
            sums: None,
        }
    }

    /// Something for this round came from the other side.
    pub fn receive(&mut self, data: &[u8]) {
        match postcard::from_bytes(data) {
            Ok(m) => self.post.open(|p| p.come.push(m)),
            Err(e) => log::warn!("a packet that makes no sense: {e}"),
        }
    }

    /// What has to go to the other side.
    pub fn outgoing(&mut self) -> Vec<Vec<u8>> {
        self.post.open(|p| std::mem::take(&mut p.out))
    }

    /// Both sides have found each other, and the fight can run.
    pub fn running(&self) -> bool {
        self.session.current_state() == SessionState::Running
    }

    /// Read and answer, without playing on. Do this often, also while paused.
    pub fn poll(&mut self) {
        self.session.poll_remote_clients();
        self.listen();
    }

    fn listen(&mut self) {
        for e in self.session.events() {
            if let GgrsEvent::DesyncDetected {
                frame,
                local_checksum,
                remote_checksum,
                ..
            } = e
            {
                log::error!("frame {frame} differs: {local_checksum:016x} here, {remote_checksum:016x} there");
                self.desync.get_or_insert(frame as u32);
            }
        }
    }

    /// The first frame found to differ between the two machines. This must never happen.
    pub fn desync(&self) -> Option<u32> {
        self.desync
    }

    /// Frames that both sides have all inputs for, so nothing in them can change.
    pub fn sure(&self) -> u32 {
        (self.session.confirmed_frame() + 1).clamp(0, self.frame as i32) as u32
    }

    /// Who won, once that is certain.
    pub fn won(&self) -> Option<usize> {
        self.state.world.winner.filter(|_| self.frame - self.state.over <= self.sure())
    }

    /// The fight so far, as far as it is certain.
    pub fn replay(&self) -> Replay {
        let mut r = self.replay.clone();
        r.frames.truncate(self.sure() as usize);
        r
    }

    /// One tick of the clock, with what is pressed here.
    pub fn tick(&mut self, mine: Input) -> Tick {
        let mut done = Tick::default();
        self.poll();
        if !self.running() {
            return done;
        }
        // Presses on a tick that does not count are not forgotten.
        let mine = carry(self.kept, mine);
        // Whoever is ahead of the other waits a frame now and then, so that both guess equally far.
        self.eased += 1;
        if self.session.frames_ahead() > 0 && self.eased > EASE {
            self.eased = 0;
            self.kept = mine;
            return done;
        }
        let ready = self.session.add_local_input(self.me, mine).is_ok();
        let requests = match self.session.advance_frame() {
            Ok(r) if ready => r,
            _ => vec![],
        };
        self.listen();
        let before = self.frame;
        let mut since = self.frame;
        let mut events = vec![];
        for r in requests {
            match r {
                GgrsRequest::SaveGameState { cell, frame } => {
                    // If GGRS is late for one of these it looks at a later one instead. If those had checksums
                    // too, the two sides could end up comparing different frames for good.
                    let sum = (frame as u32).is_multiple_of(CHECK).then(|| checksum(&self.state).into());
                    cell.save(frame, Some(self.state.clone()), sum);
                }
                GgrsRequest::LoadGameState { cell, frame } => {
                    self.state = cell.load().expect("GGRS only asks for what it has saved");
                    self.frame = frame as u32;
                    since = since.min(self.frame);
                }
                GgrsRequest::AdvanceFrame { inputs } => {
                    let played = self.state.step(self.frame, self.intro, [inputs[0].0, inputs[1].0]);
                    // Nobody needs the picture after the end in a replay.
                    if self.state.over == 0 {
                        self.replay.frames.truncate(self.frame as usize);
                        self.replay.frames.push(played);
                    }
                    self.frame += 1;
                    events.extend(self.state.world.events.iter().map(|e| (self.frame, *e)));
                    if let Some(s) = &mut self.sums {
                        s.truncate(self.frame as usize - 1);
                        s.push(checksum(&self.state));
                    }
                }
            }
        }
        done.moved = self.frame > before;
        done.back = before - since;
        done.news = self.ledger.note(since, self.frame, self.sure(), events);
        self.kept = if done.moved { Input::default() } else { mine };
        self.stuck = if done.moved { 0 } else { self.stuck + 1 };
        self.stats.waited += u32::from(!done.moved);
        self.stats.again += done.back;
        self.stats.deepest = self.stats.deepest.max(done.back);
        self.stats.times += u32::from(done.back > 0);
        if let Ok(s) = self.session.network_stats(1 - self.me) {
            self.stats.ping = s.ping.min(99_999) as u32;
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dreamland_fight::bot::{Bot, Level, Policy};

    const KINDS: [Kind; 4] = Kind::ALL;

    #[test]
    fn waiting_does_not_reaim_a_tap_or_merge_two_attacks() {
        use dreamland_fight::Vec2;
        let jab = Input::new(Vec2::ZERO, Vec2::ZERO, b::ATTACK);
        let run = Input::new(Vec2::X, Vec2::ZERO, 0);
        let tilt = Input::new(Vec2::ZERO, Vec2::NEG_X, b::TILT);
        let rise = Input::new(Vec2::Y, Vec2::ZERO, b::SPECIAL);
        for tap in [jab, tilt, rise] {
            assert_eq!(carry(tap, run), tap);
        }
        assert_eq!(carry(tilt, rise), rise);
        assert_eq!(carry(rise, jab), jab);
        assert_eq!(carry(Input::default(), run), run);
    }

    /// Goes back seven frames on every single frame, and compares.
    #[test]
    fn playing_a_frame_again_changes_nothing() {
        for seed in 0..18u32 {
            let kinds = [KINDS[(seed % 4) as usize], KINDS[(seed / 4 % 4) as usize]];
            let mut s = SessionBuilder::<Rules>::new()
                .with_check_distance(7)
                .add_player(PlayerType::Local, 0)
                .and_then(|b| b.add_player(PlayerType::Local, 1))
                .and_then(|b| b.start_synctest_session())
                .unwrap();
            let mut state = State {
                world: World::new(kinds),
                over: 0,
            };
            let mut bots = [1, 2].map(|k| Bot::new(Level::Hard, seed * 10 + k));
            let mut frame = 0;
            for _ in 0..3600 {
                for (i, b) in bots.iter_mut().enumerate() {
                    s.add_local_input(i, b.act(&state.world, i)).unwrap();
                }
                // Fails if a checksum differs from the first time.
                for r in s.advance_frame().unwrap_or_else(|e| panic!("seed {seed}: {e}")) {
                    match r {
                        GgrsRequest::SaveGameState { cell, frame } => cell.save(frame, Some(state.clone()), Some(checksum(&state).into())),
                        GgrsRequest::LoadGameState { cell, frame: f } => (state, frame) = (cell.load().unwrap(), f as u32),
                        GgrsRequest::AdvanceFrame { inputs } => {
                            state.step(frame, 30, [inputs[0].0, inputs[1].0]);
                            frame += 1;
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_checksum_sees_everything() {
        let mut w = World::new([Kind::Third, Kind::Flyer]);
        let mut bots = [1, 2].map(|k| Bot::new(Level::Hard, k));
        for _ in 0..900 {
            let i = [0, 1].map(|i| bots[i].act(&w, i));
            w.step(i);
        }
        let state = State { world: w, over: 0 };
        let was = checksum(&state);
        type Change = fn(&mut State);
        let changes: [Change; 12] = [
            |s| s.over += 1,
            |s| s.world.time += 1,
            |s| s.world.line.x = f32::from_bits(s.world.line.x.to_bits() ^ 1),
            |s| s.world.fighters[0].energy = s.world.fighters[0].energy.next_up(),
            |s| s.world.fighters[1].lift = s.world.fighters[1].lift.next_down(),
            |s| s.world.fighters[1].shield -= 0.001,
            |s| s.world.fighters[0].mash += 1,
            |s| s.world.fighters[0].last.buttons ^= 1,
            // Private, through what sets it.
            |s| s.world.fighters[0].wear(9),
            |s| s.world.fighters[1].body.now.toes[1] += 1e-4,
            |s| s.world.fighters[1].action = dreamland_fight::Action::Helpless,
            |s| s.world.winner = Some(0),
        ];
        for (n, change) in changes.iter().enumerate() {
            let mut other = state.clone();
            change(&mut other);
            assert_ne!(other, state, "change {n} does nothing");
            assert_ne!(checksum(&other), was, "change {n} is not seen");
        }
        assert_eq!(checksum(&state.clone()), was);
    }
}
