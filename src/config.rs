use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Serialize};

use crate::state::{self, Stay};

use crate::countries;
use crate::solver::Problem;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// First day planned. Defaults to today.
    #[serde(default = "today")]
    pub start: NaiveDate,
    /// Last day planned. Defaults to 31 December two years after `start`;
    /// call `resolve_end` once `start` is final.
    #[serde(default = "unset")]
    pub end: NaiveDate,
    pub start_city: Option<String>,
    pub hour_penalty: f64,
    /// Score per day for staying where the previous calendar had you, so a
    /// rerun changes only what it has to. 0 ignores the previous calendar.
    #[serde(default = "default_keep")]
    pub keep_previous: f64,
    /// The calendar from the last run, loaded from the state file.
    #[serde(skip)]
    pub previous: Vec<Stay>,
    /// Days hotter than a threshold lose score in cities with temperature data.
    pub heat: Option<Heat>,
    /// Fly private: uses each flight's `jet_hours` where given.
    #[serde(default)]
    pub own_jet: bool,
    pub cities: Vec<City>,
    #[serde(default)]
    pub flights: Vec<Flight>,
    pub day_bounds: Option<DayBounds>,
    pub visits: Option<Visits>,
    pub max_gap: Option<MaxGap>,
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// Yearly weeks spent in one place, with no flights and no surprise trips.
    #[serde(default)]
    pub holidays: Vec<Holiday>,
    /// Yearly dates with places to aim for and places to avoid.
    #[serde(default)]
    pub occasions: Vec<Occasion>,
    /// Countries already visited, never drawn as surprise trips.
    #[serde(default)]
    pub visited: Vec<String>,
    /// One-off trips abroad; each also counts its country as visited.
    #[serde(default)]
    pub trips: Vec<Trip>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Holiday {
    pub id: String,
    pub name: String,
    /// Month and day, `MM-DD`; repeats every year in the window.
    pub date: String,
    /// Length of the block, centred on the date.
    #[serde(default = "week")]
    pub days: usize,
}

fn week() -> usize {
    7
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Occasion {
    pub name: String,
    /// Month and day, `MM-DD`; repeats every year in the window.
    pub date: String,
    /// Cities that earn `bonus` on the day. A preference, not a rule.
    #[serde(default)]
    pub prefer: Vec<String>,
    /// Cities that are forbidden on the day.
    #[serde(default)]
    pub never: Vec<String>,
    #[serde(default = "default_bonus")]
    pub bonus: f64,
}

fn default_bonus() -> f64 {
    10.0
}

/// Parses `MM-DD`; `what` names the entry in error messages.
fn month_day(what: &str, date: &str) -> Result<(u32, u32), String> {
    let bad = || format!("'{what}': date '{date}' is not MM-DD");
    let (m, d) = date.split_once('-').ok_or_else(bad)?;
    let (m, d): (u32, u32) = (m.parse().map_err(|_| bad())?, d.parse().map_err(|_| bad())?);
    // 2024 is a leap year, so this accepts 02-29.
    NaiveDate::from_ymd_opt(2024, m, d).map(|_| (m, d)).ok_or_else(bad)
}

impl Holiday {
    /// Parses `id=MM-DD`, as given to `--holiday`.
    pub fn parse(s: &str) -> Result<(String, String), String> {
        let (id, date) = s.split_once('=').ok_or_else(|| format!("holiday '{s}': expected ID=MM-DD"))?;
        Ok((id.to_string(), date.to_string()))
    }
}

#[derive(Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct Trip {
    pub country: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

fn default_keep() -> f64 {
    0.5
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Heat {
    /// Expected daily high, in Celsius, above which a day counts as hot.
    pub above: f64,
    /// Score a hot day loses.
    pub penalty: f64,
}

/// Expected high on a date, interpolated between mid-month averages.
pub fn daily_high(monthly: &[f64; 12], date: NaiveDate) -> f64 {
    let next_month = if date.month() == 12 {
        NaiveDate::from_ymd_opt(date.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(date.year(), date.month() + 1, 1)
    };
    let month_days = (next_month.unwrap() - date.with_day(1).unwrap()).num_days() as f64;
    // Position in months, with each month's average sitting at its middle.
    let x = date.month0() as f64 + (date.day0() as f64 + 0.5) / month_days - 0.5;
    let (i, f) = (x.floor(), x - x.floor());
    let at = |m: f64| monthly[m.rem_euclid(12.0) as usize];
    at(i) * (1.0 - f) + at(i + 1.0) * f
}

fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

fn unset() -> NaiveDate {
    NaiveDate::MAX
}

/// Parses a date as `2026-12-05`, `5 December 2026`, `5 Dec 2026` or `December 5 2026`.
pub fn parse_date(s: &str) -> Result<NaiveDate, String> {
    let s = s.trim().replace(',', "");
    ["%Y-%m-%d", "%d %B %Y", "%d %b %Y", "%B %d %Y", "%b %d %Y"]
        .iter()
        .find_map(|f| NaiveDate::parse_from_str(&s, f).ok())
        .ok_or_else(|| format!("bad date '{s}': use e.g. '5 December 2026' or 2026-12-05"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct City {
    pub id: String,
    pub name: String,
    pub min_stay: usize,
    pub monthly: [f64; 12],
    /// Needed only to estimate flights to trip destinations.
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    /// Average daily high for each month, in Celsius; used by `[heat]`.
    pub high_c: Option<[f64; 12]>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flight {
    pub a: String,
    pub b: String,
    /// Commercial door-to-door hours, including any layover.
    pub hours: f64,
    /// Hours on your own jet, including fuel stops. Defaults to `hours`.
    pub jet_hours: Option<f64>,
    /// Where the route connects; several entries are alternatives.
    #[serde(default)]
    pub via: Vec<String>,
    /// Hours on the ground at the connection, already included in `hours`.
    pub stop_hours: Option<f64>,
    /// The same for `jet_hours`. Defaults to `stop_hours`.
    pub jet_stop_hours: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DayBounds {
    pub city: String,
    pub min: usize,
    /// Leave out for no maximum.
    pub max: Option<usize>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Visits {
    pub city: String,
    /// Who or what the visits are for; heads their section of the report.
    pub name: Option<String>,
    pub count: usize,
    #[serde(default)]
    pub min_gap: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaxGap {
    pub city: String,
    /// Longest allowed run of consecutive days away.
    pub days: usize,
    /// Last day spent in the city before the window starts.
    pub last_visit: Option<NaiveDate>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub city: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Pin {
    /// Parses where you are now: `City, 5 December 2026 - 10 January 2027`.
    /// An end date before the start is taken to mean the following year.
    pub fn parse_current(s: &str) -> Result<Pin, String> {
        let usage = || format!("'{s}': expected 'City, start date - end date'");
        let (city, range) = s.split_once(',').ok_or_else(usage)?;
        let (from, to) = range.split_once(" - ").ok_or_else(usage)?;
        let (from, mut to) = (parse_date(from)?, parse_date(to)?);
        if to < from {
            let next_year = to.with_year(to.year() + 1).filter(|d| *d >= from).ok_or_else(|| {
                format!("'{s}': ends before it starts")
            })?;
            eprintln!("note: {to} is before {from}; reading the end date as {next_year}");
            to = next_year;
        }
        Ok(Pin { city: city.trim().to_string(), from, to, note: Some("current".into()) })
    }

    /// Parses `city:YYYY-MM-DD..YYYY-MM-DD` or `city:YYYY-MM-DD`.
    pub fn parse(s: &str) -> Result<Pin, String> {
        let (city, range) = s
            .split_once(':')
            .ok_or_else(|| format!("pin '{s}': expected city:FROM..TO"))?;
        let (from, to) = range.split_once("..").unwrap_or((range, range));
        let date = |d: &str| {
            d.parse::<NaiveDate>()
                .map_err(|e| format!("pin '{s}': bad date '{d}': {e}"))
        };
        Ok(Pin { city: city.to_string(), from: date(from)?, to: date(to)?, note: None })
    }
}

impl Config {
    /// If the config gave no `end`, plans to 31 December two years after `start`.
    pub fn resolve_end(&mut self) {
        if self.end == unset() {
            self.end = NaiveDate::from_ymd_opt(self.start.year() + 2, 12, 31).expect("valid date");
        }
    }

    /// Looks a city up by id or by display name.
    pub fn city_index(&self, id: &str) -> Result<usize, String> {
        let is = |c: &City| c.id.eq_ignore_ascii_case(id) || c.name.eq_ignore_ascii_case(id);
        self.cities.iter().position(is).ok_or_else(|| {
            let known: Vec<_> = self.cities.iter().map(|c| c.id.as_str()).collect();
            format!("unknown city '{id}' (known: {})", known.join(", "))
        })
    }

    pub fn num_days(&self) -> usize {
        ((self.end - self.start).num_days() + 1).max(0) as usize
    }

    pub fn date(&self, day: usize) -> NaiveDate {
        self.start + chrono::Duration::days(day as i64)
    }

    /// Sets a holiday's date by id, adding the holiday if the id is new.
    pub fn set_holiday(&mut self, id: &str, date: &str) {
        match self.holidays.iter_mut().find(|h| h.id.eq_ignore_ascii_case(id)) {
            Some(h) => h.date = date.to_string(),
            None => self.holidays.push(Holiday {
                id: id.to_string(),
                name: id.to_string(),
                date: date.to_string(),
                days: week(),
            }),
        }
    }

    /// Every holiday block inside the window: (holiday index, first day, last day).
    pub fn holiday_blocks(&self) -> Result<Vec<(usize, usize, usize)>, String> {
        let mut blocks = Vec::new();
        for (i, h) in self.holidays.iter().enumerate() {
            let (m, d) = month_day(&h.id, &h.date)?;
            if h.days == 0 {
                return Err(format!("holiday '{}': days must be at least 1", h.id));
            }
            // A block near New Year can reach into the window from either side.
            for year in self.start.year() - 1..=self.end.year() + 1 {
                let Some(date) = NaiveDate::from_ymd_opt(year, m, d) else { continue };
                let from = date - chrono::Duration::days((h.days / 2) as i64);
                let to = from + chrono::Duration::days(h.days as i64 - 1);
                if let Some((from, to)) = self.day_range(from, to) {
                    blocks.push((i, from, to));
                }
            }
        }
        blocks.sort_by_key(|b| b.1);
        Ok(blocks)
    }

    /// Whether a city's expected high on `day` is above the heat threshold.
    pub fn is_hot(&self, city: usize, day: usize) -> bool {
        match (&self.heat, &self.cities[city].high_c) {
            (Some(heat), Some(high)) => daily_high(high, self.date(day)) > heat.above,
            _ => false,
        }
    }

    /// A city's hot spells inside the window, as (first day, last day).
    pub fn hot_spells(&self, city: usize) -> Vec<(usize, usize)> {
        let mut spells: Vec<(usize, usize)> = Vec::new();
        for day in (0..self.num_days()).filter(|&d| self.is_hot(city, d)) {
            match spells.last_mut() {
                Some(spell) if spell.1 + 1 == day => spell.1 = day,
                _ => spells.push((day, day)),
            }
        }
        spells
    }

    /// The city the previous calendar had on `day`, if it is still a known city.
    pub fn previous_city(&self, day: usize) -> Option<usize> {
        let id = state::city_on(&self.previous, self.date(day))?;
        self.cities.iter().position(|c| c.id.eq_ignore_ascii_case(id))
    }

    /// Every occasion inside the window: (occasion index, day).
    pub fn occasion_days(&self) -> Result<Vec<(usize, usize)>, String> {
        let mut out = Vec::new();
        for (i, o) in self.occasions.iter().enumerate() {
            let (m, d) = month_day(&o.name, &o.date)?;
            for year in self.start.year()..=self.end.year() {
                let day = NaiveDate::from_ymd_opt(year, m, d).and_then(|date| self.day_range(date, date));
                out.extend(day.map(|(day, _)| (i, day)));
            }
        }
        out.sort_by_key(|o| o.1);
        Ok(out)
    }

    /// Index of the node that stands for trips, one past the real cities.
    pub fn trip_node(&self) -> usize {
        self.cities.len()
    }

    pub fn trip_on(&self, date: NaiveDate) -> Option<&Trip> {
        self.trips.iter().find(|t| t.from <= date && date <= t.to)
    }

    /// The part of `from..=to` inside the window, as day indices.
    pub fn day_range(&self, from: NaiveDate, to: NaiveDate) -> Option<(usize, usize)> {
        if to < self.start || from > self.end || to < from {
            return None;
        }
        let day = |d: NaiveDate| (d - self.start).num_days() as usize;
        Some((day(from.max(self.start)), day(to.min(self.end))))
    }

    /// Estimated flight hours between a trip's destination and a city.
    pub fn trip_hours(&self, trip: &Trip, city: usize) -> Result<f64, String> {
        let dest = countries::find(&trip.country)
            .ok_or_else(|| format!("trip: unknown country '{}'", trip.country))?;
        let c = &self.cities[city];
        match (c.lat, c.lon) {
            (Some(lat), Some(lon)) if self.own_jet => Ok(countries::jet_hours(lat, lon, dest.lat, dest.lon)),
            (Some(lat), Some(lon)) => Ok(countries::flight_hours(lat, lon, dest.lat, dest.lon)),
            _ => Err(format!("city '{}' needs lat and lon to plan trips", c.id)),
        }
    }

    /// Pins trip days to the trip node and returns each trip day's travel
    /// penalty to every city.
    fn place_trips(&self, pinned: &mut [Option<usize>]) -> Result<Vec<Vec<f64>>, String> {
        let node = self.trip_node();
        let mut cost = vec![Vec::new(); pinned.len()];
        for trip in &self.trips {
            if trip.to < trip.from {
                return Err(format!("trip to {}: ends before it starts", trip.country));
            }
            let mut row = Vec::new();
            for city in 0..self.cities.len() {
                row.push(self.trip_hours(trip, city)? * self.hour_penalty);
            }
            row.push(0.0);
            // Trips outside the window stay in the file as a record of where you have been.
            let Some((from, to)) = self.day_range(trip.from, trip.to) else { continue };
            for day in from..=to {
                if pinned[day].is_some() {
                    return Err(format!(
                        "trip to {} overlaps a pin or another trip on {}",
                        trip.country,
                        self.date(day)
                    ));
                }
                pinned[day] = Some(node);
                cost[day] = row.clone();
            }
            // Back-to-back trips would merge into one stay with the wrong flights.
            let touches = |day: Option<&Option<usize>>| day.is_some_and(|p| *p == Some(node));
            if touches(from.checked_sub(1).and_then(|d| pinned.get(d))) || touches(pinned.get(to + 1)) {
                return Err(format!("trip to {} must not touch another trip", trip.country));
            }
        }
        Ok(cost)
    }

    /// The configured route between two cities, in either direction.
    fn route(&self, a: usize, b: usize) -> Option<&Flight> {
        let (a, b) = (&self.cities[a].id, &self.cities[b].id);
        let is = |x: &String, y: &String| x.eq_ignore_ascii_case(y);
        self.flights.iter().find(|f| (is(&f.a, a) && is(&f.b, b)) || (is(&f.a, b) && is(&f.b, a)))
    }

    /// Connection points on the route between two cities.
    pub fn via(&self, a: usize, b: usize) -> &[String] {
        self.route(a, b).map_or(&[], |f| &f.via)
    }

    /// Hours spent on the ground at the connection, if the route has one.
    pub fn stop_hours(&self, a: usize, b: usize) -> Option<f64> {
        let f = self.route(a, b)?;
        if self.own_jet { f.jet_stop_hours.or(f.stop_hours) } else { f.stop_hours }
    }

    /// Flight hours between every pair of cities.
    pub fn hours(&self) -> Result<Vec<Vec<f64>>, String> {
        let n = self.cities.len();
        let mut hours = vec![vec![f64::NAN; n]; n];
        for (i, row) in hours.iter_mut().enumerate() {
            row[i] = 0.0;
        }
        for f in &self.flights {
            let (a, b) = (self.city_index(&f.a)?, self.city_index(&f.b)?);
            let h = if self.own_jet { f.jet_hours.unwrap_or(f.hours) } else { f.hours };
            if f.stop_hours.is_some_and(|s| s >= f.hours) || f.jet_stop_hours.is_some_and(|s| s >= h) {
                return Err(format!("flight {}-{}: the stop is longer than the whole journey", f.a, f.b));
            }
            hours[a][b] = h;
            hours[b][a] = h;
        }
        for (a, row) in hours.iter().enumerate() {
            for (b, h) in row.iter().enumerate() {
                if h.is_nan() {
                    return Err(format!(
                        "no [[flights]] entry between '{}' and '{}'",
                        self.cities[a].id, self.cities[b].id
                    ));
                }
            }
        }
        Ok(hours)
    }

    /// Which city each day is pinned to, if any.
    pub fn pinned(&self) -> Result<Vec<Option<usize>>, String> {
        let mut pinned: Vec<Option<usize>> = vec![None; self.num_days()];
        for pin in &self.pins {
            let city = self.city_index(&pin.city)?;
            if pin.to < pin.from {
                return Err(format!("pin {}..{}: ends before it starts", pin.from, pin.to));
            }
            if pin.to < self.start || pin.from > self.end {
                eprintln!("warning: pin {}..{} is outside the planning window", pin.from, pin.to);
                continue;
            }
            let from = (pin.from.max(self.start) - self.start).num_days() as usize;
            let to = (pin.to.min(self.end) - self.start).num_days() as usize;
            for (day, slot) in pinned.iter_mut().enumerate().take(to + 1).skip(from) {
                if slot.is_some_and(|other| other != city) {
                    return Err(format!(
                        "{} is pinned to both '{}' and '{}'",
                        self.date(day),
                        self.cities[slot.unwrap()].id,
                        self.cities[city].id
                    ));
                }
                *slot = Some(city);
            }
        }
        Ok(pinned)
    }

    pub fn problem(&self) -> Result<Problem, String> {
        let days = self.num_days();
        if days == 0 {
            return Err("end is before start".into());
        }
        if self.cities.is_empty() {
            return Err("no cities configured".into());
        }
        let hours = self.hours()?;
        let mut pref: Vec<Vec<f64>> = (0..days)
            .map(|d| {
                let month = self.date(d).month0() as usize;
                self.cities.iter().map(|c| c.monthly[month]).collect()
            })
            .collect();
        let mut travel: Vec<Vec<f64>> = hours
            .iter()
            .map(|row| row.iter().map(|h| h * self.hour_penalty).collect())
            .collect();
        for (day, row) in pref.iter_mut().enumerate() {
            for (city, value) in row.iter_mut().enumerate() {
                if self.is_hot(city, day) {
                    *value -= self.heat.as_ref().map_or(0.0, |h| h.penalty);
                }
            }
            if let Some(city) = self.previous_city(day) {
                row[city] += self.keep_previous;
            }
        }
        for (i, day) in self.occasion_days()? {
            let o = &self.occasions[i];
            for city in &o.prefer {
                pref[day][self.city_index(city)?] += o.bonus;
            }
            for city in &o.never {
                pref[day][self.city_index(city)?] = f64::NEG_INFINITY;
            }
        }
        let mut min_stay: Vec<usize> = self.cities.iter().map(|c| c.min_stay.max(1)).collect();
        let mut pinned = self.pinned()?;
        let mut trip = None;
        if !self.trips.is_empty() {
            let cost = self.place_trips(&mut pinned)?;
            // The trip node is an extra city, reachable only on trip days.
            pref.iter_mut().for_each(|row| row.push(0.0));
            travel.iter_mut().for_each(|row| row.push(0.0));
            travel.push(vec![0.0; self.cities.len() + 1]);
            min_stay.push(1);
            trip = Some((self.trip_node(), cost));
        }
        let mut no_move = vec![false; days];
        for (_, from, to) in self.holiday_blocks()? {
            no_move.iter_mut().take(to + 1).skip(from + 1).for_each(|d| *d = true);
        }
        // Day limits count per calendar year; a year only partly in the window has no minimum.
        let year_of = |d: usize| self.date(d).year();
        let full_year = |y: i32| {
            let (first, last) = (NaiveDate::from_ymd_opt(y, 1, 1).unwrap(), NaiveDate::from_ymd_opt(y, 12, 31).unwrap());
            self.start <= first && last <= self.end
        };
        // Visits are due in each of `count` equal slices of every calendar year
        // (quarters for 4); a slice only partly in the window needs none.
        let slices = self.visits.as_ref().map_or(1, |v| v.count.max(1));
        let slice_of = |date: NaiveDate| {
            let year_days = NaiveDate::from_ymd_opt(date.year(), 12, 31).unwrap().ordinal() as usize;
            date.year() as usize * slices + date.ordinal0() as usize * slices / year_days
        };
        let visit_period: Vec<usize> = (0..days).map(|d| slice_of(self.date(d))).collect();
        let cut_at_start = self.start.pred_opt().is_some_and(|d| slice_of(d) == visit_period[0]);
        let cut_at_end = self.end.succ_opt().is_some_and(|d| slice_of(d) == visit_period[days - 1]);
        let visit_required = visit_period
            .iter()
            .map(|&s| !(cut_at_start && s == visit_period[0] || cut_at_end && s == visit_period[days - 1]))
            .collect();
        Ok(Problem {
            days,
            bound_period: (0..days).map(|d| year_of(d) as usize).collect(),
            bound_min_applies: (0..days).map(|d| full_year(year_of(d))).collect(),
            visit_period,
            visit_required,
            no_move,
            cities: min_stay.len(),
            pref,
            travel,
            min_stay,
            pinned,
            trip,
            start_city: self.start_city.as_deref().map(|c| self.city_index(c)).transpose()?,
            bounds: match &self.day_bounds {
                Some(DayBounds { min, max: Some(max), .. }) if min > max => {
                    return Err(format!("day_bounds: min {min} > max {max}"))
                }
                Some(b) => Some((self.city_index(&b.city)?, b.min, b.max.unwrap_or(usize::MAX))),
                None => None,
            },
            max_gap: match &self.max_gap {
                Some(g) => {
                    let already = match g.last_visit {
                        Some(last) if last >= self.start => {
                            return Err(format!("max_gap: last_visit {last} is not before start"))
                        }
                        Some(last) => ((self.start - last).num_days() - 1) as usize,
                        None => 0,
                    };
                    Some((self.city_index(&g.city)?, g.days, already))
                }
                None => None,
            },
            visits: match &self.visits {
                Some(v) if v.count > 0 => Some((self.city_index(&v.city)?, v.min_gap)),
                _ => None,
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::solver::{check::evaluate, solve};

    const SMALL: &str = r#"
        start = "2027-01-01"
        end = "2027-01-31"
        hour_penalty = 0.5
        [[cities]]
        id = "home"
        name = "Home"
        min_stay = 3
        monthly = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0]
        [[cities]]
        id = "away"
        name = "Away"
        min_stay = 2
        monthly = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
        [[flights]]
        a = "home"
        b = "away"
        hours = 4.0
    "#;

    fn small(extra: &str) -> Config {
        // Top-level keys must precede the first table, so `extra` holds tables only.
        toml::from_str(&format!("{SMALL}\n{extra}")).unwrap()
    }

    fn date(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    fn err(result: Result<Problem, String>) -> String {
        result.err().expect("expected an error")
    }

    #[test]
    fn pin_parses_range_and_single_day() {
        let pin = Pin::parse("sf:2027-01-11..2027-01-22").unwrap();
        assert_eq!((pin.city.as_str(), pin.from, pin.to), ("sf", date("2027-01-11"), date("2027-01-22")));
        let pin = Pin::parse("sf:2027-02-03").unwrap();
        assert_eq!((pin.from, pin.to), (date("2027-02-03"), date("2027-02-03")));
    }

    #[test]
    fn pin_rejects_malformed_input() {
        for bad in ["sf", "sf:", "sf:tomorrow", "sf:2027-01-11..", "sf:2027-13-01", "sf:2027-02-30"] {
            assert!(Pin::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn builds_problem_from_config() {
        let p = small("").problem().unwrap();
        assert_eq!((p.days, p.cities), (31, 2));
        assert_eq!(p.pref[0], vec![1.0, 0.0]);
        assert_eq!(p.travel[0][1], 2.0, "4 hours at 0.5 per hour");
        assert_eq!(p.travel[1][0], 2.0, "flights are symmetric");
        assert_eq!(p.min_stay, vec![3, 2]);
        assert!(p.pinned.iter().all(Option::is_none));
    }

    #[test]
    fn preference_follows_the_calendar_month() {
        let mut cfg = small("");
        cfg.end = date("2027-03-01");
        let p = cfg.problem().unwrap();
        assert_eq!(p.pref[30][0], 1.0, "31 Jan");
        assert_eq!(p.pref[31][0], 2.0, "1 Feb");
        assert_eq!(p.pref[58][0], 2.0, "28 Feb");
        assert_eq!(p.pref[59][0], 3.0, "1 Mar");
    }

    #[test]
    fn leap_day_is_counted() {
        let mut cfg = small("");
        cfg.start = date("2028-01-01");
        cfg.end = date("2028-12-31");
        assert_eq!(cfg.num_days(), 366);
        assert_eq!(cfg.date(59), date("2028-02-29"));
    }

    #[test]
    fn pins_are_inclusive_and_case_insensitive() {
        let mut cfg = small("");
        cfg.pins.push(Pin::parse("AWAY:2027-01-10..2027-01-12").unwrap());
        let pinned = cfg.pinned().unwrap();
        let days: Vec<usize> = (0..31).filter(|&d| pinned[d] == Some(1)).collect();
        assert_eq!(days, vec![9, 10, 11]);
    }

    #[test]
    fn pins_are_clipped_to_the_window() {
        let mut cfg = small("");
        cfg.pins.push(Pin::parse("away:2026-12-20..2027-01-02").unwrap());
        cfg.pins.push(Pin::parse("away:2027-01-30..2027-02-15").unwrap());
        cfg.pins.push(Pin::parse("away:2028-05-01..2028-05-09").unwrap());
        let pinned = cfg.pinned().unwrap();
        let days: Vec<usize> = (0..31).filter(|&d| pinned[d].is_some()).collect();
        assert_eq!(days, vec![0, 1, 29, 30]);
    }

    #[test]
    fn overlapping_pins_must_agree() {
        let mut cfg = small("");
        cfg.pins.push(Pin::parse("away:2027-01-10..2027-01-12").unwrap());
        cfg.pins.push(Pin::parse("away:2027-01-12..2027-01-14").unwrap());
        assert!(cfg.pinned().is_ok(), "same city may overlap");
        cfg.pins.push(Pin::parse("home:2027-01-14").unwrap());
        let e = cfg.pinned().unwrap_err();
        assert!(e.contains("2027-01-14") && e.contains("pinned to both"), "{e}");
    }

    #[test]
    fn rejects_bad_config() {
        let mut cfg = small("");
        cfg.pins.push(Pin::parse("tokyo:2027-01-10").unwrap());
        assert!(err(cfg.problem()).contains("unknown city 'tokyo'"));

        let mut cfg = small("");
        cfg.pins.push(Pin::parse("away:2027-01-12..2027-01-10").unwrap());
        assert!(err(cfg.problem()).contains("ends before it starts"));

        let mut cfg = small("");
        cfg.end = date("2026-12-31");
        assert!(err(cfg.problem()).contains("end is before start"));

        let mut cfg = small("");
        cfg.start_city = Some("nowhere".into());
        assert!(err(cfg.problem()).contains("unknown city 'nowhere'"));

        let mut cfg = small("");
        cfg.flights.clear();
        assert!(err(cfg.problem()).contains("no [[flights]] entry between 'home' and 'away'"));

        assert!(err(small("[day_bounds]\ncity = \"away\"\nmin = 9\nmax = 3").problem()).contains("min 9 > max 3"));
        assert!(err(small("[visits]\ncity = \"mars\"\ncount = 2").problem()).contains("unknown city"));
        assert!(err(small("[max_gap]\ncity = \"away\"\ndays = 10\nlast_visit = \"2027-01-01\"").problem())
            .contains("not before start"));
    }

    #[test]
    fn rejects_unknown_keys_and_bad_values() {
        assert!(toml::from_str::<Config>(&format!("{SMALL}\n[visit]\ncity = \"away\"\ncount = 2")).is_err());
        assert!(toml::from_str::<Config>(&format!("{SMALL}\n[visits]\ncity = \"away\"\ncount = 2\ngap = 3")).is_err());
        assert!(toml::from_str::<Config>(&SMALL.replace("2027-01-31", "2027-02-31")).is_err());
        assert!(toml::from_str::<Config>(&SMALL.replace("10.0, 11.0, 12.0]", "10.0, 11.0]")).is_err(), "11 months");
    }

    #[test]
    fn max_gap_counts_days_since_last_visit() {
        let gap = |last: &str| {
            small(&format!("[max_gap]\ncity = \"away\"\ndays = 10\nlast_visit = \"{last}\""))
                .problem()
                .unwrap()
                .max_gap
        };
        assert_eq!(gap("2026-12-31"), Some((1, 10, 0)), "there the day before start");
        assert_eq!(gap("2026-12-25"), Some((1, 10, 6)));
        assert_eq!(small("[max_gap]\ncity = \"away\"\ndays = 10").problem().unwrap().max_gap, Some((1, 10, 0)));
    }

    #[test]
    fn daily_high_interpolates_between_mid_months() {
        let high = [24.0, 25.0, 28.0, 32.5, 36.5, 39.5, 41.0, 41.0, 39.0, 35.0, 30.5, 26.0];
        // Mid-month is the monthly average itself.
        assert!((daily_high(&high, date("2027-01-16")) - 24.0).abs() < 0.05);
        assert!((daily_high(&high, date("2027-04-15")) - 32.5).abs() < 0.1);
        // Month boundaries sit halfway, including across New Year.
        assert!((daily_high(&high, date("2027-05-01")) - 34.5).abs() < 0.2);
        assert!((daily_high(&high, date("2027-01-01")) - 25.0).abs() < 0.2);
        assert!((daily_high(&high, date("2026-12-31")) - 25.0).abs() < 0.2);
        // Always within the range of the data, and smooth day to day.
        let mut prev = daily_high(&high, date("2027-01-01"));
        for d in 1..730 {
            let t = daily_high(&high, date("2027-01-01") + chrono::Duration::days(d));
            assert!((24.0..=41.0).contains(&t) && (t - prev).abs() < 0.2, "day {d}: {t}");
            prev = t;
        }
    }

    #[test]
    fn hot_days_lose_score_only_where_there_is_data() {
        let mut cfg = small("[heat]\nabove = 35.0\npenalty = 6.0");
        (cfg.start, cfg.end) = (date("2027-01-01"), date("2027-12-31"));
        cfg.cities[0].high_c = Some([24.0, 25.0, 28.0, 32.5, 36.5, 39.5, 41.0, 41.0, 39.0, 35.0, 30.5, 26.0]);
        let spells = cfg.hot_spells(0);
        assert_eq!(spells.len(), 1);
        let (from, to) = (cfg.date(spells[0].0), cfg.date(spells[0].1));
        assert!((date("2027-05-01")..=date("2027-05-07")).contains(&from), "{from}");
        assert!((date("2027-10-12")..=date("2027-10-18")).contains(&to), "{to}");
        assert!(cfg.hot_spells(1).is_empty(), "no temperature data, never hot");

        let p = cfg.problem().unwrap();
        let day = |d: &str| (date(d) - cfg.start).num_days() as usize;
        assert_eq!(p.pref[day("2027-04-10")][0], 4.0, "April's score, untouched");
        assert_eq!(p.pref[day("2027-07-10")][0], 7.0 - 6.0, "July's score less the heat penalty");
        assert_eq!(p.pref[day("2027-07-10")][1], 0.0);

        // No [heat] table, no effect.
        cfg.heat = None;
        assert!(cfg.hot_spells(0).is_empty());
    }

    #[test]
    fn previous_calendar_is_a_tiebreak_not_a_rule() {
        // Home always scores 1 and Away 0. Remembering a week in Away is worth
        // 0.5 a day, not enough to go there, so nothing changes...
        let mut cfg = small("");
        cfg.start_city = Some("home".into());
        cfg.previous = vec![Stay { city: "away".into(), from: date("2027-01-10"), to: date("2027-01-16") }];
        assert_eq!(cfg.previous_city(9), Some(1));
        assert_eq!(cfg.previous_city(8), None);
        let p = cfg.problem().unwrap();
        assert_eq!(p.pref[9], vec![1.0, 0.5]);
        assert!(solve(&p).unwrap().plan.iter().all(|&c| c == 0));

        // ...but when two plans are otherwise equal, the remembered one wins.
        cfg.cities[1].monthly = [1.0; 12];
        cfg.flights[0].hours = 0.0;
        let plan = solve(&cfg.problem().unwrap()).unwrap().plan;
        assert!(plan[9..=15].iter().all(|&c| c == 1), "{plan:?}");

        // Unknown cities and trips in the old calendar are ignored, as is everything at 0.
        cfg.previous[0].city = "trip:Japan".into();
        assert_eq!(cfg.previous_city(9), None);
        cfg.previous[0].city = "away".into();
        cfg.keep_previous = 0.0;
        assert_eq!(cfg.problem().unwrap().pref[9], vec![1.0, 1.0]);
    }

    const NYE: &str = "[[occasions]]\nname = \"NYE\"\ndate = \"01-20\"\n";

    #[test]
    fn occasion_prefers_and_forbids_cities() {
        // Home scores 1 a day and Away 0, so without the occasion nobody leaves.
        let mut cfg = small(&format!("{NYE}prefer = [\"away\"]\nnever = [\"home\"]"));
        cfg.start_city = Some("home".into());
        assert_eq!(cfg.occasion_days().unwrap(), vec![(0, 19)]);
        let p = cfg.problem().unwrap();
        assert_eq!(p.pref[19], vec![f64::NEG_INFINITY, 10.0]);
        assert_eq!(p.pref[18], vec![1.0, 0.0], "other days untouched");
        let sol = solve(&p).unwrap();
        assert_eq!(sol.plan[19], 1);
        assert!(evaluate(&p, &sol.plan).is_some());

        // Pinned into the forbidden city on the day: no plan.
        cfg.pins.push(Pin::parse("home:2027-01-20").unwrap());
        assert!(solve(&cfg.problem().unwrap()).is_none());
    }

    #[test]
    fn occasion_preference_is_soft() {
        // A 2-point bonus does not pay for two 2-point flights plus a lost day at home.
        let mut cfg = small(&format!("{NYE}prefer = [\"away\"]\nbonus = 2.0"));
        cfg.start_city = Some("home".into());
        assert!(solve(&cfg.problem().unwrap()).unwrap().plan.iter().all(|&c| c == 0));
        // A big one does.
        cfg.occasions[0].bonus = 50.0;
        assert_eq!(solve(&cfg.problem().unwrap()).unwrap().plan[19], 1);
    }

    #[test]
    fn rejects_bad_occasions() {
        assert!(err(small(&format!("{NYE}never = [\"mars\"]")).problem()).contains("unknown city 'mars'"));
        assert!(err(small(&NYE.replace("01-20", "20-01")).problem()).contains("is not MM-DD"));
        let mut cfg = small(&NYE.replace("01-20", "06-01"));
        assert!(cfg.occasion_days().unwrap().is_empty(), "outside the window");
        cfg.end = date("2028-12-31");
        assert_eq!(cfg.occasion_days().unwrap().len(), 2, "once a year");
    }

    #[test]
    fn own_jet_uses_jet_hours_and_keeps_stops() {
        let mut cfg = with_trip("Japan", "2027-01-10", "2027-01-19");
        cfg.flights[0].jet_hours = Some(3.0);
        cfg.flights[0].via = vec!["Singapore".into(), "Tokyo".into()];
        assert_eq!(cfg.hours().unwrap()[0][1], 4.0);
        assert_eq!(cfg.problem().unwrap().travel[1][0], 2.0);
        let commercial = cfg.trip_hours(&cfg.trips[0], 0).unwrap();

        cfg.own_jet = true;
        assert_eq!(cfg.hours().unwrap()[1][0], 3.0);
        assert_eq!(cfg.problem().unwrap().travel[0][1], 1.5);
        assert!(cfg.trip_hours(&cfg.trips[0], 0).unwrap() < commercial);
        assert_eq!(cfg.via(1, 0), ["Singapore", "Tokyo"], "either direction");
        // The stop defaults to the commercial one until a jet stop is given.
        assert_eq!(cfg.stop_hours(0, 1), None);
        cfg.flights[0].stop_hours = Some(2.0);
        assert_eq!(cfg.stop_hours(1, 0), Some(2.0));
        cfg.flights[0].jet_stop_hours = Some(1.0);
        assert_eq!(cfg.stop_hours(0, 1), Some(1.0));
        cfg.own_jet = false;
        assert_eq!(cfg.stop_hours(0, 1), Some(2.0));
        cfg.flights[0].stop_hours = Some(4.0);
        assert!(err(cfg.problem()).contains("stop is longer than the whole journey"));
        cfg.flights[0].stop_hours = Some(2.0);
        cfg.own_jet = true;

        // Without jet_hours the commercial figure stands.
        cfg.flights[0].jet_hours = None;
        assert_eq!(cfg.hours().unwrap()[0][1], 4.0);
    }

    #[test]
    fn holiday_is_a_week_centred_on_the_date() {
        let mut cfg = small("[[holidays]]\nid = \"gf_birthday\"\nname = \"Birthday\"\ndate = \"01-15\"");
        assert_eq!(cfg.holiday_blocks().unwrap(), vec![(0, 11, 17)], "12 Jan to 18 Jan");
        let p = cfg.problem().unwrap();
        let fixed: Vec<usize> = (0..31).filter(|&d| p.no_move[d]).collect();
        assert_eq!(fixed, (12..=17).collect::<Vec<_>>(), "no move into days 2..7 of the block");

        cfg.set_holiday("GF_Birthday", "01-25");
        assert_eq!(cfg.holiday_blocks().unwrap(), vec![(0, 21, 27)]);
        cfg.set_holiday("new_year", "01-01");
        assert_eq!(cfg.holidays.len(), 2);
        assert_eq!(cfg.holiday_blocks().unwrap(), vec![(1, 0, 3), (0, 21, 27)], "clipped at the window start");
    }

    #[test]
    fn holiday_repeats_each_year_and_wraps_new_year() {
        let mut cfg = small("[[holidays]]\nid = \"x\"\nname = \"X\"\ndate = \"09-24\"\ndays = 3");
        cfg.end = date("2028-12-31");
        let blocks = cfg.holiday_blocks().unwrap();
        let dates: Vec<_> = blocks.iter().map(|&(_, a, b)| (cfg.date(a), cfg.date(b))).collect();
        assert_eq!(dates, vec![(date("2027-09-23"), date("2027-09-25")), (date("2028-09-23"), date("2028-09-25"))]);

        // 31 Dec of the previous year still covers the first days of January.
        let mut cfg = small("[[holidays]]\nid = \"x\"\nname = \"X\"\ndate = \"12-31\"");
        cfg.end = date("2027-01-31");
        assert_eq!(cfg.holiday_blocks().unwrap(), vec![(0, 0, 2)]);

        // 29 Feb exists only in leap years.
        let mut cfg = small("[[holidays]]\nid = \"x\"\nname = \"X\"\ndate = \"02-29\"\ndays = 1");
        cfg.end = date("2028-12-31");
        assert_eq!(cfg.holiday_blocks().unwrap().len(), 1);
    }

    #[test]
    fn rejects_bad_holidays() {
        for bad in ["24-09", "9/24", "09-31", "sept", ""] {
            let mut cfg = small("");
            cfg.set_holiday("x", bad);
            assert!(cfg.holiday_blocks().unwrap_err().contains("is not MM-DD"), "{bad}");
        }
        assert!(Holiday::parse("gf_birthday").is_err());
        assert_eq!(Holiday::parse("gf_birthday=09-24").unwrap(), ("gf_birthday".into(), "09-24".into()));
    }

    const COORDS: [(&str, f64, f64); 2] = [("home", 25.2, 55.3), ("away", -8.65, 115.13)];

    fn with_trip(country: &str, from: &str, to: &str) -> Config {
        let mut cfg = small("");
        for (city, (_, lat, lon)) in cfg.cities.iter_mut().zip(COORDS) {
            (city.lat, city.lon) = (Some(lat), Some(lon));
        }
        cfg.start_city = Some("home".into());
        cfg.trips.push(Trip { country: country.into(), from: date(from), to: date(to) });
        cfg
    }

    #[test]
    fn trip_becomes_a_pinned_extra_node() {
        let cfg = with_trip("Japan", "2027-01-10", "2027-01-19");
        let p = cfg.problem().unwrap();
        assert_eq!(p.cities, 3);
        let days: Vec<usize> = (0..31).filter(|&d| p.pinned[d] == Some(2)).collect();
        assert_eq!(days, (9..=18).collect::<Vec<_>>());
        let (node, cost) = p.trip.as_ref().unwrap();
        assert_eq!(*node, 2);
        assert!(cost[8].is_empty() && cost[19].is_empty());
        // Kyoto is nearer Bali than Dubai, and penalty is hours at 0.5 each.
        assert!(cost[9][1] < cost[9][0]);
        assert_eq!(cost[9][0], cfg.trip_hours(&cfg.trips[0], 0).unwrap() * 0.5);

        let sol = solve(&p).unwrap();
        assert!(evaluate(&p, &sol.plan).is_some());
        assert!(sol.plan[9..=18].iter().all(|&c| c == 2));
        assert_eq!(cfg.trip_on(date("2027-01-12")).unwrap().country, "Japan");
        assert!(cfg.trip_on(date("2027-01-20")).is_none());
    }

    #[test]
    fn trips_outside_the_window_are_only_a_record() {
        let p = with_trip("Japan", "2025-03-01", "2025-03-10").problem().unwrap();
        assert!(p.pinned.iter().all(Option::is_none));
    }

    #[test]
    fn rejects_bad_trips() {
        assert!(err(with_trip("Atlantis", "2027-01-10", "2027-01-19").problem()).contains("unknown country"));
        assert!(err(with_trip("Japan", "2027-01-19", "2027-01-10").problem()).contains("ends before it starts"));

        let mut cfg = with_trip("Japan", "2027-01-10", "2027-01-19");
        cfg.pins.push(Pin::parse("away:2027-01-19..2027-01-22").unwrap());
        assert!(err(cfg.problem()).contains("overlaps a pin"));

        let mut cfg = with_trip("Japan", "2027-01-05", "2027-01-10");
        cfg.trips.push(Trip { country: "Peru".into(), from: date("2027-01-11"), to: date("2027-01-15") });
        assert!(err(cfg.problem()).contains("must not touch another trip"));

        let mut cfg = with_trip("Japan", "2027-01-10", "2027-01-19");
        cfg.cities[1].lat = None;
        assert!(err(cfg.problem()).contains("city 'away' needs lat and lon"));
    }

    #[test]
    fn small_config_solves_and_obeys_rules() {
        let mut cfg = small(
            "[day_bounds]\ncity = \"away\"\nmin = 6\nmax = 8\n\
             [max_gap]\ncity = \"away\"\ndays = 10\nlast_visit = \"2026-12-27\"",
        );
        cfg.start_city = Some("home".into());
        cfg.pins.push(Pin::parse("away:2027-01-20").unwrap());
        let p = cfg.problem().unwrap();
        let sol = solve(&p).unwrap();
        let v = evaluate(&p, &sol.plan).expect("plan breaks a rule");
        assert_eq!(sol.plan[19], 1, "pinned day");
        assert_eq!(v.last_resorts, 0);
    }

    // The shipped planner.toml, solved for the full year.

    /// The shipped rules over calendar 2027, so results do not depend on today's date.
    fn shipped() -> Config {
        let mut cfg: Config = toml::from_str(include_str!("../planner.toml")).expect("planner.toml must parse");
        (cfg.start, cfg.end) = (date("2027-01-01"), date("2027-12-31"));
        cfg
    }

    #[test]
    fn window_defaults_to_today_through_two_years_ahead() {
        let mut cfg: Config = toml::from_str(include_str!("../planner.toml")).unwrap();
        assert_eq!(cfg.start, today());
        cfg.start = date("2026-12-05");
        cfg.resolve_end();
        assert_eq!(cfg.end, date("2028-12-31"));
        // An explicit end is left alone.
        let mut cfg = small("");
        cfg.resolve_end();
        assert_eq!(cfg.end, date("2027-01-31"));
    }

    #[test]
    fn parses_current_location() {
        let pin = Pin::parse_current("Dubai, 5 December 2026 - 10 January 2027").unwrap();
        assert_eq!((pin.city.as_str(), pin.from, pin.to), ("Dubai", date("2026-12-05"), date("2027-01-10")));
        assert_eq!(pin.note.as_deref(), Some("current"));
        // The year slip in "December 2026 - January 2026" is read as the next January.
        let pin = Pin::parse_current("Dubai, 5 December 2026 - 10 January 2026").unwrap();
        assert_eq!(pin.to, date("2027-01-10"));
        let pin = Pin::parse_current("San Francisco, 2027-03-01 - Mar 9, 2027").unwrap();
        assert_eq!((pin.city.as_str(), pin.from, pin.to), ("San Francisco", date("2027-03-01"), date("2027-03-09")));
        for bad in ["Dubai", "Dubai, 5 December 2026", "Dubai, soon - later", "Dubai, 5 Dec 2026 - 1 Jan 2020"] {
            assert!(Pin::parse_current(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn cities_match_by_id_or_name() {
        let cfg = shipped();
        assert_eq!(cfg.city_index("sf").unwrap(), cfg.city_index("San Francisco").unwrap());
        assert_eq!(cfg.city_index("abu dhabi").unwrap(), cfg.city_index("ABUDHABI").unwrap());
    }

    #[test]
    fn rules_count_per_calendar_year_and_quarter() {
        let mut cfg = shipped();
        (cfg.start, cfg.end) = (date("2026-12-05"), date("2028-12-31"));
        let p = cfg.problem().unwrap();
        let day = |d: &str| (date(d) - cfg.start).num_days() as usize;
        // 2026 is partial: no SF minimum and no Bali visit due in its last quarter.
        assert!(!p.bound_min_applies[0] && !p.visit_required[0]);
        assert!(p.bound_min_applies[day("2027-01-01")] && p.visit_required[day("2027-01-01")]);
        assert!(p.bound_min_applies[day("2028-12-31")] && p.visit_required[day("2028-12-31")]);
        assert_ne!(p.bound_period[day("2026-12-31")], p.bound_period[day("2027-01-01")]);
        assert_eq!(p.bound_period[day("2027-01-01")], p.bound_period[day("2027-12-31")]);
        // Quarters change on 1 Apr, 1 Jul (2 Jul in a non-leap year's even split) and so on.
        let quarters: std::collections::BTreeSet<usize> = p.visit_period.iter().copied().collect();
        assert_eq!(quarters.len(), 9, "Q4 2026 plus eight quarters");
        assert_ne!(p.visit_period[day("2027-12-31")], p.visit_period[day("2028-01-01")]);
    }

    #[test]
    fn two_year_plan_from_current_location() {
        let mut cfg = shipped();
        (cfg.start, cfg.end) = (date("2026-12-05"), date("2028-12-31"));
        cfg.pins.push(Pin::parse_current("Dubai, 5 December 2026 - 10 January 2026").unwrap());
        let p = cfg.problem().unwrap();
        let sol = solve(&p).expect("two-year plan must be feasible");
        assert!(evaluate(&p, &sol.plan).is_some_and(|v| v.last_resorts == 0));
        let day = |d: &str| (date(d) - cfg.start).num_days() as usize;
        let (dubai, sf, canggu) = (cfg.city_index("dubai").unwrap(), cfg.city_index("sf").unwrap(), cfg.city_index("canggu").unwrap());
        assert!(sol.plan[..=day("2027-01-10")].iter().all(|&c| c == dubai));
        for year in [2027, 2028] {
            let span = day(&format!("{year}-01-01"))..=day(&format!("{year}-12-31"));
            let plan = &sol.plan[span];
            let sf_days = plan.iter().filter(|&&c| c == sf).count();
            assert!(sf_days >= 60, "{year}: {sf_days} SF days");
            let trips = (1..plan.len()).filter(|&d| plan[d] == canggu && plan[d - 1] != canggu).count();
            assert!(trips >= 4, "{year}: {trips} Bali trips");
            assert_ne!(*plan.last().unwrap(), sf, "{year}: New Year's Eve in SF");
        }
        assert!(longest_absence(&sol.plan, sf, 0) <= 180);
    }

    /// Longest run of consecutive days outside `city`, counting `already` first.
    fn longest_absence(plan: &[usize], city: usize, already: usize) -> usize {
        let (mut away, mut worst) = (already, already);
        for &c in plan {
            away = if c == city { 0 } else { away + 1 };
            worst = worst.max(away);
        }
        worst
    }

    fn assert_shipped_rules(cfg: &Config, p: &Problem, plan: &[usize]) {
        let v = evaluate(p, plan).expect("plan breaks a rule");
        assert_eq!(v.last_resorts, 0, "no stay should be cut short");
        let sf = cfg.city_index("sf").unwrap();
        let canggu = cfg.city_index("canggu").unwrap();
        let sf_days = plan.iter().filter(|&&c| c == sf).count();
        assert!(sf_days >= 60, "{sf_days} SF days");
        let already = p.max_gap.unwrap().2;
        assert!(longest_absence(plan, sf, already) <= 180);
        let trips = (0..plan.len()).filter(|&d| plan[d] == canggu && (d == 0 || plan[d - 1] != canggu)).count();
        assert!(trips >= 4, "{trips} Bali trips");
        let nye = cfg.city_index(&cfg.cities[*plan.last().unwrap()].id).unwrap();
        assert!(["canggu", "dubai"].contains(&cfg.cities[nye].id.as_str()), "NYE in {}", cfg.cities[nye].name);
        let blocks = cfg.holiday_blocks().unwrap();
        assert_eq!(blocks.len(), 2, "birthday week and 31 October week");
        for (i, from, to) in blocks {
            assert!(plan[from..=to].iter().all(|&c| c == plan[from]), "flight during {}", cfg.holidays[i].name);
        }
    }

    #[test]
    fn shipped_config_gives_a_valid_year() {
        let cfg = shipped();
        assert_eq!(cfg.num_days(), 365);
        let p = cfg.problem().unwrap();
        let sol = solve(&p).expect("default config must be feasible");
        assert_shipped_rules(&cfg, &p, &sol.plan);
        // Seasonal shape: Dubai midwinter, SF in June, Bali in September.
        let on = |d: &str| cfg.cities[sol.plan[(date(d) - cfg.start).num_days() as usize]].id.as_str();
        assert_eq!(on("2027-01-15"), "dubai");
        assert_eq!(on("2027-06-15"), "sf");
        assert_eq!(on("2027-09-15"), "canggu");
    }

    #[test]
    fn shipped_config_replans_around_pins() {
        let mut cfg = shipped();
        cfg.max_gap.as_mut().unwrap().last_visit = Some(date("2026-07-31"));
        cfg.pins.push(Pin::parse("abudhabi:2027-11-20..2027-11-23").unwrap());
        cfg.pins.push(Pin::parse("canggu:2027-02-10..2027-02-16").unwrap());
        let p = cfg.problem().unwrap();
        let sol = solve(&p).expect("pinned config must be feasible");
        assert_shipped_rules(&cfg, &p, &sol.plan);
        let abudhabi = cfg.city_index("abudhabi").unwrap();
        let day = |d: &str| (date(d) - cfg.start).num_days() as usize;
        assert!(sol.plan[day("2027-11-20")..=day("2027-11-23")].iter().all(|&c| c == abudhabi));
        // 180 days after 31 Jul 2026 runs out on 27 Jan 2027.
        let sf = cfg.city_index("sf").unwrap();
        assert!(sol.plan[..=day("2027-01-28")].contains(&sf), "must reach the US by 28 Jan");
    }

    #[test]
    fn shipped_config_reports_impossible_pins() {
        let mut cfg = shipped();
        cfg.pins.push(Pin::parse("sf:2027-12-20..2027-12-31").unwrap());
        assert!(solve(&cfg.problem().unwrap()).is_none(), "New Year's Eve may never be in SF");

        // A whole quarter in SF leaves no room for that quarter's Bali trip.
        let mut cfg = shipped();
        cfg.pins.push(Pin::parse("sf:2027-01-01..2027-06-30").unwrap());
        assert!(solve(&cfg.problem().unwrap()).is_none());
    }

    #[test]
    fn shipped_config_has_no_cap_on_sf_days() {
        let mut cfg = shipped();
        assert_eq!(cfg.day_bounds.as_ref().unwrap().max, None);
        cfg.pins.push(Pin::parse("sf:2027-02-01..2027-03-25").unwrap());
        cfg.pins.push(Pin::parse("sf:2027-04-10..2027-06-25").unwrap());
        let p = cfg.problem().unwrap();
        let sol = solve(&p).expect("130 pinned SF days must be feasible");
        assert_shipped_rules(&cfg, &p, &sol.plan);
        let sf = cfg.city_index("sf").unwrap();
        assert!(sol.plan.iter().filter(|&&c| c == sf).count() >= 130);
    }
}
