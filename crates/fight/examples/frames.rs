use dreamland_fight::{Kind, Move, data::move_data};
use std::io::{self, Write};

fn main() -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(
        out,
        "fighter,move,total,interrupt,on_hit,landing_lag,energy,charge,push,plant,group,first,last,damage,angle,radius,from,to"
    )?;
    for kind in Kind::ALL {
        for &m in Move::ALL {
            let Some(d) = move_data(kind, m) else { continue };
            let zero = |n: u16| if n == 0 { String::new() } else { n.to_string() };
            let timing = format!(
                "{kind:?},{},{},{},{},{},{},{},{},{}",
                m.name(),
                d.total,
                d.iasa,
                d.interrupt_at(1),
                d.landing_lag,
                d.energy,
                zero(d.charge_at),
                zero(d.push.map_or(0, |p| p.0)),
                zero(d.plant.map_or(0, |p| p.0))
            );
            if d.hits.is_empty() {
                writeln!(out, "{timing},,,,,,,,")?;
            }
            for h in d.hits {
                writeln!(
                    out,
                    "{timing},{},{},{},{},{},{},{},{}",
                    h.group,
                    h.frames.0,
                    h.frames.1,
                    h.damage,
                    h.angle,
                    h.radius,
                    ron::to_string(&h.a.bone()).map_err(io::Error::other)?,
                    ron::to_string(&h.b.bone()).map_err(io::Error::other)?
                )?;
            }
        }
    }
    Ok(())
}
