mod config;
mod countries;
mod solver;
mod state;
mod surprise;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use chrono::{Datelike, NaiveDate};
use clap::Parser;

use config::{Config, Holiday, Pin, Trip};
use countries::COUNTRIES;

/// Plans which city to be in each day, around fixed blocks you pin.
#[derive(Parser)]
struct Args {
    /// Config file with cities, preferences and rules.
    #[arg(short, long, default_value = "planner.toml")]
    config: PathBuf,

    /// Fix a block: `city:YYYY-MM-DD..YYYY-MM-DD` (or a single date). Repeatable.
    #[arg(short, long, value_name = "CITY:FROM..TO")]
    pin: Vec<String>,

    /// Where you are now: "City, 5 December 2026 - 10 January 2027". The
    /// plan keeps you there for those dates and routes onward from it. Repeatable.
    #[arg(long, value_name = "CITY, FROM - TO")]
    current: Vec<String>,

    /// First day of the planning window (default: today).
    #[arg(long)]
    start: Option<NaiveDate>,

    /// Last day of the planning window (default: 31 December two years on).
    #[arg(long)]
    end: Option<NaiveDate>,

    /// Set a holiday week's date, e.g. `gf_birthday=09-24`. Repeatable.
    #[arg(long, value_name = "ID=MM-DD")]
    holiday: Vec<String>,

    /// Fly on your own jet: use each flight's `jet_hours`.
    #[arg(long)]
    own_jet: bool,

    /// Add this many random 10-14 day trips to countries not yet visited.
    #[arg(long, value_name = "N")]
    surprise: Option<usize>,

    /// Put surprise trips on random dates instead of letting the optimizer choose.
    #[arg(long, requires = "surprise")]
    random_dates: bool,

    /// Seed for --surprise; reuse one to get the same trips again.
    #[arg(long, requires = "surprise")]
    seed: Option<u64>,

    /// Append the drawn trips to the config file so they stay in the plan.
    #[arg(long, requires = "surprise")]
    save: bool,

    /// Where the calendar is remembered between runs (default: beside the program).
    #[arg(long, value_name = "FILE")]
    state: Option<PathBuf>,

    /// Ignore the remembered calendar and blocks, then remember this run instead.
    #[arg(long)]
    forget: bool,

    /// Neither load nor save the remembered calendar.
    #[arg(long, conflicts_with_all = ["state", "forget"])]
    no_state: bool,
}

fn main() -> ExitCode {
    match run(Args::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

const INFEASIBLE: &str = "no feasible plan: the pins, trips, holidays or occasions conflict with \
                          day_bounds, visits or max_gap. Loosen a rule or move a pin.";
/// Redraws attempted when random trips make the rules impossible.
const ATTEMPTS: u64 = 5;

fn run(args: Args) -> Result<(), String> {
    let text = std::fs::read_to_string(&args.config)
        .map_err(|e| format!("reading {}: {e}", args.config.display()))?;
    let mut cfg: Config =
        toml::from_str(&text).map_err(|e| format!("{}: {e}", args.config.display()))?;
    if let Some(start) = args.start {
        cfg.start = start;
    }
    if let Some(end) = args.end {
        cfg.end = end;
    }
    cfg.resolve_end();

    // Blocks from this command line, then those remembered from earlier runs.
    let mut blocks: Vec<Pin> = Vec::new();
    for pin in &args.pin {
        blocks.push(Pin::parse(pin)?);
    }
    for current in &args.current {
        blocks.push(Pin::parse_current(current)?);
    }
    let state_path = match (&args.state, args.no_state) {
        (_, true) => None,
        (Some(path), _) => Some(path.clone()),
        (None, _) => Some(state::default_path()?),
    };
    let memory = match &state_path {
        Some(path) if !args.forget => state::load(path)?,
        _ => None,
    };
    if let Some(memory) = memory {
        let when = memory.saved.map_or(String::new(), |d| format!(" on {d}"));
        println!("Previous calendar loaded from {} (saved{when})", state_path.as_ref().unwrap().display());
        // A remembered block survives unless it is over or a new block overlaps it.
        let given = blocks.len();
        for pin in memory.pins {
            let replaced = blocks[..given].iter().any(|new| new.from <= pin.to && pin.from <= new.to);
            if pin.to >= cfg.start && !replaced {
                let note = pin.note.as_deref().map_or(String::new(), |n| format!(" ({n})"));
                println!("  remembered: {} {} to {}{note}", pin.city, pin.from, pin.to);
                blocks.push(pin);
            }
        }
        println!();
        // Yesterday's place in the old calendar is where this plan starts from.
        if let Some(city) = cfg.start.pred_opt().and_then(|d| state::city_on(&memory.stays, d)) {
            if cfg.city_index(city).is_ok() {
                cfg.start_city = Some(city.to_string());
            }
        }
        cfg.previous = memory.stays;
    }
    for pin in &blocks {
        // Being somewhere on the first day means the plan starts from there.
        if pin.note.as_deref() == Some("current") && pin.from <= cfg.start && cfg.start <= pin.to {
            cfg.start_city = Some(pin.city.clone());
        }
    }
    cfg.pins.extend(blocks.iter().cloned());
    let remember = |cfg: &Config, sol: &solver::Solution| -> Result<(), String> {
        changes(cfg, sol);
        let Some(path) = &state_path else { return Ok(()) };
        let labels: Vec<String> = (0..sol.plan.len()).map(|d| label(cfg, sol, d)).collect();
        let state = state::State {
            saved: Some(chrono::Local::now().date_naive()),
            pins: blocks.clone(),
            stays: state::stays(cfg.start, &labels),
        };
        state::save(path, &state)?;
        println!("\nCalendar saved to {}", path.display());
        Ok(())
    };
    cfg.own_jet |= args.own_jet;
    for holiday in &args.holiday {
        let (id, date) = Holiday::parse(holiday)?;
        cfg.set_holiday(&id, &date);
    }
    surprise::visited(&cfg)?;

    let Some(n) = args.surprise else {
        let problem = cfg.problem()?;
        let solution = solver::solve(&problem).ok_or(INFEASIBLE)?;
        report(&cfg, &problem, &solution)?;
        return remember(&cfg, &solution);
    };

    let seed = args.seed.unwrap_or_else(|| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        now.map_or(1, |d| d.as_nanos() as u64 % 1_000_000)
    });
    let saved = cfg.trips.len();
    // A draw can clash with the rules (say, a trip where the US visit had to be),
    // so redraw a few times before giving up. A fixed seed is tried only once.
    let attempts = if args.seed.is_some() { 1 } else { ATTEMPTS };
    for attempt in 0..attempts {
        let seed = seed + attempt;
        cfg.trips.truncate(saved);
        let mut rng = surprise::Rng::new(seed);
        let drawn = if args.random_dates {
            surprise::draw(&cfg, n, &mut rng)?
        } else {
            // Plan without the new trips first, then fit them where they cost least.
            let picks = surprise::pick(&cfg, n, &mut rng)?;
            let base = cfg.problem()?;
            let plan = solver::solve(&base).ok_or(INFEASIBLE)?.plan;
            surprise::place(&cfg, &base, &plan, &picks)?
        };
        cfg.trips.extend(drawn.iter().cloned());
        let problem = cfg.problem()?;
        let Some(solution) = solver::solve(&problem) else { continue };
        let dates = if args.random_dates { "random dates" } else { "dates chosen by the optimizer" };
        println!("Surprise trips (seed {seed}, {dates})");
        for t in &drawn {
            let c = countries::find(&t.country).expect("drawn from the table");
            println!("  {} to {}  {}, {}", t.from.format("%d %b"), t.to.format("%d %b %Y"), c.city, c.name);
        }
        println!();
        report(&cfg, &problem, &solution)?;
        if args.save {
            save_trips(&args.config, &drawn)?;
            println!("\nSaved {} trips to {}", drawn.len(), args.config.display());
        } else {
            println!("\nTrips not saved. Rerun with --seed {seed} --save to keep these trips.");
        }
        return remember(&cfg, &solution);
    }
    Err(format!("{INFEASIBLE} (tried {attempts} random draws)"))
}

/// How a day is recorded in the remembered calendar: a city id or `trip:Country`.
fn label(cfg: &Config, sol: &solver::Solution, day: usize) -> String {
    match cfg.cities.get(sol.plan[day]) {
        Some(city) => city.id.clone(),
        None => format!("trip:{}", cfg.trip_on(cfg.date(day)).map_or("", |t| t.country.as_str())),
    }
}

/// Lists where the new plan differs from the remembered calendar.
fn changes(cfg: &Config, sol: &solver::Solution) {
    if cfg.previous.is_empty() {
        return;
    }
    // Readable name for a stored label.
    let name = |label: &str| match cfg.cities.iter().find(|c| c.id == label) {
        Some(city) => city.name.clone(),
        None => label.strip_prefix("trip:").map_or(label.to_string(), |c| format!("trip to {c}")),
    };
    // (first day, last day, old label, new label) for each changed run of days.
    let mut runs: Vec<(usize, usize, String, String)> = Vec::new();
    for day in 0..sol.plan.len() {
        let Some(old) = state::city_on(&cfg.previous, cfg.date(day)) else { continue };
        let new = label(cfg, sol, day);
        if old == new {
            continue;
        }
        match runs.last_mut() {
            Some(run) if run.1 + 1 == day && run.2 == old && run.3 == new => run.1 = day,
            _ => runs.push((day, day, old.to_string(), new)),
        }
    }
    if runs.is_empty() {
        println!("\nNo changes from the previous calendar.");
        return;
    }
    let days: usize = runs.iter().map(|r| r.1 - r.0 + 1).sum();
    println!("\nChanges from the previous calendar ({days} days)");
    for (from, to, old, new) in runs {
        let (a, b) = (cfg.date(from).format("%d %b %Y"), cfg.date(to).format("%d %b %Y"));
        println!("  {a} to {b}  {} -> {}", name(&old), name(&new));
    }
}

fn save_trips(path: &PathBuf, trips: &[Trip]) -> Result<(), String> {
    let mut text = String::new();
    for t in trips {
        text += &format!("\n[[trips]]\ncountry = \"{}\"\nfrom = \"{}\"\nto = \"{}\"\n", t.country, t.from, t.to);
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .map_err(|e| format!("saving to {}: {e}", path.display()))
}

fn report(cfg: &Config, problem: &solver::Problem, sol: &solver::Solution) -> Result<(), String> {
    let hours = cfg.hours()?;
    let trip_node = cfg.trip_node();
    let days = sol.plan.len();
    let fmt = |d: NaiveDate| d.format("%a %d %b %Y").to_string();
    let trip_on = |day: usize| cfg.trip_on(cfg.date(day)).expect("trip node only on trip days");

    let mode = if cfg.own_jet { "own jet" } else { "commercial flights" };
    // The score shown leaves out the tiebreak points for matching the previous calendar.
    let kept = (0..days).filter(|&d| cfg.previous_city(d) == Some(sol.plan[d])).count();
    let score = sol.score - cfg.keep_previous * kept as f64;
    println!("Plan {} to {} ({days} days), {mode}, score {score:.1}\n", cfg.start, cfg.end);
    println!("{:<26} {:<16} {:<16} {:>4}  Notes", "City", "From", "To", "Days");

    let mut flights = 0;
    let mut flight_hours = 0.0;
    let mut prev = problem.start_city;
    let mut from = 0;
    while from < days {
        let city = sol.plan[from];
        let to = (from..days).take_while(|&d| sol.plan[d] == city).last().unwrap();
        // Short place name for flight rows: the city, without the country.
        let place = |node: usize, day: usize| {
            if node == trip_node {
                countries::find(&trip_on(day).country).expect("validated").city
            } else {
                cfg.cities[node].name.as_str()
            }
        };
        if let Some(p) = prev.filter(|&p| p != city) {
            let (leg, via, stop) = if p == trip_node {
                (cfg.trip_hours(trip_on(from - 1), city)?, &[][..], None)
            } else if city == trip_node {
                (cfg.trip_hours(trip_on(from), p)?, &[][..], None)
            } else {
                (hours[p][city], cfg.via(p, city), cfg.stop_hours(p, city))
            };
            flights += 1;
            flight_hours += leg;
            // "via New York (3.0h stop), 23.5h total (20.5h flying)"
            let via = match (via.is_empty(), stop) {
                (true, _) => String::new(),
                (false, None) => format!(" via {}", via.join(" or ")),
                (false, Some(s)) => format!(" via {} ({s:.1}h stop)", via.join(" or ")),
            };
            let total = match stop.filter(|_| !via.is_empty()) {
                Some(s) => format!("{leg:.1}h total ({:.1}h flying)", leg - s),
                None => format!("{leg:.1}h"),
            };
            let estimate = if p == trip_node || city == trip_node { "~" } else { "" };
            println!(
                "    {}  {} -> {}{via}, {estimate}{total}",
                cfg.date(from).format("%d %b"),
                place(p, from.saturating_sub(1)),
                place(city, from)
            );
        }
        let mut notes: Vec<String> = Vec::new();
        let name = if city == trip_node {
            let c = countries::find(&trip_on(from).country).expect("validated");
            notes.push("trip".into());
            format!("{}, {}", c.city, c.name)
        } else {
            for pin in &cfg.pins {
                let overlaps = pin.from <= cfg.date(to) && pin.to >= cfg.date(from);
                if overlaps && cfg.city_index(&pin.city)? == city {
                    let label = pin.note.as_deref().unwrap_or("pinned");
                    notes.push(format!("{label} {}..{}", pin.from.format("%d %b"), pin.to.format("%d %b")));
                }
            }
            cfg.cities[city].name.clone()
        };
        println!(
            "{:<26} {:<16} {:<16} {:>4}  {}",
            name,
            fmt(cfg.date(from)),
            fmt(cfg.date(to)),
            to - from + 1,
            notes.join(", ")
        );
        prev = Some(city);
        from = to + 1;
    }

    println!("\nTotals");
    let count = |i: usize| sol.plan.iter().filter(|&&c| c == i).count();
    let line = |name: &str, n: usize| {
        if n > 0 {
            println!("  {:<15} {:>4} days  {:>3.0}%", name, n, 100.0 * n as f64 / days as f64);
        }
    };
    for (i, city) in cfg.cities.iter().enumerate() {
        line(&city.name, count(i));
    }
    line("Trips", count(trip_node));
    println!("  {flights} flights, {flight_hours:.0} hours in transit");

    if cfg.start.year() != cfg.end.year() {
        println!("\nDays by year");
        for year in cfg.start.year()..=cfg.end.year() {
            let in_year = |i: usize| (0..days).filter(|&d| sol.plan[d] == i && cfg.date(d).year() == year).count();
            let mut parts: Vec<String> = cfg
                .cities
                .iter()
                .enumerate()
                .filter(|&(i, _)| in_year(i) > 0)
                .map(|(i, c)| format!("{} {}", c.name, in_year(i)))
                .collect();
            if in_year(trip_node) > 0 {
                parts.push(format!("Trips {}", in_year(trip_node)));
            }
            println!("  {year}  {}", parts.join(", "));
        }
    }

    // One row per month, one letter per day; pinned days are lowercase.
    // Every stay in the visit city, year by year, with the time between them.
    if let Some(visits) = &cfg.visits {
        let city = cfg.city_index(&visits.city)?;
        let mut stays: Vec<(usize, usize)> = Vec::new();
        for d in (0..days).filter(|&d| sol.plan[d] == city) {
            match stays.last_mut() {
                Some(stay) if stay.1 + 1 == d => stay.1 = d,
                _ => stays.push((d, d)),
            }
        }
        let title = visits.name.as_deref().unwrap_or("Visits");
        println!("\n{title} ({})", cfg.cities[city].name);
        let mut last_end: Option<usize> = None;
        for year in cfg.start.year()..=cfg.end.year() {
            let in_year: Vec<&(usize, usize)> = stays.iter().filter(|s| cfg.date(s.0).year() == year).collect();
            let total: usize = in_year.iter().map(|s| s.1 - s.0 + 1).sum();
            let plural = if in_year.len() == 1 { "" } else { "s" };
            println!("  {year}  {} visit{plural}, {total} days", in_year.len());
            for &&(from, to) in &in_year {
                let gap = last_end.map_or(String::new(), |end| format!("  after {} days away", from - end - 1));
                println!(
                    "    {} to {}  {:>3} days{gap}",
                    cfg.date(from).format("%a %d %b"),
                    cfg.date(to).format("%a %d %b %Y"),
                    to - from + 1
                );
                last_end = Some(to);
            }
        }
        let gaps = stays.windows(2).map(|w| w[1].0 - w[0].1 - 1);
        if let Some(longest) = gaps.max() {
            println!("  Longest time away: {longest} days");
        }
    }

    let blocks = cfg.holiday_blocks()?;
    if !blocks.is_empty() {
        println!("\nHolidays (no flights)");
        for (i, from, to) in blocks {
            let place = if sol.plan[from] == trip_node {
                countries::find(&trip_on(from).country).expect("validated").city
            } else {
                cfg.cities[sol.plan[from]].name.as_str()
            };
            let (a, b) = (cfg.date(from).format("%d %b"), cfg.date(to).format("%d %b %Y"));
            println!("  {:<24} {a} to {b}  in {place}", cfg.holidays[i].name);
        }
    }

    if let Some(heat) = &cfg.heat {
        let hot: Vec<(usize, Vec<(usize, usize)>)> =
            (0..cfg.cities.len()).map(|c| (c, cfg.hot_spells(c))).filter(|(_, s)| !s.is_empty()).collect();
        if !hot.is_empty() {
            println!("\nHot season (expected high above {}C)", heat.above);
        }
        for (city, spells) in hot {
            let spells: Vec<String> = spells
                .iter()
                .map(|&(a, b)| format!("{} to {}", cfg.date(a).format("%d %b %Y"), cfg.date(b).format("%d %b %Y")))
                .collect();
            let there = (0..days).filter(|&d| sol.plan[d] == city && cfg.is_hot(city, d)).count();
            println!("  {:<12} {}  ({there} hot days spent there)", cfg.cities[city].name, spells.join(", "));
        }
    }

    let occasions = cfg.occasion_days()?;
    if !occasions.is_empty() {
        println!("\nOccasions");
    }
    for (i, day) in occasions {
        let place = if sol.plan[day] == trip_node {
            countries::find(&trip_on(day).country).expect("validated").city
        } else {
            cfg.cities[sol.plan[day]].name.as_str()
        };
        println!("  {:<24} {}  in {place}", cfg.occasions[i].name, cfg.date(day).format("%d %b %Y"));
    }

    let letters = letters(cfg);
    println!();
    let mut d = 0;
    while d < days {
        let first = cfg.date(d);
        print!("{} ", first.format("%b %y"));
        print!("{}", " ".repeat(first.day0() as usize));
        while d < days && cfg.date(d).month() == first.month() {
            let ch = if sol.plan[d] == trip_node { '*' } else { letters[sol.plan[d]] };
            print!("{}", if problem.pinned[d].is_some() { ch.to_ascii_lowercase() } else { ch });
            d += 1;
        }
        println!();
    }
    let mut legend: Vec<String> =
        cfg.cities.iter().zip(&letters).map(|(c, l)| format!("{l} {}", c.name)).collect();
    if !cfg.trips.is_empty() {
        legend.push("* Trip".into());
    }
    println!("\n{}  (lowercase = pinned)", legend.join("   "));

    if !cfg.trips.is_empty() {
        let seen = surprise::visited(cfg)?.len();
        let left = COUNTRIES.len() - seen;
        let in_window = cfg.trips.iter().filter(|t| cfg.day_range(t.from, t.to).is_some()).count();
        print!("\nCountries: {seen} of {} covered, {left} to go.", COUNTRIES.len());
        if in_window > 0 {
            let years = left as f64 * days as f64 / 365.0 / in_window as f64;
            print!(" At {in_window} new countries per {days} days that is {years:.0} more years.");
        }
        println!();
    }
    Ok(())
}

/// A distinct uppercase letter per city, taken from its name where possible.
fn letters(cfg: &Config) -> Vec<char> {
    let mut used: Vec<char> = Vec::new();
    for city in &cfg.cities {
        let ch = city
            .name
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_uppercase())
            .chain('A'..='Z')
            .find(|c| !used.contains(c))
            .unwrap_or('?');
        used.push(ch);
    }
    used
}
