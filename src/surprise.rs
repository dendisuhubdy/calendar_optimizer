//! Draws random trips to countries not yet visited.

use std::collections::HashSet;

use crate::config::{Config, Trip};
use crate::countries::{self, COUNTRIES};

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

/// Picks `n` trips of 10-14 days to unvisited countries, on days that are not
/// pinned or in a holiday week, and at least `SPACING` days from any other trip.
pub fn draw(cfg: &Config, n: usize, rng: &mut Rng) -> Result<Vec<Trip>, String> {
    let days = cfg.num_days();
    let seen = visited(cfg)?;
    let mut pool: Vec<&str> = COUNTRIES
        .iter()
        .map(|c| c.name)
        .filter(|name| !seen.contains(name))
        .collect();

    // free[d]: day d may be part of a new trip.
    let mut free: Vec<bool> = cfg.pinned()?.iter().map(Option::is_none).collect();
    let block = |free: &mut Vec<bool>, from: usize, to: usize| {
        let (lo, hi) = (from.saturating_sub(SPACING), (to + SPACING).min(days.saturating_sub(1)));
        for slot in free.iter_mut().take(hi + 1).skip(lo) {
            *slot = false;
        }
    };
    for trip in &cfg.trips {
        if let Some((from, to)) = cfg.day_range(trip.from, trip.to) {
            block(&mut free, from, to);
        }
    }
    for (_, from, to) in cfg.holiday_blocks()? {
        free.iter_mut().take(to + 1).skip(from).for_each(|slot| *slot = false);
    }

    let mut trips = Vec::new();
    for _ in 0..n {
        if pool.is_empty() {
            return Err("no unvisited countries left to draw from".into());
        }
        let len = MIN_DAYS + rng.below(MAX_DAYS - MIN_DAYS + 1);
        let starts: Vec<usize> = (0..days.saturating_sub(len - 1))
            .filter(|&s| free[s..s + len].iter().all(|&f| f))
            .collect();
        if starts.is_empty() {
            return Err(format!(
                "no room for {n} trips of {MIN_DAYS}-{MAX_DAYS} days spaced {SPACING} days apart"
            ));
        }
        let start = starts[rng.below(starts.len())];
        let country = pool.swap_remove(rng.below(pool.len()));
        block(&mut free, start, start + len - 1);
        trips.push(Trip {
            country: country.to_string(),
            from: cfg.date(start),
            to: cfg.date(start + len - 1),
        });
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
        assert!(draw(&c, 1, &mut Rng::new(1)).unwrap_err().contains("no unvisited countries"));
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
}
