//! A player without a picture: a bot that fights over a real connection. For trying networks.
//!   peer host DIR [secs] [stun URL|none]    writes DIR/invite, waits for DIR/reply
//!   peer join DIR [secs] [stun URL|none]    the other way round

#[cfg(target_arch = "wasm32")]
fn main() {}

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    use dreamland_fight::bot::{Bot, Level, Policy};
    use dreamland_fight::{Input, Kind};
    use dreamland_net::link::{Config, Stage};
    use dreamland_net::{Link, Talk};
    use std::time::{Duration, Instant};

    struct Print;
    impl log::Log for Print {
        fn enabled(&self, m: &log::Metadata) -> bool {
            m.target().starts_with("dreamland")
        }
        fn log(&self, r: &log::Record) {
            if self.enabled(r.metadata()) {
                println!("{}: {}", r.level(), r.args());
            }
        }
        fn flush(&self) {}
    }
    let _ = log::set_logger(&Print).map(|()| log::set_max_level(log::LevelFilter::Debug));

    /// As the game has it.
    const INTRO: u32 = 150;
    let args: Vec<_> = std::env::args().skip(1).collect();
    let (host, dir) = (args[0] == "host", std::path::PathBuf::from(&args[1]));
    let secs = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(20.0);
    let wait = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(0.0);
    let mut config = Config::default();
    match args.get(3).map(String::as_str) {
        Some("none") => config.stun = None,
        Some(s) => config.stun = Some(s.into()),
        None => {}
    }
    let nap = || std::thread::sleep(Duration::from_millis(20));
    let read = |name: &str| loop {
        if let Ok(s) = std::fs::read_to_string(dir.join(name)) {
            break s;
        }
        nap();
    };
    let write = |name: &str, code: String| {
        std::fs::write(dir.join("part"), code).unwrap();
        std::fs::rename(dir.join("part"), dir.join(name)).unwrap();
    };
    let t = Instant::now();
    let link = if host {
        Link::host(config)
    } else {
        Link::join(&read("invite"), config).unwrap()
    };
    let code = loop {
        if let Some(c) = link.code() {
            break c;
        }
        if let Stage::Broken(e) = link.stage() {
            panic!("{e}");
        }
        nap();
    };
    println!(
        "code after {:.2} s, {} letters, {:?}",
        t.elapsed().as_secs_f32(),
        code.write().len(),
        code.places
    );
    // As slow as people are.
    std::thread::sleep(Duration::from_secs_f64(wait));
    write(if host { "invite" } else { "reply" }, code.write());
    if host {
        let reply = read("reply");
        link.accept(&reply).unwrap();
    }
    let t = Instant::now();
    loop {
        match link.stage() {
            Stage::Open => break,
            Stage::NoWay | Stage::Broken(_) => {
                println!("no way: {:?}", link.stage());
                std::process::exit(2);
            }
            _ => nap(),
        }
    }
    println!("open after {:.2} s", t.elapsed().as_secs_f32());
    let me = usize::from(!host);
    let mut talk = Talk::new(Box::new(link), me, INTRO);
    let mut bot = Bot::new(Level::Hard, me as u32 + 5);
    let start = Instant::now();
    let mut tick = 0u32;
    while start.elapsed().as_secs_f64() < secs && talk.end().is_none() {
        if talk.number() == 0 {
            talk.get_ready([Kind::Third, Kind::Robot][me]);
        }
        if let Some(r) = talk.round_mut() {
            r.sums.get_or_insert_default();
        }
        let input = talk
            .round()
            .filter(|r| r.frame >= INTRO)
            .map_or(Input::default(), |r| bot.act(&r.state.world, me));
        talk.tick(input);
        tick += 1;
        std::thread::sleep((start + Duration::from_secs_f64(f64::from(tick) / 60.0)).saturating_duration_since(Instant::now()));
    }
    let r = talk.round().expect("a round");
    println!("{} frames, {:?}, desync {:?}, end {:?}", r.frame, r.stats, r.desync(), talk.end());
    let sums = r.sums.as_ref().unwrap();
    let sure = r.sure() as usize;
    let text: String = sums[..sure].iter().map(|s| format!("{s:016x}\n")).collect();
    write(if host { "sums0" } else { "sums1" }, text);
    if host {
        talk.bye();
        drop(talk);
        std::thread::sleep(Duration::from_secs(1));
    }
}
