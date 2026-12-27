//! Whether this build plays the same fight as another. Prints one number for each of many scripted
//! fights. `web/agree.sh` runs it as a program and as the web page would, and compares.

#[cfg(target_arch = "wasm32")]
#[unsafe(no_mangle)]
extern "C" fn probe(seed: u32, frames: u32) -> u64 {
    dreamland_fight::sum::probe(seed, frames)
}

fn main() {
    let mut args = std::env::args().skip(1).filter_map(|a| a.parse().ok());
    let (n, frames) = (args.next().unwrap_or(60), args.next().unwrap_or(1200));
    for seed in 0..n {
        println!("{seed} {:016x}", dreamland_fight::sum::probe(seed, frames));
    }
}
