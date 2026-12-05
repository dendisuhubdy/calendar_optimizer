//! Exact day-by-day dynamic program.
//!
//! State after each day: (city, length of current stay capped at the longest
//! min-stay, days so far in the bounded city, whether a trip to the visit city
//! has started in the current period, days since last in the max-gap city).
//! Maximises preference minus travel penalty.

pub struct Problem {
    pub days: usize,
    pub cities: usize,
    /// `pref[day][city]`: value of spending that day there. Negative infinity
    /// forbids the city on that day.
    pub pref: Vec<Vec<f64>>,
    /// `travel[a][b]`: penalty for moving from a to b.
    pub travel: Vec<Vec<f64>>,
    pub min_stay: Vec<usize>,
    pub pinned: Vec<Option<usize>>,
    /// City occupied the day before day 0.
    pub start_city: Option<usize>,
    /// (city, min days, max days) within each bound period. A maximum of at
    /// least the window length means no maximum.
    pub bounds: Option<(usize, usize, usize)>,
    /// Bound period (calendar year) of each day; the day count restarts when it changes.
    pub bound_period: Vec<usize>,
    /// Whether the minimum applies to that day's period (not for partial years).
    pub bound_min_applies: Vec<bool>,
    /// (city, min_gap): each required visit period must include an arrival in
    /// the city after a stay of at least `min_gap` days elsewhere (being there
    /// on day 0 counts for the first).
    pub visits: Option<(usize, usize)>,
    /// Visit period (calendar quarter, say) of each day.
    pub visit_period: Vec<usize>,
    /// Whether that day's period needs a visit (not for partial periods).
    pub visit_required: Vec<bool>,
    /// (city, max, already): never more than `max` consecutive days away from
    /// the city; `already` days had passed away from it before day 0.
    pub max_gap: Option<(usize, usize, usize)>,
    /// (node, cost): a node standing for one-off trips whose destination, and
    /// so travel cost, depends on the day. `cost[day][city]` is the penalty
    /// between the trip on that day and `city`; empty on non-trip days.
    pub trip: Option<(usize, Vec<Vec<f64>>)>,
    /// `no_move[d]`: must be in the same city on day d as on day d-1.
    pub no_move: Vec<bool>,
}

impl Problem {
    /// Whether `c` may be occupied on day d: pins are binding, and the trip
    /// node exists only on the days pinned to it.
    pub fn allowed(&self, d: usize, c: usize) -> bool {
        match self.pinned[d] {
            Some(pin) => pin == c,
            None => self.trip.as_ref().is_none_or(|(node, _)| *node != c),
        }
    }

    /// Penalty for being in `from` on day d-1 and `to` on day d.
    pub fn move_cost(&self, d: usize, from: usize, to: usize) -> f64 {
        match &self.trip {
            _ if from == to => 0.0,
            Some((node, cost)) if from == *node => cost[d - 1][to],
            Some((node, cost)) if to == *node => cost[d][from],
            _ => self.travel[from][to],
        }
    }
}

pub struct Solution {
    /// City index for each day.
    pub plan: Vec<usize>,
    pub score: f64,
}

const NONE: u32 = u32::MAX;
const LAST_RESORT: f64 = 1e6;
const NEG: f64 = f64::NEG_INFINITY;
/// Backpointers are kept only for this many days at a time; earlier days are
/// replayed from saved value layers, which keeps memory flat.
const CHUNK: usize = 24;

struct Dp<'a> {
    p: &'a Problem,
    run_cap: usize,
    bound_city: Option<usize>,
    bound_min: usize,
    bound_max: usize,
    /// No maximum: the count only needs tracking up to the minimum.
    bound_open: bool,
    visit_city: Option<usize>,
    min_gap: usize,
    gap_city: Option<usize>,
    gap_max: usize,
    gap_start: usize,
}

impl<'a> Dp<'a> {
    fn new(p: &'a Problem) -> Self {
        let (bound_city, bound_min, bound_max) = match p.bounds {
            Some((c, lo, hi)) if hi >= p.days => (Some(c), lo, lo.min(p.days)),
            Some((c, lo, hi)) => (Some(c), lo, hi),
            None => (None, 0, 0),
        };
        let (visit_city, min_gap) = match p.visits {
            Some((c, gap)) => (Some(c), gap),
            None => (None, 0),
        };
        let (gap_city, gap_max, gap_start) = match p.max_gap {
            Some((c, max, already)) => (Some(c), max, already),
            None => (None, 0, 0),
        };
        let run_cap = p.min_stay.iter().copied().max().unwrap_or(1).max(min_gap).max(1);
        Dp {
            p,
            run_cap,
            bound_city,
            bound_min,
            bound_max,
            bound_open: p.bounds.is_some_and(|b| b.2 >= p.days),
            visit_city,
            min_gap,
            gap_city,
            gap_max,
            gap_start,
        }
    }

    fn counts(&self) -> usize {
        self.bound_max + 1
    }
    fn gaps(&self) -> usize {
        self.gap_max + 1
    }
    fn layer(&self) -> usize {
        self.p.cities * self.run_cap * self.counts() * 2 * self.gaps()
    }
    /// Run index r means a stay of r+1 days (run_cap-1 means "at least run_cap").
    fn idx(&self, c: usize, r: usize, s: usize, seen: usize, g: usize) -> usize {
        ((((c * self.run_cap + r) * self.counts()) + s) * 2 + seen) * self.gaps() + g
    }
    fn city(&self, i: usize) -> usize {
        i / (self.run_cap * self.counts() * 2 * self.gaps())
    }
    fn allowed(&self, d: usize, c: usize) -> bool {
        self.p.allowed(d, c)
    }
    fn counted(&self, c: usize) -> usize {
        (self.bound_city == Some(c)) as usize
    }
    fn sees(&self, c: usize) -> usize {
        self.visit_city.is_none_or(|v| v == c) as usize
    }
    /// The bounded city's day count after a day in `c`, or `None` past the maximum.
    fn count_after(&self, s: usize, c: usize) -> Option<usize> {
        let s2 = s + self.counted(c);
        if self.bound_open {
            Some(s2.min(self.bound_max))
        } else {
            (s2 <= self.bound_max).then_some(s2)
        }
    }

    /// Days away from the gap city after a day in `c`, given `g` before it.
    fn gap_after(&self, g: usize, c: usize) -> usize {
        match self.gap_city {
            Some(gc) if gc != c => g + 1,
            _ => 0,
        }
    }

    fn first_layer(&self) -> Vec<f64> {
        let p = self.p;
        let mut cur = vec![NEG; self.layer()];
        for c in (0..p.cities).filter(|&c| self.allowed(0, c)) {
            let (r, cost) = match p.start_city {
                Some(from) if from == c => (self.run_cap - 1, 0.0),
                Some(from) => (0, p.move_cost(0, from, c)),
                None => (0, 0.0),
            };
            let g = self.gap_after(self.gap_start, c);
            if let Some(s) = self.count_after(0, c).filter(|_| g <= self.gap_max) {
                let seen = self.sees(c) | !p.visit_required[0] as usize;
                cur[self.idx(c, r, s, seen, g)] = p.pref[0][c] - cost;
            }
        }
        cur
    }

    /// Advances from the layer after day d-1 to the layer after day d.
    fn step(&self, d: usize, cur: &[f64], mut back: Option<&mut [u32]>) -> Vec<f64> {
        let p = self.p;
        let mut next = vec![NEG; self.layer()];
        let new_period = p.visit_period[d] != p.visit_period[d - 1];
        // At a year boundary the ending year must have met its minimum, and the count restarts.
        let new_year = p.bound_period[d] != p.bound_period[d - 1];
        let year_min = if p.bound_min_applies[d - 1] { self.bound_min } else { 0 };
        let moves: Vec<usize> = (0..p.cities).filter(|&c| self.allowed(d, c)).collect();
        for c in 0..p.cities {
            for r in 0..self.run_cap {
                // At most d days can have been counted so far.
                for s in 0..self.counts().min(d + 1) {
                    if new_year && s < year_min {
                        continue;
                    }
                    let s_in = if new_year { 0 } else { s };
                    for seen in 0..2 {
                        if new_period && seen == 0 {
                            continue;
                        }
                        let base = self.idx(c, r, s, seen, 0);
                        // A period that needs no visit starts out satisfied.
                        let seen = if new_period { !p.visit_required[d] as usize } else { seen };
                        // In the gap city itself the gap is always zero.
                        let gaps = if self.gap_city == Some(c) { 1 } else { self.gaps() };
                        for g in 0..gaps {
                            let val = cur[base + g];
                            if val == NEG {
                                continue;
                            }
                            for &c2 in &moves {
                                if c2 != c && p.no_move[d] {
                                    continue;
                                }
                                let (r2, cost) = if c2 == c {
                                    ((r + 1).min(self.run_cap - 1), 0.0)
                                } else {
                                    // A short stay is fine when it ends on a pinned day. Cutting
                                    // one short to reach a pin is a last resort, used only when
                                    // no plan exists without it.
                                    let short = r + 1 < p.min_stay[c] && p.pinned[d - 1].is_none();
                                    if short && p.pinned[d].is_none() {
                                        continue;
                                    }
                                    (0, p.move_cost(d, c, c2) + if short { LAST_RESORT } else { 0.0 })
                                };
                                let g2 = self.gap_after(g, c2);
                                let Some(s2) = self.count_after(s_in, c2).filter(|_| g2 <= self.gap_max) else {
                                    continue;
                                };
                                // Only an arrival after a real absence counts, so neither one
                                // long stay nor a quick hop out and back covers two periods.
                                let arrived =
                                    self.visit_city.is_none() || (c2 != c && r + 1 >= self.min_gap);
                                let seen2 = seen | (arrived as usize & self.sees(c2));
                                let i2 = self.idx(c2, r2, s2, seen2, g2);
                                let v = val + p.pref[d][c2] - cost;
                                if v > next[i2] {
                                    next[i2] = v;
                                    if let Some(back) = back.as_deref_mut() {
                                        back[i2] = (base + g) as u32;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        next
    }

    fn best_final(&self, cur: &[f64]) -> Option<usize> {
        let p = self.p;
        let mut best: Option<(usize, f64)> = None;
        for c in 0..p.cities {
            for r in 0..self.run_cap {
                // The final stay must be a full one too, unless a pin put us there.
                if r + 1 < p.min_stay[c] && p.pinned[p.days - 1].is_none() {
                    continue;
                }
                let lo = if p.bound_min_applies[p.days - 1] { self.bound_min } else { 0 };
                for s in lo.min(self.counts())..self.counts() {
                    for g in 0..self.gaps() {
                        let i = self.idx(c, r, s, 1, g);
                        if cur[i] > best.map_or(NEG, |b| b.1) {
                            best = Some((i, cur[i]));
                        }
                    }
                }
            }
        }
        best.map(|b| b.0)
    }
}

pub fn solve(p: &Problem) -> Option<Solution> {
    let dp = Dp::new(p);
    let layer = dp.layer();

    // Forward pass, saving the value layer at the start of each chunk.
    let mut checkpoints: Vec<(usize, Vec<f64>)> = Vec::new();
    let mut cur = dp.first_layer();
    for d in 1..p.days {
        if (d - 1) % CHUNK == 0 {
            checkpoints.push((d - 1, cur.clone()));
        }
        cur = dp.step(d, &cur, None);
    }
    let mut i = dp.best_final(&cur)?;
    drop(cur);

    // Backward pass: replay each chunk with backpointers and trace through it.
    let mut plan = vec![0; p.days];
    let mut end = p.days - 1;
    let mut back = vec![NONE; layer * CHUNK.min(p.days)];
    while let Some((d0, mut cur)) = checkpoints.pop() {
        for d in d0 + 1..=end {
            cur = dp.step(d, &cur, Some(&mut back[(d - d0 - 1) * layer..][..layer]));
        }
        for d in (d0 + 1..=end).rev() {
            plan[d] = dp.city(i);
            i = back[(d - d0 - 1) * layer + i] as usize;
        }
        end = d0;
    }
    plan[0] = dp.city(i);

    // Recomputed from the plan so last-resort penalties do not show up in it.
    let mut score = 0.0;
    let mut prev = p.start_city;
    for (d, &c) in plan.iter().enumerate() {
        score += p.pref[d][c] - prev.map_or(0.0, |from| p.move_cost(d, from, c));
        prev = Some(c);
    }
    Some(Solution { plan, score })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two cities; city 0 is preferred every day.
    fn base(days: usize) -> Problem {
        Problem {
            days,
            cities: 2,
            pref: vec![vec![1.0, 0.0]; days],
            travel: vec![vec![0.0, 2.0], vec![2.0, 0.0]],
            min_stay: vec![3, 3],
            pinned: vec![None; days],
            start_city: Some(0),
            bounds: None,
            bound_period: vec![0; days],
            bound_min_applies: vec![true; days],
            visits: None,
            visit_period: vec![0; days],
            visit_required: vec![true; days],
            max_gap: None,
            trip: None,
            no_move: vec![false; days],
        }
    }

    fn stays(plan: &[usize]) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for &c in plan {
            match out.last_mut() {
                Some((city, len)) if *city == c => *len += 1,
                _ => out.push((c, 1)),
            }
        }
        out
    }

    #[test]
    fn stays_home_when_unconstrained() {
        let s = solve(&base(30)).unwrap();
        assert!(s.plan.iter().all(|&c| c == 0));
        assert_eq!(s.score, 30.0);
    }

    #[test]
    fn respects_pins() {
        let mut p = base(30);
        p.pinned[10] = Some(1);
        p.pinned[11] = Some(1);
        let s = solve(&p).unwrap();
        assert_eq!(stays(&s.plan), vec![(0, 10), (1, 2), (0, 18)]);
    }

    #[test]
    fn respects_day_bounds_and_min_stay() {
        let mut p = base(40);
        p.bounds = Some((1, 7, 9));
        let s = solve(&p).unwrap();
        let away = s.plan.iter().filter(|&&c| c == 1).count();
        assert_eq!(away, 7);
        assert!(stays(&s.plan).iter().all(|&(_, len)| len >= 3));
    }

    #[test]
    fn visits_every_period() {
        let mut p = base(40);
        p.visits = Some((1, 5));
        p.visit_period = (0..40).map(|d| d / 10).collect();
        let s = solve(&p).unwrap();
        for q in 0..4 {
            let arrival =
                (q * 10..(q + 1) * 10).any(|d| s.plan[d] == 1 && (d == 0 || s.plan[d - 1] == 0));
            assert!(arrival, "period {q}");
        }
        let st = stays(&s.plan);
        assert_eq!(st.iter().filter(|&&(c, _)| c == 1).count(), 4);
        assert!(st[1..].iter().all(|&(c, len)| c == 1 || len >= 5), "{st:?}");
    }

    #[test]
    fn never_away_longer_than_max_gap() {
        // 100 days spans several replay chunks.
        let mut p = base(100);
        p.max_gap = Some((1, 20, 15));
        let s = solve(&p).unwrap();
        let st = stays(&s.plan);
        assert_eq!(st[0], (0, 5), "5 days left of the gap at the start");
        assert!(st.iter().all(|&(c, len)| c == 1 || len <= 20), "{st:?}");
        // Cheapest cover: 5 days, then a minimal 3-day visit after every 20 away.
        assert_eq!(s.plan.iter().filter(|&&c| c == 1).count(), 15);
    }

    #[test]
    fn day_bounds_restart_each_period() {
        // Three 20-day "years"; city 1 needs 4..=6 days in each full one.
        let mut p = base(60);
        p.bounds = Some((1, 4, 6));
        p.bound_period = (0..60).map(|d| d / 20).collect();
        let s = solve(&p).unwrap();
        for year in 0..3 {
            let n = s.plan[year * 20..(year + 1) * 20].iter().filter(|&&c| c == 1).count();
            assert_eq!(n, 4, "year {year}");
        }
        // The first year is partial: no minimum there, but the maximum still holds.
        p.bound_min_applies = (0..60).map(|d| d >= 20).collect();
        let s = solve(&p).unwrap();
        assert!(s.plan[..20].iter().all(|&c| c == 0));
        assert_eq!(s.plan.iter().filter(|&&c| c == 1).count(), 8);
        for d in 0..10 {
            p.pinned[d] = Some(1);
        }
        assert!(solve(&p).is_none(), "10 pinned days exceed the maximum of 6");
    }

    #[test]
    fn day_bounds_without_a_maximum() {
        // City 1 is now the better place, and needs at least 7 days per 20-day year.
        let mut p = base(60);
        p.pref = vec![vec![0.0, 1.0]; 60];
        p.bounds = Some((1, 7, usize::MAX));
        p.bound_period = (0..60).map(|d| d / 20).collect();
        let s = solve(&p).unwrap();
        assert_eq!(s.plan.iter().filter(|&&c| c == 1).count(), 60, "free to stay far past the minimum");
        // Back to preferring city 0: exactly the minimum, in every year.
        p.pref = vec![vec![1.0, 0.0]; 60];
        let s = solve(&p).unwrap();
        for year in 0..3 {
            assert_eq!(s.plan[year * 20..(year + 1) * 20].iter().filter(|&&c| c == 1).count(), 7, "year {year}");
        }
        // A minimum longer than the year cannot be met.
        p.bounds = Some((1, 21, usize::MAX));
        assert!(solve(&p).is_none());
    }

    #[test]
    fn partial_visit_periods_need_no_visit() {
        let mut p = base(40);
        p.visits = Some((1, 5));
        p.visit_period = (0..40).map(|d| d / 10).collect();
        p.visit_required = (0..40).map(|d| (10..30).contains(&d)).collect();
        let s = solve(&p).unwrap();
        // Exactly two minimal visits, both starting inside the required middle periods.
        let arrivals: Vec<usize> = (1..40).filter(|&d| s.plan[d] == 1 && s.plan[d - 1] == 0).collect();
        assert_eq!(arrivals.len(), 2);
        assert!((10..20).contains(&arrivals[0]) && (20..30).contains(&arrivals[1]), "{arrivals:?}");
        assert_eq!(s.plan.iter().filter(|&&c| c == 1).count(), 6);
    }

    #[test]
    fn forbidden_day_is_avoided_or_infeasible() {
        // City 0 is forbidden on day 10, so a minimal 3-day detour covers it.
        let mut p = base(30);
        p.pref[10][0] = f64::NEG_INFINITY;
        let s = solve(&p).unwrap();
        assert_eq!(s.plan[10], 1);
        assert_eq!(s.plan.iter().filter(|&&c| c == 1).count(), 3);
        assert_eq!(s.score, 27.0 - 4.0);
        // Forbidden on the very first and last days works too.
        p.pref[0][0] = f64::NEG_INFINITY;
        p.pref[29][0] = f64::NEG_INFINITY;
        let s = solve(&p).unwrap();
        assert_eq!((s.plan[0], s.plan[10], s.plan[29]), (1, 1, 1));
        // A pin onto a forbidden day cannot be satisfied.
        p.pinned[10] = Some(0);
        assert!(solve(&p).is_none());
    }

    #[test]
    fn stays_put_through_no_move_days() {
        // City 1 is pinned on day 10 only; days 9..=12 form a no-move block,
        // so the whole block has to be spent there.
        let mut p = base(30);
        p.pinned[10] = Some(1);
        for d in 9..=12 {
            p.no_move[d] = true;
        }
        let s = solve(&p).unwrap();
        assert_eq!(stays(&s.plan), vec![(0, 8), (1, 5), (0, 17)]);

        // Two different pins inside one block cannot both be honoured.
        p.pinned[11] = Some(0);
        assert!(solve(&p).is_none());
    }

    #[test]
    fn trip_days_use_their_own_travel_cost() {
        // Node 2 is a trip pinned on days 10..=12; reaching it costs 5 from
        // city 0 but only 1 from city 1, far less than the usual 2 + 2 detour.
        let mut p = base(30);
        p.cities = 3;
        p.pref = vec![vec![1.0, 0.0, 0.0]; 30];
        p.travel = vec![vec![0.0, 2.0, 0.0], vec![2.0, 0.0, 0.0], vec![0.0; 3]];
        p.min_stay = vec![3, 3, 1];
        let mut cost = vec![Vec::new(); 30];
        for d in 10..=12 {
            p.pinned[d] = Some(2);
            cost[d] = vec![5.0, 1.0, 0.0];
        }
        p.trip = Some((2, cost));
        let s = solve(&p).unwrap();
        assert_eq!(stays(&s.plan), vec![(0, 10), (2, 3), (0, 17)]);
        assert_eq!(s.score, 27.0 - 10.0, "27 days at home, two 5-point legs");
        assert_eq!(p.move_cost(10, 0, 2), 5.0);
        assert_eq!(p.move_cost(13, 2, 1), 1.0);
        assert_eq!(p.move_cost(5, 0, 1), 2.0);
        assert_eq!(p.move_cost(5, 1, 1), 0.0);

        // Make the direct legs dear enough and it routes via city 1 instead.
        for d in 10..=12 {
            p.trip.as_mut().unwrap().1[d] = vec![9.0, 1.0, 0.0];
        }
        let s = solve(&p).unwrap();
        assert_eq!(stays(&s.plan), vec![(0, 7), (1, 3), (2, 3), (1, 3), (0, 14)]);
    }

    #[test]
    fn infeasible_returns_none() {
        let mut p = base(10);
        p.bounds = Some((1, 5, 9));
        p.pinned = vec![Some(0); 10];
        assert!(solve(&p).is_none());
    }
}

/// The rules restated at plan level, independently of the DP, so tests can
/// check any plan against them.
#[cfg(test)]
pub(crate) mod check {
    use super::Problem;

    pub(crate) struct Verdict {
        /// Preference minus travel, without last-resort penalties.
        pub score: f64,
        /// Stays cut short to reach a pin.
        pub last_resorts: usize,
    }

    /// `None` if the plan breaks a hard rule.
    pub(crate) fn evaluate(p: &Problem, plan: &[usize]) -> Option<Verdict> {
        assert_eq!(plan.len(), p.days);
        if (0..p.days).any(|d| !p.allowed(d, plan[d]) || p.pref[d][plan[d]] == f64::NEG_INFINITY) {
            return None;
        }

        if (1..p.days).any(|d| p.no_move[d] && plan[d] != plan[d - 1]) {
            return None;
        }

        // (city, first day, last day)
        let mut stays: Vec<(usize, usize, usize)> = Vec::new();
        for (d, &c) in plan.iter().enumerate() {
            match stays.last_mut() {
                Some(stay) if stay.0 == c => stay.2 = d,
                _ => stays.push((c, d, d)),
            }
        }
        // A first stay that continues from before the window counts as long.
        let continuing = p.start_city == Some(plan[0]);
        let lasts = |k: usize, need: usize| (k == 0 && continuing) || stays[k].2 - stays[k].1 + 1 >= need;

        let mut last_resorts = 0;
        for (k, &(c, _, last)) in stays.iter().enumerate() {
            if lasts(k, p.min_stay[c]) || p.pinned[last].is_some() {
                continue;
            }
            if last + 1 < p.days && p.pinned[last + 1].is_some() {
                last_resorts += 1;
            } else {
                return None;
            }
        }

        // Last day of the run of equal ids starting at `d`.
        let run_end = |ids: &[usize], d: usize| (d..p.days).take_while(|&e| ids[e] == ids[d]).last().unwrap();

        if let Some((c, lo, hi)) = p.bounds {
            let mut d = 0;
            while d < p.days {
                let end = run_end(&p.bound_period, d);
                let n = plan[d..=end].iter().filter(|&&x| x == c).count();
                if n > hi || (p.bound_min_applies[d] && n < lo) {
                    return None;
                }
                d = end + 1;
            }
        }

        if let Some((v, min_gap)) = p.visits {
            let mut d = 0;
            while d < p.days {
                let end = run_end(&p.visit_period, d);
                let arrival = stays.iter().enumerate().any(|(k, &(c, first, _))| {
                    c == v && (d..=end).contains(&first) && (k == 0 || lasts(k - 1, min_gap))
                });
                if p.visit_required[d] && !arrival {
                    return None;
                }
                d = end + 1;
            }
        }

        if let Some((c, max, already)) = p.max_gap {
            let mut away = already;
            for &x in plan {
                away = if x == c { 0 } else { away + 1 };
                if away > max {
                    return None;
                }
            }
        }

        let mut score = 0.0;
        let mut prev = p.start_city;
        for (d, &c) in plan.iter().enumerate() {
            score += p.pref[d][c] - prev.map_or(0.0, |from| p.move_cost(d, from, c));
            prev = Some(c);
        }
        Some(Verdict { score, last_resorts })
    }
}

/// Compares the DP against exhaustive search on small random problems.
#[cfg(test)]
mod oracle {
    use super::check::evaluate;
    use super::*;

    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
        fn chance(&mut self, one_in: usize) -> bool {
            self.below(one_in) == 0
        }
    }

    fn random_problem(rng: &mut Rng) -> Problem {
        let cities = 2 + rng.below(2);
        let days = 5 + rng.below(if cities == 2 { 8 } else { 5 });
        // Integer-valued so sums are exact and comparisons need no tolerance.
        let pref = (0..days)
            .map(|_| (0..cities).map(|_| rng.below(7) as f64 - 2.0).collect())
            .collect();
        let mut travel = vec![vec![0.0; cities]; cities];
        for a in 0..cities {
            for b in a + 1..cities {
                travel[a][b] = rng.below(5) as f64;
                travel[b][a] = travel[a][b];
            }
        }
        let mut pinned = vec![None; days];
        if rng.chance(2) {
            for _ in 0..1 + rng.below(2) {
                let (from, len, city) = (rng.below(days), 1 + rng.below(3), rng.below(cities));
                for slot in pinned.iter_mut().skip(from).take(len) {
                    *slot = Some(city);
                }
            }
        }
        // Split the window into 1-3 periods, each flagged on or off as a whole.
        let periods = |rng: &mut Rng| {
            let k = 1 + rng.below(3);
            let on: Vec<bool> = (0..k).map(|_| !rng.chance(4)).collect();
            let ids: Vec<usize> = (0..days).map(|d| d * k / days).collect();
            let flags: Vec<bool> = ids.iter().map(|&i| on[i]).collect();
            (ids, flags)
        };
        let (bound_period, bound_min_applies) = periods(rng);
        let (visit_period, visit_required) = periods(rng);
        let mut no_move = vec![false; days];
        if rng.chance(3) {
            let (from, len) = (1 + rng.below(days - 1), 1 + rng.below(3));
            no_move.iter_mut().skip(from).take(len).for_each(|d| *d = true);
        }
        Problem {
            days,
            cities,
            pref,
            travel,
            no_move,
            min_stay: (0..cities).map(|_| 1 + rng.below(3)).collect(),
            pinned,
            start_city: (!rng.chance(4)).then(|| rng.below(cities)),
            bounds: rng.chance(2).then(|| {
                let lo = rng.below(4);
                (rng.below(cities), lo, lo + rng.below(4))
            }),
            bound_period,
            bound_min_applies,
            visits: rng.chance(2).then(|| (rng.below(cities), rng.below(4))),
            visit_period,
            visit_required,
            max_gap: rng.chance(2).then(|| (rng.below(cities), 2 + rng.below(5), rng.below(4))),
            trip: None,
        }
    }

    /// Best (penalised objective) over every possible plan.
    fn brute_force(p: &Problem) -> Option<f64> {
        let mut best: Option<f64> = None;
        let mut plan = vec![0; p.days];
        loop {
            if let Some(v) = evaluate(p, &plan) {
                let objective = v.score - LAST_RESORT * v.last_resorts as f64;
                if best.is_none_or(|b| objective > b) {
                    best = Some(objective);
                }
            }
            // Next plan, counting in base `cities`.
            let mut d = 0;
            loop {
                if d == p.days {
                    return best;
                }
                plan[d] += 1;
                if plan[d] < p.cities {
                    break;
                }
                plan[d] = 0;
                d += 1;
            }
        }
    }

    #[test]
    fn matches_exhaustive_search() {
        let mut rng = Rng(0x9E3779B97F4A7C15);
        let (mut feasible, mut infeasible, mut last_resort) = (0, 0, 0);
        for case in 0..600 {
            let p = random_problem(&mut rng);
            let expected = brute_force(&p);
            let Some(sol) = solve(&p) else {
                assert!(expected.is_none(), "case {case}: solver missed a feasible plan");
                infeasible += 1;
                continue;
            };
            let verdict = evaluate(&p, &sol.plan)
                .unwrap_or_else(|| panic!("case {case}: solver plan {:?} breaks a rule", sol.plan));
            assert_eq!(sol.score, verdict.score, "case {case}: reported score");
            let objective = verdict.score - LAST_RESORT * verdict.last_resorts as f64;
            assert_eq!(Some(objective), expected, "case {case}: plan {:?} is not optimal", sol.plan);
            feasible += 1;
            last_resort += (verdict.last_resorts > 0) as usize;
        }
        // The generator must exercise all three outcomes, or the test proves little.
        assert!(feasible >= 150, "only {feasible} feasible cases");
        assert!(infeasible >= 50, "only {infeasible} infeasible cases");
        assert!(last_resort >= 5, "only {last_resort} last-resort cases");
    }

    /// Window lengths around the replay-chunk size, too long to brute-force.
    #[test]
    fn valid_at_every_chunk_boundary() {
        for days in [1, 2, 3, CHUNK - 1, CHUNK, CHUNK + 1, CHUNK + 2, 2 * CHUNK, 2 * CHUNK + 1, 3 * CHUNK + 5] {
            let mut rng = Rng(days as u64 + 1);
            let p = Problem {
                days,
                cities: 3,
                pref: (0..days).map(|_| (0..3).map(|_| rng.below(5) as f64).collect()).collect(),
                travel: vec![vec![0.0, 3.0, 4.0], vec![3.0, 0.0, 2.0], vec![4.0, 2.0, 0.0]],
                min_stay: vec![2, 3, 4],
                pinned: vec![None; days],
                start_city: Some(0),
                bounds: Some((1, 0, days / 3)),
                bound_period: vec![0; days],
                bound_min_applies: vec![true; days],
                visits: Some((2, 3)),
                visit_period: (0..days).map(|d| d * 2 / days).collect(),
                visit_required: vec![true; days],
                max_gap: Some((1, 12, 4)),
                trip: None,
                no_move: (0..days).map(|d| d % 9 == 4).collect(),
            };
            match solve(&p) {
                Some(sol) => {
                    let v = evaluate(&p, &sol.plan).unwrap_or_else(|| panic!("{days} days: invalid plan"));
                    assert_eq!(v.last_resorts, 0, "{days} days");
                    assert_eq!(sol.score, v.score, "{days} days");
                }
                // Windows too short to fit the rules are legitimately infeasible.
                None => assert!(days < CHUNK - 1, "{days} days: unexpectedly infeasible"),
            }
        }
    }
}
