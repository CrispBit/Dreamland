use super::{Kind, Move, MoveData, Sheet, Spot, never, whenever};
use crate::skeleton::{BONES, Bone};
use serde::de::{Error as _, value::Error};

fn resolve(sheets: &[Sheet], mut kind: Kind, mut m: Move) -> Result<Option<MoveData>, Error> {
    let mut visited = [[false; Move::ALL.len()]; Kind::ALL.len()];
    let origin = (kind, m);
    loop {
        let sheet = &sheets[kind as usize];
        let data = sheet.moves[m as usize];
        let Some(next) = sheet.same[m as usize] else {
            if (kind, m) != origin && data.is_none() {
                return Err(Error::custom(format_args!("missing source {kind:?}.{m:?}")));
            }
            return Ok(data);
        };
        if data.is_some() {
            return Err(Error::custom(format_args!("{kind:?}.{m:?} is in both moves and same")));
        }
        if std::mem::replace(&mut visited[kind as usize][m as usize], true) {
            return Err(Error::custom(format_args!("cycle through {kind:?}.{m:?} in same")));
        }
        (kind, m) = next;
    }
}

fn check_move(m: Move, d: &MoveData, valid: impl Fn(Spot) -> bool) -> Result<(), Error> {
    if !(1..=d.total).contains(&d.iasa) || d.after_hit != never() && !(1..=d.iasa).contains(&d.after_hit) {
        return Err(Error::custom("expected 1 <= after_hit <= iasa <= total"));
    }
    let (start, end) = d.auto_cancel;
    if d.auto_cancel != whenever() && (start > end || end > d.total) {
        return Err(Error::custom("auto_cancel interval is reversed or exceeds total"));
    }
    let during = |frame| (1..d.total).contains(&frame);
    if d.charge_at != 0 && !during(d.charge_at) {
        return Err(Error::custom("charge_at must fall before total"));
    }
    if d.push.is_some_and(|(f, x, y)| !during(f) || !x.is_finite() || !y.is_finite()) {
        return Err(Error::custom("push needs a frame in 1..total and finite speeds"));
    }
    if d.plant.is_some_and(|(f, grip)| !during(f) || !grip.is_finite() || grip <= 0.0) {
        return Err(Error::custom("plant needs a frame in 1..total and positive grip"));
    }
    if !d.energy.is_finite() || d.energy < 0.0 || d.energy == 0.0 && d.hits.iter().any(|h| h.electric) {
        return Err(Error::custom("invalid energy cost (electric hits need positive energy)"));
    }
    if d.hits.is_empty() && !matches!(m, Move::Bolt | Move::Discharge) {
        return Err(Error::custom("missing hitboxes"));
    }
    check_hits(d.hits, d.total, valid)
}

fn check_hits(hits: &[super::Hit], total: u16, valid: impl Fn(Spot) -> bool) -> Result<(), Error> {
    let mut previous = 0;
    for (i, h) in hits.iter().enumerate() {
        let error = |why| Error::custom(format_args!("hit {} {:?}: {why}", i + 1, h.frames));
        let (first, last) = h.frames;
        if first < previous || first > last || first == 0 || last >= total {
            return Err(error("expected hits ordered by start, with 1 <= start <= end < total"));
        }
        previous = first;
        if h.group >= u8::BITS as u8 {
            return Err(error("group must be 0..7"));
        }
        if !valid(h.a) || !valid(h.b) {
            return Err(error("missing bone or invalid offset on the receiving rig"));
        }
        if ![h.radius, h.reach, h.damage, h.angle, h.base, h.growth]
            .into_iter()
            .all(f32::is_finite)
            || h.radius <= 0.0
            || h.damage < 0.0
        {
            return Err(error("expected finite values, positive radius and non-negative damage"));
        }
    }
    Ok(())
}

pub(super) fn prepare(sheets: &mut [Sheet; Kind::ALL.len()]) -> Result<(), Error> {
    for kind in Kind::ALL {
        let k = kind as usize;
        let mut present = [false; BONES];
        for &(bone, parent, p) in &sheets[k].bones {
            let linked = match parent {
                None => bone == Bone::Root,
                Some(b) => bone != Bone::Root && present[b as usize],
            };
            if present[bone as usize] || !p.is_finite() || !linked {
                return Err(Error::custom(format_args!(
                    "{kind:?}.{bone:?}: duplicate, invalid position or missing parent {parent:?}"
                )));
            }
            present[bone as usize] = true;
        }
        if !present[Bone::Pelvis as usize] || sheets[k].hurt.is_empty() {
            return Err(Error::custom(format_args!("{kind:?}: expected pelvis and hurtboxes")));
        }
        let valid = |s: Spot| present[s.bone() as usize] && s.offset().is_finite();
        let (center, radius) = sheets[k].shield;
        if !center.is_finite() || !radius.is_finite() || radius <= 0.0 {
            return Err(Error::custom(format_args!("{kind:?}: invalid shield center or radius")));
        }
        for (i, h) in sheets[k].hurt.iter().enumerate() {
            if !valid(h.a)
                || !valid(h.b)
                || !h.radius.is_finite()
                || h.radius <= 0.0
                || !h.scale.is_finite()
                || h.scale.min_element() <= 0.0
            {
                return Err(Error::custom(format_args!(
                    "{kind:?} hurtbox {}: invalid bone, offset, radius or scale",
                    i + 1
                )));
            }
        }
        for &m in Move::ALL {
            let context = |e| Error::custom(format_args!("{kind:?}.{m:?}: {e}"));
            if let Some(d) = resolve(sheets, kind, m).map_err(context)? {
                check_move(m, &d, valid).map_err(context)?;
                sheets[k].moves[m as usize] = Some(d);
                sheets[k].same[m as usize] = None;
            } else if kind == Kind::Third || (!m.sky() && !matches!(m, Move::Bolt | Move::Rush | Move::Rise | Move::Discharge)) {
                return Err(Error::custom(format_args!("{kind:?}.{m:?}: missing move")));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::move_data;

    #[test]
    fn alias_chains_must_reach_a_move() {
        let mut sheets: [Sheet; 1] =
            [ron::from_str("(bones:[],hurt:[],shield:((0,0,0),1),moves:{},same:{Jab2:(Third,Jab3),Jab3:(Third,Jab2)})").unwrap()];
        assert!(resolve(&sheets, Kind::Third, Move::Jab2).is_err());
        sheets[0].same[Move::Jab3 as usize] = None;
        assert!(resolve(&sheets, Kind::Third, Move::Jab2).is_err());
        let source = move_data(Kind::Robot, Move::Jab2).unwrap();
        let borrowed = move_data(Kind::Flyer, Move::Jab3).unwrap();
        assert!(std::ptr::eq(source.hits, borrowed.hits));
    }

    #[test]
    fn bad_hit_data_cannot_reach_the_fight() {
        let d = move_data(Kind::Third, Move::Jab1).unwrap();
        let hit = d.hits[0];
        let mut bad = [hit; 4];
        bad[0].group = 8;
        bad[1].frames = (4, 3);
        bad[2].radius = f32::NAN;
        bad[3].frames.1 = d.total;
        for h in bad {
            assert!(check_hits(&[h], d.total, |_| true).is_err(), "{h:?}");
        }
    }
}
