//! The two codes that players swap. WebRTC describes a connection with a page of text (SDP), nearly all
//! of it the same every time. A code has only what differs: two passwords made for this one connection,
//! the fingerprint of its key, and the addresses to try. It goes through a chat, so it is short and has
//! no signs that a chat would turn into something else.

use crate::VERSION;
use base64::Engine;
use base64::alphabet::Alphabet;
use base64::engine::general_purpose::{GeneralPurpose, NO_PAD};
use dreamland_fight::replay::RULES;
use std::fmt::Write;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

const MARK: &str = "DREAM";
/// More addresses than this are not worth the length.
const MOST: usize = 8;

/// A way to reach somebody.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// On their own network.
    Home(IpAddr),
    /// The same, under a made-up name: browsers do not tell a page its address.
    Named([u8; 16]),
    /// What their router looks like from outside.
    Outside(IpAddr),
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Code {
    /// The reply to an invitation, not the invitation.
    pub reply: bool,
    /// The same in an invitation and the reply to it.
    pub pair: [u8; 4],
    pub user: String,
    pub password: String,
    pub key: [u8; 32],
    /// Who starts the encryption: the reply says.
    pub passive: bool,
    pub places: Vec<(Place, u16)>,
}

/// What is wrong with a code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wrong {
    /// Not one of ours at all.
    Unknown,
    /// Part of it is missing or changed.
    Broken,
    /// From another version of the game. `newer` is theirs.
    Version {
        newer: bool,
    },
    /// The other kind was wanted.
    Reply,
    Invitation,
    /// The reply to some other invitation.
    Stranger,
    /// Your own.
    Yours,
}

fn letters() -> GeneralPurpose {
    let all = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+-";
    GeneralPurpose::new(&Alphabet::new(all).expect("64 different letters"), NO_PAD)
}

fn sum(data: &[u8]) -> [u8; 4] {
    let all = data
        .iter()
        .fold(0x811c_9dc5u32, |h, b| (h ^ u32::from(*b)).wrapping_mul(0x0100_0193));
    all.to_le_bytes()
}

/// The code at the start of this, which may be broken into lines and have other words behind it.
fn whole(text: &str) -> Option<Vec<u8>> {
    let mut all = String::new();
    for part in text.split_whitespace().take(12) {
        let fine = part.trim_end_matches(|c: char| !(c.is_ascii_alphanumeric() || c == '+' || c == '-'));
        all.push_str(fine);
        if let Some((body, end)) = letters().decode(&all).ok().as_ref().and_then(|d| d.split_last_chunk::<4>())
            && sum(body) == *end
        {
            return Some(body.to_vec());
        }
    }
    None
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn some<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, rest) = self.0.split_first_chunk()?;
        self.0 = rest;
        Some(*a)
    }

    fn word(&mut self) -> Option<String> {
        let [n] = self.some()?;
        let (a, rest) = self.0.split_at_checked(n as usize)?;
        self.0 = rest;
        // It ends up in a line of text of its own, so nothing may get out of that.
        let fine = (4..=128).contains(&a.len()) && a.iter().all(|c| c.is_ascii_alphanumeric() || b"+/-_".contains(c));
        fine.then(|| String::from_utf8_lossy(a).into_owned())
    }
}

impl Code {
    pub fn write(&self) -> String {
        let mut out = vec![VERSION];
        out.extend((RULES as u16).to_le_bytes());
        out.push(u8::from(self.reply) | u8::from(self.passive) << 1);
        out.extend(self.pair);
        for w in [&self.user, &self.password] {
            out.push(w.len() as u8);
            out.extend(w.as_bytes());
        }
        out.extend(self.key);
        for (place, port) in self.places.iter().take(MOST) {
            let mut put = |kind: u8, ip: &[u8]| {
                out.push(kind);
                out.extend(ip);
            };
            match place {
                Place::Home(IpAddr::V4(a)) => put(0, &a.octets()),
                Place::Home(IpAddr::V6(a)) => put(1, &a.octets()),
                Place::Named(n) => put(2, n),
                Place::Outside(IpAddr::V4(a)) => put(3, &a.octets()),
                Place::Outside(IpAddr::V6(a)) => put(4, &a.octets()),
            }
            out.extend(port.to_le_bytes());
        }
        out.extend(sum(&out));
        format!("{MARK}{}", letters().encode(out))
    }

    /// Find a code in whatever was pasted: chats break lines and add names and times around it.
    pub fn read(text: &str) -> Result<Self, Wrong> {
        let starts: Vec<_> = text.match_indices(MARK).map(|(i, m)| i + m.len()).collect();
        if starts.is_empty() {
            return Err(Wrong::Unknown);
        }
        let body = starts.iter().find_map(|i| whole(&text[*i..])).ok_or(Wrong::Broken)?;
        let mut r = Reader(&body);
        let [version, a, b, flags] = r.some().ok_or(Wrong::Broken)?;
        let (theirs, ours) = ((version, u16::from_le_bytes([a, b])), (VERSION, RULES as u16));
        if theirs != ours {
            return Err(Wrong::Version { newer: theirs > ours });
        }
        Self::rest(flags, r).ok_or(Wrong::Broken)
    }

    fn rest(flags: u8, mut r: Reader) -> Option<Self> {
        let (pair, user, password, key) = (r.some()?, r.word()?, r.word()?, r.some()?);
        let mut places = vec![];
        while !r.0.is_empty() {
            let [kind] = r.some()?;
            let place = match kind {
                0 => Place::Home(Ipv4Addr::from(r.some()?).into()),
                1 => Place::Home(Ipv6Addr::from(r.some::<16>()?).into()),
                2 => Place::Named(r.some()?),
                3 => Place::Outside(Ipv4Addr::from(r.some()?).into()),
                4 => Place::Outside(Ipv6Addr::from(r.some::<16>()?).into()),
                _ => return None,
            };
            places.push((place, u16::from_le_bytes(r.some()?)));
        }
        Some(Self {
            reply: flags & 1 != 0,
            passive: flags & 2 != 0,
            pair,
            user,
            password,
            key,
            places,
        })
    }

    /// What is worth keeping of a description. `pair` is that of the invitation, for a reply.
    pub fn from_sdp(sdp: &str, pair: Option<[u8; 4]>) -> Option<Self> {
        let find = |name: &str| {
            sdp.lines()
                .find_map(|l| l.trim().strip_prefix("a=")?.strip_prefix(name)?.strip_prefix(':'))
        };
        let print = sdp
            .lines()
            .filter_map(|l| l.trim().strip_prefix("a=fingerprint:"))
            .find_map(|l| l.strip_prefix("sha-256 ").or(l.strip_prefix("SHA-256 ")))?;
        let mut key = [0; 32];
        let mut bytes = print.trim().split(':').map(|h| u8::from_str_radix(h, 16).ok());
        for k in &mut key {
            *k = bytes.next()??;
        }
        let (user, password) = (find("ice-ufrag")?.to_string(), find("ice-pwd")?.to_string());
        let mut places: Vec<_> = sdp.lines().filter_map(|l| place(l.trim().strip_prefix("a=candidate:")?)).collect();
        // Without a router in between, the outside address is the one we know already.
        let homes: Vec<_> = places.clone();
        places.retain(|(p, port)| !matches!(p, Place::Outside(ip) if homes.contains(&(Place::Home(*ip), *port))));
        // The ones that work for most first, as only so many fit.
        places.sort_by_key(|(p, _)| match p {
            Place::Outside(IpAddr::V4(_)) => 0,
            Place::Home(IpAddr::V4(_)) | Place::Named(_) => 1,
            _ => 2,
        });
        places.dedup();
        // A computer can have a handful of these, all as good as each other.
        let mut spare = 2;
        places.retain(|(p, _)| {
            let six = matches!(p, Place::Home(IpAddr::V6(_)) | Place::Outside(IpAddr::V6(_)));
            spare -= i32::from(six);
            !six || spare >= 0
        });
        places.truncate(MOST);
        Some(Self {
            reply: pair.is_some(),
            pair: pair.unwrap_or_else(|| sum(format!("{user}{password}").as_bytes())),
            user,
            password,
            key,
            passive: find("setup") == Some("passive"),
            places,
        })
    }

    /// The page of text that WebRTC wants.
    pub fn to_sdp(&self) -> String {
        let mut s = String::from(
            "v=0\r\no=- 1 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0\r\n\
             m=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 0.0.0.0\r\n",
        );
        for c in self.candidates() {
            let _ = write!(s, "a={c}\r\n");
        }
        let key: Vec<_> = self.key.iter().map(|b| format!("{b:02X}")).collect();
        let setup = match (self.reply, self.passive) {
            (false, _) => "actpass",
            (true, false) => "active",
            (true, true) => "passive",
        };
        let _ = write!(
            s,
            "a=ice-ufrag:{}\r\na=ice-pwd:{}\r\na=fingerprint:sha-256 {}\r\na=setup:{setup}\r\na=mid:0\r\n\
             a=sctp-port:5000\r\na=max-message-size:65536\r\n",
            self.user,
            self.password,
            key.join(":")
        );
        s
    }

    /// Its addresses the way WebRTC writes them.
    pub fn candidates(&self) -> impl Iterator<Item = String> {
        self.places.iter().enumerate().map(|(i, (place, port))| {
            let (at, kind, rank) = match place {
                Place::Home(ip) => (ip.to_string(), "host", 126u32),
                Place::Named(n) => (name(n), "host", 126),
                Place::Outside(ip) => (ip.to_string(), "srflx raddr 0.0.0.0 rport 0", 100),
            };
            let rank = rank << 24 | (65535 - i as u32) << 8 | 255;
            format!("candidate:{} 1 udp {rank} {at} {port} typ {kind}", i + 1)
        })
    }

    /// Whether it has the address of a router.
    pub fn outside(&self) -> bool {
        self.places.iter().any(|(p, _)| matches!(p, Place::Outside(IpAddr::V4(_))))
    }

    /// Whether anybody outside this home can use it.
    pub fn reaches(&self) -> bool {
        self.places.iter().any(|(p, _)| match p {
            Place::Outside(_) => true,
            Place::Home(IpAddr::V4(a)) => !(a.is_private() || a.is_link_local() || a.octets()[0] == 100),
            Place::Home(IpAddr::V6(a)) => a.segments()[0] & 0xe000 == 0x2000,
            Place::Named(_) => false,
        })
    }
}

/// `f3b1….local`
fn name(n: &[u8; 16]) -> String {
    let hex: String = n.iter().map(|b| format!("{b:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}.local",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}

/// `1 1 udp 2130706431 192.168.1.5 5000 typ host …`
fn place(line: &str) -> Option<(Place, u16)> {
    let mut w = line.split_whitespace().skip(2);
    if !w.next()?.eq_ignore_ascii_case("udp") {
        return None;
    }
    let (at, port) = (w.nth(1)?, w.next()?.parse().ok()?);
    let kind = w.nth(1)?;
    if let Some(n) = at.strip_suffix(".local") {
        let hex: String = n.chars().filter(|c| *c != '-').collect();
        let mut id = [0; 16];
        for (i, b) in id.iter_mut().enumerate() {
            *b = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?;
        }
        return (hex.len() == 32).then_some((Place::Named(id), port));
    }
    let ip: IpAddr = at.parse().ok()?;
    let near = match ip {
        IpAddr::V4(a) => a.is_link_local(),
        IpAddr::V6(a) => a.is_unicast_link_local(),
    };
    if ip.is_unspecified() || near {
        return None;
    }
    match kind {
        "host" => Some((Place::Home(ip), port)),
        "srflx" => Some((Place::Outside(ip), port)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Chromium writes it.
    const PAGE: &str = "v=0\r\no=- 4611731400430051336 2 IN IP4 127.0.0.1\r\ns=-\r\nt=0 0\r\na=group:BUNDLE 0\r\na=extmap-allow-mixed\r\na=msid-semantic: WMS\r\nm=application 51966 UDP/DTLS/SCTP webrtc-datachannel\r\nc=IN IP4 203.0.113.9\r\na=candidate:1 1 udp 2113937151 0f0e0d0c-1a2b-4c3d-8e9f-001122334455.local 51966 typ host generation 0 network-cost 999\r\na=candidate:2 1 udp 1677729535 203.0.113.9 51966 typ srflx raddr 0.0.0.0 rport 0 generation 0\r\na=candidate:3 1 tcp 1518280447 192.168.1.4 9 typ host tcptype active\r\na=ice-ufrag:Ab3+\r\na=ice-pwd:0123456789abcdefghijkl/+\r\na=ice-options:trickle\r\na=fingerprint:sha-256 00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF:00:11:22:33:44:55:66:77:88:99:AA:BB:CC:DD:EE:FF\r\na=setup:actpass\r\na=mid:0\r\na=sctp-port:5000\r\na=max-message-size:262144\r\n";

    #[test]
    fn a_code_says_what_the_page_said() {
        let c = Code::from_sdp(PAGE, None).unwrap();
        assert_eq!(c.places.len(), 2, "{:?}", c.places);
        assert!(c.reaches());
        let text = c.write();
        assert!(text.len() < 180, "{} letters", text.len());
        assert_eq!(Code::read(&text).unwrap(), c);
        assert_eq!(Code::from_sdp(&c.to_sdp(), None).unwrap(), c);
        let r = Code::from_sdp(&PAGE.replace("actpass", "active"), Some(c.pair)).unwrap();
        assert_eq!(Code::read(&r.write()).unwrap(), r);
        assert!(r.reply && r.pair == c.pair && r.to_sdp().contains("a=setup:active"));
    }

    #[test]
    fn it_survives_a_chat() {
        let c = Code::from_sdp(PAGE, None).unwrap();
        let text = c.write();
        let (a, b) = text.split_at(60);
        for t in [
            format!("  {text}\n"),
            format!("here you go: {text} see you there"),
            format!("[12:03] Sam: {a}\r\n   {b}\n"),
            format!("\"{text}\""),
            format!("DREAMLAND: {a}\n{b}\nSam: got it?"),
        ] {
            assert_eq!(Code::read(&t).as_ref(), Ok(&c), "{t}");
        }
    }

    #[test]
    fn it_knows_what_is_wrong() {
        let text = Code::from_sdp(PAGE, None).unwrap().write();
        assert_eq!(Code::read("hello"), Err(Wrong::Unknown));
        assert_eq!(Code::read(""), Err(Wrong::Unknown));
        assert_eq!(Code::read("DREAM"), Err(Wrong::Broken));
        for n in MARK.len()..text.len() {
            assert_eq!(Code::read(&text[..n]), Err(Wrong::Broken), "cut at {n}");
            let mut t = text.clone().into_bytes();
            t[n] = if t[n] == b'Q' { b'R' } else { b'Q' };
            assert_eq!(Code::read(&String::from_utf8(t).unwrap()), Err(Wrong::Broken), "changed at {n}");
        }
        // From a version that may have gone on quite differently after its number.
        for (v, rules, newer) in [(VERSION + 1, 0, true), (VERSION, RULES as u16 - 1, false)] {
            let mut body = vec![v];
            body.extend(rules.to_le_bytes());
            body.extend([9; 5]);
            body.extend(sum(&body));
            let t = format!("{MARK}{}", letters().encode(body));
            assert_eq!(Code::read(&t), Err(Wrong::Version { newer }));
        }
    }

    #[test]
    fn a_code_cannot_smuggle_lines() {
        let mut c = Code::from_sdp(PAGE, None).unwrap();
        c.user = "ab\r\na=x".into();
        assert_eq!(Code::read(&c.write()), Err(Wrong::Broken));
    }
}
