//! Draws random trips to countries not yet visited.

use std::collections::HashSet;

use crate::config::{Config, Trip};
use crate::countries::{self, COUNTRIES};
use crate::solver::Problem;

pub const MIN_DAYS: usize = 10;
pub const MAX_DAYS: usize = 14;
/// Days kept clear between a surprise trip and any other trip.
pub const SPACING: usize = 21;

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        // Scramble so nearby seeds diverge, and avoid the all-zero state.
        Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1)
    }
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Countries already covered: the `visited` list plus every saved trip.
pub fn visited(cfg: &Config) -> Result<HashSet<&'static str>, String> {
    let mut seen = HashSet::new();
    for name in cfg.visited.iter().chain(cfg.trips.iter().map(|t| &t.country)) {
        let country = countries::find(name).ok_or_else(|| format!("unknown country '{name}'"))?;
        seen.insert(country.name);
    }
    Ok(seen)
}

/// A country to visit and how many days to spend there.
pub struct Pick {
    pub country: &'static str,
    pub len: usize,
}

/// Draws `n` unvisited countries, each with a random length of 10-14 days.
pub fn pick(cfg: &Config, n: usize, rng: &mut Rng) -> Result<Vec<Pick>, String> {
    let seen = visited(cfg)?;
    let mut pool: Vec<&'static str> =
        COUNTRIES.iter().map(|c| c.name).filter(|name| !seen.contains(name)).collect();
    if pool.len() < n {
        return Err(format!("only {} unvisited countries left, cannot draw {n}", pool.len()));
    }
    let mut picks = Vec::new();
    for _ in 0..n {
        let country = pool.swap_remove(rng.below(pool.len()));
        picks.push(Pick { country, len: MIN_DAYS + rng.below(MAX_DAYS - MIN_DAYS + 1) });
    }
    Ok(picks)
}

/// `free[d]`: day d may be part of a new trip. Pinned days, holiday weeks and
/// anything within `SPACING` days of an existing trip are not.
fn free_days(cfg: &Config) -> Result<Vec<bool>, String> {
    let mut free: Vec<bool> = cfg.pinned()?.iter().map(Option::is_none).collect();
    for trip in &cfg.trips {
        if let Some((from, to)) = cfg.day_range(trip.from, trip.to) {
            block(&mut free, from, to);
        }
    }
    for (_, from, to) in cfg.holiday_blocks()? {
        free.iter_mut().take(to + 1).skip(from).for_each(|slot| *slot = false);
    }
    Ok(free)
}

/// Marks a trip on `from..=to`, and the spacing either side of it, as taken.
fn block(free: &mut [bool], from: usize, to: usize) {
    let hi = (to + SPACING).min(free.len().saturating_sub(1));
    free.iter_mut().take(hi + 1).skip(from.saturating_sub(SPACING)).for_each(|slot| *slot = false);
}

fn no_room(n: usize) -> String {
    format!("no room for {n} trips of {MIN_DAYS}-{MAX_DAYS} days spaced {SPACING} days apart")
}

/// Puts each pick on random free dates.
pub fn draw(cfg: &Config, n: usize, rng: &mut Rng) -> Result<Vec<Trip>, String> {
    let days = cfg.num_days();
    let mut free = free_days(cfg)?;
    let mut trips = Vec::new();
    for Pick { country, len } in pick(cfg, n, rng)? {
        let starts: Vec<usize> = (0..days.saturating_sub(len - 1))
            .filter(|&s| free[s..s + len].iter().all(|&f| f))
            .collect();
        if starts.is_empty() {
            return Err(no_room(n));
        }
        let start = starts[rng.below(starts.len())];
        block(&mut free, start, start + len - 1);
        trips.push(Trip { country: country.to_string(), from: cfg.date(start), to: cfg.date(start + len - 1) });
    }
    trips.sort_by_key(|t| t.from);
    Ok(trips)
}

/// Chooses dates for each pick against `plan`, the best plan without them.
///
/// Greedy: each round takes the (trip, dates) pair that costs the plan least,
/// counting the value of the days given up and the flights added, less any
/// direct flight the trip replaces. A trip sits inside one stay, at its edge
/// or leaving at least a minimum stay either side, and never swallows a whole
/// stay, since short stays are usually there to satisfy a rule. The caller
/// then re-solves around the chosen dates, so the result is always a valid
/// plan; the dates themselves are a good choice, not a proven optimum.
pub fn place(cfg: &Config, p: &Problem, plan: &[usize], picks: &[Pick]) -> Result<Vec<Trip>, String> {
    let days = plan.len();
    let node = cfg.trip_node();
    let mut free = free_days(cfg)?;
    // `None` marks a day already given to a trip.
    let mut plan: Vec<Option<usize>> = plan.iter().map(|&c| (c != node).then_some(c)).collect();

    // cost[k][city]: travel penalty between pick k's destination and a city.
    let mut cost: Vec<Vec<f64>> = Vec::new();
    for pick in picks {
        let trip = Trip { country: pick.country.to_string(), from: cfg.start, to: cfg.start };
        let mut row = Vec::new();
        for city in 0..cfg.cities.len() {
            row.push(cfg.trip_hours(&trip, city)? * cfg.hour_penalty);
        }
        cost.push(row);
    }

    let mut todo: Vec<usize> = (0..picks.len()).collect();
    let mut trips = Vec::new();
    while !todo.is_empty() {
        // First and last day of the stay each day belongs to.
        let (mut first, mut last) = (vec![0; days], vec![0; days]);
        for d in 0..days {
            first[d] = if d > 0 && plan[d] == plan[d - 1] { first[d - 1] } else { d };
        }
        for d in (0..days).rev() {
            last[d] = if d + 1 < days && plan[d] == plan[d + 1] { last[d + 1] } else { d };
        }
        let mut taken = vec![0usize; days + 1];
        for d in 0..days {
            taken[d + 1] = taken[d] + !free[d] as usize;
        }

        let mut best: Option<(f64, usize, usize)> = None;
        for (pos, &k) in todo.iter().enumerate() {
            let len = picks[k].len;
            for a in 0..days.saturating_sub(len - 1) {
                let b = a + len - 1;
                let Some(c) = plan[a].filter(|_| taken[b + 1] == taken[a] && last[a] >= b) else { continue };
                let (before, after) = (a - first[a], last[a] - b);
                let fits = |n: usize| n == 0 || n >= p.min_stay[c];
                if !fits(before) || !fits(after) || (before == 0 && after == 0) {
                    continue;
                }
                let prev = if before > 0 { Some(c) } else if a > 0 { plan[a - 1] } else { p.start_city };
                let next = if after > 0 { Some(c) } else { plan.get(b + 1).copied().flatten() };
                let mut gain = -(a..=b).map(|d| p.pref[d][c]).sum::<f64>();
                gain -= prev.map_or(0.0, |x| cost[k][x]) + next.map_or(0.0, |x| cost[k][x]);
                if let (Some(x), Some(y)) = (prev, next) {
                    gain += p.travel[x][y];
                }
                if best.is_none_or(|(g, _, _)| gain > g) {
                    best = Some((gain, pos, a));
                }
            }
        }
        let (_, pos, a) = best.ok_or_else(|| no_room(picks.len()))?;
        let k = todo.swap_remove(pos);
        let b = a + picks[k].len - 1;
        block(&mut free, a, b);
        plan[a..=b].fill(None);
        trips.push(Trip { country: picks[k].country.to_string(), from: cfg.date(a), to: cfg.date(b) });
    }
    trips.sort_by_key(|t| t.from);
    Ok(trips)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::Pin;

    fn cfg() -> Config {
        let mut c: Config = toml::from_str(include_str!("../planner.toml")).unwrap();
        (c.start, c.end) = ("2027-01-01".parse().unwrap(), "2027-12-31".parse().unwrap());
        c
    }

    #[test]
    fn draws_valid_trips() {
        for seed in 0..200 {
            let mut c = cfg();
            c.pins.push(Pin::parse("sf:2027-05-01..2027-06-15").unwrap());
            let pinned = c.pinned().unwrap();
            let holidays = c.holiday_blocks().unwrap();
            assert!(!holidays.is_empty());
            let trips = draw(&c, 5, &mut Rng::new(seed)).unwrap();
            assert_eq!(trips.len(), 5);
            let seen = visited(&c).unwrap();
            for (k, t) in trips.iter().enumerate() {
                let (from, to) = c.day_range(t.from, t.to).unwrap();
                assert!((MIN_DAYS..=MAX_DAYS).contains(&(to - from + 1)), "seed {seed}");
                assert!(t.from >= c.start && t.to <= c.end, "seed {seed}");
                assert!(pinned[from..=to].iter().all(Option::is_none), "seed {seed}: overlaps a pin");
                assert!(holidays.iter().all(|&(_, a, b)| to < a || from > b), "seed {seed}: overlaps a holiday");
                let country = countries::find(&t.country).unwrap();
                assert!(!seen.contains(country.name), "seed {seed}: {} already visited", t.country);
                if k > 0 {
                    let gap = (t.from - trips[k - 1].to).num_days() as usize - 1;
                    assert!(gap >= SPACING, "seed {seed}: trips {gap} days apart");
                    assert!(trips[..k].iter().all(|o| o.country != t.country), "seed {seed}: repeat");
                }
            }
        }
    }

    #[test]
    fn every_unvisited_country_can_be_drawn() {
        let c = cfg();
        let mut drawn = HashSet::new();
        for seed in 0..600 {
            drawn.extend(draw(&c, 5, &mut Rng::new(seed)).unwrap().into_iter().map(|t| t.country));
        }
        assert_eq!(drawn.len(), COUNTRIES.len() - visited(&c).unwrap().len());
    }

    #[test]
    fn same_seed_same_trips() {
        let c = cfg();
        let key = |trips: Vec<Trip>| trips.into_iter().map(|t| (t.country, t.from, t.to)).collect::<Vec<_>>();
        let a = key(draw(&c, 4, &mut Rng::new(7)).unwrap());
        assert_eq!(a, key(draw(&c, 4, &mut Rng::new(7)).unwrap()));
        assert_ne!(a, key(draw(&c, 4, &mut Rng::new(8)).unwrap()));
    }

    #[test]
    fn skips_visited_and_saved_trips() {
        let mut c = cfg();
        // Everything visited except Japan.
        c.visited = COUNTRIES.iter().map(|x| x.name.to_string()).filter(|n| n != "Japan").collect();
        let trips = draw(&c, 1, &mut Rng::new(1)).unwrap();
        assert_eq!(trips[0].country, "Japan");
        c.trips.push(trips[0].clone());
        assert!(draw(&c, 1, &mut Rng::new(1)).unwrap_err().contains("only 0 unvisited countries left"));
    }

    #[test]
    fn keeps_clear_of_saved_trips() {
        let mut c = cfg();
        c.trips.push(Trip { country: "Japan".into(), from: "2027-06-01".parse().unwrap(), to: "2027-06-12".parse().unwrap() });
        let (saved_from, saved_to) = c.day_range(c.trips[0].from, c.trips[0].to).unwrap();
        for seed in 0..100 {
            for t in draw(&c, 3, &mut Rng::new(seed)).unwrap() {
                let (from, to) = c.day_range(t.from, t.to).unwrap();
                assert!(to + SPACING < saved_from || from > saved_to + SPACING, "seed {seed}");
            }
        }
    }

    #[test]
    fn reports_when_there_is_no_room() {
        let mut c = cfg();
        c.end = "2027-01-20".parse().unwrap();
        assert!(draw(&c, 2, &mut Rng::new(1)).unwrap_err().contains("no room"));
        let mut c = cfg();
        c.visited.push("Atlantis".into());
        assert!(draw(&c, 1, &mut Rng::new(1)).unwrap_err().contains("unknown country 'Atlantis'"));
    }

    fn check_trips(c: &Config, trips: &[Trip], label: &str) {
        let pinned = c.pinned().unwrap();
        let holidays = c.holiday_blocks().unwrap();
        for (k, t) in trips.iter().enumerate() {
            let (from, to) = c.day_range(t.from, t.to).unwrap();
            assert!((MIN_DAYS..=MAX_DAYS).contains(&(to - from + 1)), "{label}");
            assert!(t.from >= c.start && t.to <= c.end, "{label}");
            assert!(pinned[from..=to].iter().all(Option::is_none), "{label}: overlaps a pin");
            assert!(holidays.iter().all(|&(_, a, b)| to < a || from > b), "{label}: overlaps a holiday");
            if k > 0 {
                assert!((t.from - trips[k - 1].to).num_days() as usize > SPACING, "{label}: too close");
            }
        }
    }

    #[test]
    fn place_takes_the_least_valuable_days() {
        // Everyone in Dubai all year: its worst days are July and August (-4 a day).
        let c = cfg();
        let p = c.problem().unwrap();
        let dubai = c.city_index("dubai").unwrap();
        let picks = [Pick { country: "Japan", len: 12 }];
        let trips = place(&c, &p, &vec![dubai; p.days], &picks).unwrap();
        check_trips(&c, &trips, "one trip");
        let month = |d: chrono::NaiveDate| chrono::Datelike::month(&d);
        assert!((7..=8).contains(&month(trips[0].from)) && (7..=8).contains(&month(trips[0].to)), "{:?}", trips[0]);

        // Many trips still respect pins, holidays and spacing.
        let mut c = cfg();
        c.pins.push(Pin::parse("dubai:2027-07-01..2027-08-31").unwrap());
        let picks: Vec<Pick> = ["Japan", "Peru", "Kenya", "Norway", "Fiji", "Chile"].map(|country| Pick { country, len: 14 }).into();
        let trips = place(&c, &p, &vec![dubai; p.days], &picks).unwrap();
        assert_eq!(trips.len(), 6);
        check_trips(&c, &trips, "six trips");
    }

    #[test]
    fn place_prefers_the_gap_between_two_stays() {
        // Dubai until June, then SF. Belgium lies between them, so the trip
        // goes at the boundary and replaces the direct flight.
        let mut c = cfg();
        c.holidays.clear();
        let mut p = c.problem().unwrap();
        // Flat preferences, so only the flights decide.
        p.pref = vec![vec![1.0; p.cities]; p.days];
        let (dubai, sf) = (c.city_index("dubai").unwrap(), c.city_index("sf").unwrap());
        let plan: Vec<usize> = (0..p.days).map(|d| if d < 180 { dubai } else { sf }).collect();
        let trips = place(&c, &p, &plan, &[Pick { country: "Belgium", len: 10 }]).unwrap();
        let (from, to) = c.day_range(trips[0].from, trips[0].to).unwrap();
        assert!(to == 179 || from == 180, "days {from}..={to}");
    }

    #[test]
    fn place_never_swallows_or_strands_a_stay() {
        // 12-day stays alternating: a 10-day trip would leave a 2-day stub, and
        // a 12-day trip would swallow a stay, so neither fits anywhere.
        let c = cfg();
        let p = c.problem().unwrap();
        let (dubai, canggu) = (c.city_index("dubai").unwrap(), c.city_index("canggu").unwrap());
        let plan: Vec<usize> = (0..p.days).map(|d| if d / 12 % 2 == 0 { dubai } else { canggu }).collect();
        for len in [10, 12] {
            assert!(place(&c, &p, &plan, &[Pick { country: "Japan", len }]).unwrap_err().contains("no room"));
        }
    }

    #[test]
    fn placed_dates_beat_random_dates() {
        use crate::solver::solve;
        let c = cfg();
        let base = c.problem().unwrap();
        let plan = solve(&base).unwrap().plan;
        let score = |trips: Vec<Trip>| {
            let mut c = cfg();
            check_trips(&c, &trips, "scored");
            c.trips = trips;
            solve(&c.problem().unwrap()).map(|s| s.score)
        };
        let picks = pick(&c, 6, &mut Rng::new(11)).unwrap();
        let placed = score(place(&c, &base, &plan, &picks).unwrap()).expect("placed trips must be feasible");
        // The same countries and lengths on random dates.
        let random = score(draw(&c, 6, &mut Rng::new(11)).unwrap());
        assert!(random.is_none_or(|r| placed > r), "placed {placed} vs random {random:?}");
    }
}
