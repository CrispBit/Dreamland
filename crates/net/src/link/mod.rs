//! The real wire: a WebRTC connection straight from one player to the other. One makes a code
//! ([`Link::host`]), the other answers it with one ([`Link::join`]), and the first takes that in
//! ([`Link::accept`]). `native.rs` and `web.rs` are the same few calls, for the `webrtc` crate and for
//! the browser's own WebRTC.

#[cfg(not(target_arch = "wasm32"))]
#[path = "native.rs"]
mod sys;
#[cfg(target_arch = "wasm32")]
#[path = "web.rs"]
mod sys;

use crate::code::{Code, Wrong};
use crate::rough::{Rough, Weather};
use crate::{How, Wire};
use async_channel::{Receiver, Sender, unbounded};
use futures_timer::Delay;
use futures_util::{FutureExt, select};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use web_time::Instant;

/// How long to look for our own addresses. A server that does not answer must not hold us up.
const LOOK: Duration = Duration::from_secs(4);
/// And how long, once we know what we look like from outside.
const ENOUGH: Duration = Duration::from_millis(800);
/// How long to try, once both sides know each other's code.
const TRY: Duration = Duration::from_secs(40);
/// Routers forget who we were talking to, some within half a minute, and codes take longer to swap. So
/// remind them until the connection is up.
const REMIND: u32 = 8;

#[derive(Clone, Debug)]
pub struct Config {
    /// Which server to ask for our outside address. None: only players in the same home can meet.
    pub stun: Option<String>,
    /// Make the way out as bad as this, to see how the game copes.
    pub weather: Option<Weather>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            stun: Some(crate::STUN.into()),
            weather: None,
        }
    }
}

enum Ask {
    Accept(Code),
    Send(How, Vec<u8>),
}

/// What a peer connection has to tell.
enum News {
    /// All our addresses are known.
    Looked,
    Open,
    Come(How, Vec<u8>),
    Gone,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Stage {
    /// Finding out our addresses.
    Making,
    /// Our code is ready, and has to get to the other player.
    Swapping,
    /// Both codes are there.
    Trying,
    Open,
    /// There is no way from here to there.
    NoWay,
    /// WebRTC itself does not work here.
    Broken(String),
}

struct Shared {
    stage: Stage,
    code: Option<Code>,
    closed: bool,
    came: VecDeque<(How, Vec<u8>)>,
    heard: Instant,
    /// When our own game last looked.
    looked: Instant,
    asleep: bool,
}

type Desk = Arc<Mutex<Shared>>;

fn open(d: &Desk) -> MutexGuard<'_, Shared> {
    d.lock().unwrap_or_else(|e| e.into_inner())
}

/// First byte of whatever goes the sure way.
const WORD: u8 = 0;
/// "Still here", once a second, even while the game itself stands still.
const AWAKE: u8 = 1;
const ASLEEP: u8 = 2;

pub struct Link {
    desk: Desk,
    ask: Sender<Ask>,
    joins: bool,
    rough: Option<Rough>,
    start: Instant,
}

impl Link {
    /// Invite somebody.
    pub fn host(config: Config) -> Self {
        Self::new(None, config)
    }

    /// Answer an invitation.
    pub fn join(invitation: &str, config: Config) -> Result<Self, Wrong> {
        let code = Code::read(invitation)?;
        if code.reply {
            return Err(Wrong::Invitation);
        }
        Ok(Self::new(Some(code), config))
    }

    fn new(invitation: Option<Code>, config: Config) -> Self {
        let now = Instant::now();
        let desk = Arc::new(Mutex::new(Shared {
            stage: Stage::Making,
            code: None,
            closed: false,
            came: VecDeque::new(),
            heard: now,
            looked: now,
            asleep: false,
        }));
        let (ask, asked) = unbounded();
        let joins = invitation.is_some();
        let d = desk.clone();
        sys::spawn(async move {
            if let Err(e) = drive(invitation, config.stun, asked, &d).await {
                log::warn!("WebRTC: {e}");
                let mut d = open(&d);
                d.closed = true;
                if d.stage != Stage::Open {
                    d.stage = Stage::Broken(e);
                }
            }
        });
        Self {
            desk,
            ask,
            joins,
            rough: config.weather.map(|w| {
                Rough::new(
                    w,
                    web_time::SystemTime::now()
                        .duration_since(web_time::UNIX_EPOCH)
                        .map_or(1, |t| t.as_micros() as u64),
                )
            }),
            start: now,
        }
    }

    /// Whether this side answered an invitation.
    pub fn joins(&self) -> bool {
        self.joins
    }

    pub fn stage(&self) -> Stage {
        open(&self.desk).stage.clone()
    }

    /// What the other player needs, once it is there.
    pub fn code(&self) -> Option<Code> {
        open(&self.desk).code.clone()
    }

    /// Take in the reply to our invitation.
    pub fn accept(&self, reply: &str) -> Result<(), Wrong> {
        let code = Code::read(reply)?;
        let mut d = open(&self.desk);
        let Some(ours) = d.code.as_ref().filter(|_| d.stage == Stage::Swapping && !self.joins) else {
            return Err(Wrong::Stranger);
        };
        if code == *ours {
            return Err(Wrong::Yours);
        }
        if !code.reply {
            return Err(Wrong::Reply);
        }
        if code.pair != ours.pair {
            return Err(Wrong::Stranger);
        }
        d.stage = Stage::Trying;
        let _ = self.ask.try_send(Ask::Accept(code));
        Ok(())
    }

    fn blow(&mut self) {
        let now = self.start.elapsed();
        while let Some((how, data)) = self.rough.as_mut().and_then(|r| r.pop(now)) {
            let _ = self.ask.try_send(Ask::Send(how, data));
        }
    }
}

impl Drop for Link {
    /// The last word may still be held up by our own bad weather.
    fn drop(&mut self) {
        while let Some((how, data)) = self.rough.as_mut().and_then(|r| r.pop(Duration::MAX)) {
            if how == How::Sure {
                let _ = self.ask.try_send(Ask::Send(how, data));
            }
        }
    }
}

impl Wire for Link {
    fn send(&mut self, how: How, data: Vec<u8>) {
        match &mut self.rough {
            Some(r) => {
                r.push(self.start.elapsed(), how, data);
                self.blow();
            }
            None => {
                let _ = self.ask.try_send(Ask::Send(how, data));
            }
        }
    }

    fn receive(&mut self) -> Option<(How, Vec<u8>)> {
        self.blow();
        let mut d = open(&self.desk);
        d.looked = Instant::now();
        d.came.pop_front()
    }

    fn closed(&self) -> bool {
        let d = open(&self.desk);
        d.closed && d.came.is_empty()
    }

    fn quiet(&self) -> Duration {
        open(&self.desk).heard.elapsed()
    }

    fn asleep(&self) -> bool {
        open(&self.desk).asleep
    }
}

/// Looks after one connection from beginning to end. It ends when the [`Link`] is dropped.
async fn drive(invitation: Option<Code>, stun: Option<String>, asked: Receiver<Ask>, desk: &Desk) -> Result<(), String> {
    let (tell, news) = unbounded();
    let peer = sys::Peer::new(stun.as_deref(), tell).await?;
    peer.begin(invitation.as_ref().map(Code::to_sdp)).await?;
    let began = Instant::now();
    while began.elapsed() < LOOK {
        let mut step = Delay::new(Duration::from_millis(100)).fuse();
        select! {
            n = news.recv().fuse() => if let Ok(News::Looked) | Err(_) = n { break },
            () = step => {}
        }
        // Some networks of this computer may never answer. The one that leads outside is enough.
        let far = |sdp: String| Code::from_sdp(&sdp, None).is_some_and(|c| c.outside());
        if began.elapsed() > ENOUGH && peer.described().await.is_some_and(far) {
            break;
        }
    }
    let sdp = peer.described().await.ok_or("there is no description")?;
    let code = Code::from_sdp(&sdp, invitation.as_ref().map(|c| c.pair)).ok_or("the description makes no sense")?;
    {
        let mut d = open(desk);
        d.code = Some(code);
        d.stage = Stage::Swapping;
    }

    let mut ways = 0;
    let mut seconds = 0u32;
    let mut trying: Option<Instant> = None;
    let mut spoke = false;
    let mut clock = Delay::new(Duration::from_secs(1)).fuse();
    loop {
        select! {
            a = asked.recv().fuse() => match a {
                Ok(Ask::Accept(code)) => {
                    peer.accept(&code.to_sdp()).await?;
                    trying = Some(Instant::now());
                }
                Ok(Ask::Send(How::Sure, data)) => {
                    let mut all = vec![WORD];
                    all.extend(data);
                    spoke = true;
                    peer.send(How::Sure, all).await;
                }
                Ok(Ask::Send(How::Fast, data)) => peer.send(How::Fast, data).await,
                // Nobody wants it any more. The last words still have to get out.
                Err(_) => {
                    if spoke {
                        Delay::new(Duration::from_millis(400)).await;
                    }
                    peer.close().await;
                    return Ok(());
                }
            },
            n = news.recv().fuse() => match n {
                Ok(News::Looked) => {}
                Ok(News::Open) => {
                    ways += 1;
                    if ways == 2 {
                        let mut d = open(desk);
                        d.stage = Stage::Open;
                        d.heard = Instant::now();
                    }
                }
                Ok(News::Come(how, mut data)) => {
                    let mut d = open(desk);
                    d.heard = Instant::now();
                    match (how, data.first()) {
                        (How::Sure, Some(&WORD)) => {
                            data.remove(0);
                            d.came.push_back((how, data));
                        }
                        (How::Sure, b) => d.asleep = b == Some(&ASLEEP),
                        // If our game stands still, old packets are of no use to it.
                        (How::Fast, _) => {
                            d.came.push_back((how, data));
                            if d.came.len() > 2000 {
                                d.came.retain(|m| m.0 == How::Sure);
                            }
                        }
                    }
                }
                Ok(News::Gone) | Err(_) => {
                    // Before it was ever open this is only somebody taking their time.
                    if ways == 2 {
                        open(desk).closed = true;
                    }
                }
            },
            () = clock => {
                clock = Delay::new(Duration::from_secs(1)).fuse();
                seconds += 1;
                if ways == 2 {
                    let awake = open(desk).looked.elapsed() < Duration::from_secs(2);
                    peer.send(How::Sure, vec![if awake { AWAKE } else { ASLEEP }]).await;
                } else if trying.is_some_and(|t| t.elapsed() > TRY) {
                    open(desk).stage = Stage::NoWay;
                } else if seconds.is_multiple_of(REMIND) {
                    peer.remind(invitation.as_ref()).await;
                }
            }
        }
    }
}
