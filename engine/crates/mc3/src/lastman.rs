//! Last Man Out (set-up +0x46, copied to the session DAT_00619B10 +0x46): the race-class factory FUN_003E9E30 builds
//! the elimination mediator FUN_003F8678 (0x12F0 bytes, vtable 0x630B20) instead of the checkpoint one for
//! `cp_ordered` (7) and `ordered_track` (22). Its fields: +0x12E0 a racer finished a lap this update, +0x12E4 the
//! racers still in. race.md "Last Man Out".

/// FUN_003E9E30: the race types that take the elimination mediator when Last Man Out is on.
pub fn applies(race_type: usize) -> bool {
    matches!(race_type, 7 | 22)
}

/// FUN_003F8728 (vt+0x30, after the base set-up): the laps (race +0x664) are the racer count (DAT_0070E584 +0x28)
/// less one, at least 1; every racer's laps remaining (+0x14) and every AI route take them. (Online, the absent
/// local slots are taken off both the laps and the racers in; not ported.)
pub fn laps(racers: i32) -> i32 {
    (racers - 1).max(1)
}

/// The mediator's own fields.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LastMan {
    /// +0x12E0: an active racer finished a lap (or the race) this update; cleared by the update FUN_003F86D8.
    pub lap: bool,
    /// +0x12E4: the racers still in (the racer count at the set-up, −1 per elimination that does not end the race);
    /// the HUD's place total (FUN_00291D78) while Last Man Out is on.
    pub racers_in: i32,
}

impl LastMan {
    pub fn new(racers: i32) -> LastMan {
        LastMan { lap: false, racers_in: racers }
    }
}

/// A racer as the elimination sees it: +3 (set by the racer init FUN_003D1508, cleared by the elimination) and the
/// laps remaining +0x14.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub active: bool,
    pub laps_left: i32,
}

/// FUN_003DFC90(race, 1): the first active racer with the most laps remaining.
fn most_laps(r: &[Entry]) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (i, e) in r.iter().enumerate().filter(|(_, e)| e.active) {
        if best.is_none_or(|(_, b)| b < e.laps_left) {
            best = Some((i, e.laps_left));
        }
    }
    best.map(|(i, _)| i)
}

/// FUN_003DFD88(race, 1): the first active racer with the fewest laps remaining (the leader).
fn fewest_laps(r: &[Entry]) -> Option<usize> {
    let mut best: Option<(usize, i32)> = None;
    for (i, e) in r.iter().enumerate().filter(|(_, e)| e.active) {
        if best.is_none_or(|(_, b)| e.laps_left < b) {
            best = Some((i, e.laps_left));
        }
    }
    best.map(|(i, _)| i)
}

/// FUN_003F8A50 (from the race update FUN_003F86D8, after the base update FUN_003F4AC0), run when a lap flag is set
/// (+0x12E0: the lap handlers FUN_003F8980 / FUN_003F8A00 set it for an active racer's lap or finish): the racer
/// with the most laps remaining is eliminated when it alone has that count (FUN_003DFE80) and the count is not 0;
/// then (FUN_003F8EF0) every active racer more than one lap behind the leader (laps remaining − the leader's > 1,
/// the leader taken before these). When more than one went, every active racer's laps remaining drop by the count
/// less one, the amount cut so the leader keeps at least 1 and each racer floored at 1. Returns the eliminated
/// racers in order; each is marked inactive here, the rest of FUN_003F8BA0 is the caller's.
pub fn eliminate(r: &mut [Entry]) -> Vec<usize> {
    let mut out = Vec::new();
    if let Some(last) = most_laps(r) {
        let n = r[last].laps_left;
        if r.iter().filter(|e| e.active && e.laps_left == n).count() == 1 && n != 0 {
            r[last].active = false;
            out.push(last);
        }
    }
    if let Some(lead) = fewest_laps(r) {
        let lead_laps = r[lead].laps_left;
        for i in 0..r.len() {
            if r[i].active && 1 < r[i].laps_left - lead_laps {
                r[i].active = false;
                out.push(i);
            }
        }
    }
    if 1 < out.len() {
        let mut cut = out.len() as i32 - 1;
        if let Some(lead) = fewest_laps(r) {
            let lead_laps = r[lead].laps_left;
            if lead_laps - cut < 1 {
                cut = lead_laps - 1;
            }
        }
        for e in r.iter_mut().filter(|e| e.active) {
            e.laps_left = (e.laps_left - cut).max(1);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(laps: &[i32]) -> Vec<Entry> {
        laps.iter().map(|&l| Entry { active: true, laps_left: l }).collect()
    }

    #[test]
    fn last_racer_goes_each_lap() {
        assert_eq!(laps(4), 3);
        assert_eq!(laps(1), 1);
        // The leader has done a lap (2 left); one racer alone on 3: it goes.
        let mut r = entries(&[2, 3, 2, 2]);
        assert_eq!(eliminate(&mut r), vec![1]);
        assert!(!r[1].active);
        assert_eq!(r.iter().map(|e| e.laps_left).collect::<Vec<_>>(), vec![2, 3, 2, 2]);
        // Two tied at the most: nobody goes by the first rule.
        let mut r = entries(&[2, 3, 3]);
        assert!(eliminate(&mut r).is_empty());
    }

    #[test]
    fn far_behind_racers_go_and_the_laps_shrink() {
        // Leader on 2; racers on 4 and 5. The one on 5 goes alone (rule one), then the one on 4 (2 behind): two
        // gone, so every racer still in drops one lap.
        let mut r = entries(&[2, 4, 5, 3]);
        assert_eq!(eliminate(&mut r), vec![2, 1]);
        assert_eq!(r.iter().map(|e| (e.active, e.laps_left)).collect::<Vec<_>>(), vec![(true, 1), (false, 4), (false, 5), (true, 2)]);
        // The cut keeps the leader at 1 or more: leader on 1 already, nothing is taken.
        let mut r = entries(&[1, 4, 5, 2]);
        assert_eq!(eliminate(&mut r), vec![2, 1]);
        assert_eq!(r[0].laps_left, 1);
        assert_eq!(r[3].laps_left, 2);
        // A count of 0 laps remaining (finished) is not eliminated by the first rule.
        let mut r = entries(&[0, 0]);
        r[1].active = false;
        assert!(eliminate(&mut r).is_empty());
    }
}
