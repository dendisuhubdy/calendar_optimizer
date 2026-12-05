//! Runs the built binary end to end.

use std::path::PathBuf;
use std::process::{Command, Output};

const CONFIG: &str = r#"
start = "2027-01-01"
end = "2027-02-28"
start_city = "home"
hour_penalty = 0.5

[[cities]]
id = "home"
name = "Home"
min_stay = 3
lat = 25.2
lon = 55.3
monthly = [2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0, 2.0]

[[cities]]
id = "away"
name = "Away"
min_stay = 5
lat = -8.65
lon = 115.13
monthly = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]

[[flights]]
a = "home"
b = "away"
hours = 4.0
jet_hours = 3.0
via = ["Singapore", "Tokyo"]

[day_bounds]
city = "away"
min = 0
max = 20
"#;

fn config_file(name: &str, text: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("calendar_optimizer_cli_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, text).unwrap();
    path
}

fn run(config: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_calendar_optimizer"))
        .arg("--config")
        .arg(config)
        .arg("--no-state")
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn prints_a_plan() {
    let out = run(&config_file("plan.toml", CONFIG), &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Plan 2027-01-01 to 2027-02-28 (59 days), commercial flights, score 118.0"), "{text}");
    assert!(text.contains("0 flights"), "{text}");
    assert!(text.contains(&format!("Jan 27 {}", "H".repeat(31))), "{text}");
}

#[test]
fn pin_changes_the_plan_and_shows_lowercase() {
    let out = run(&config_file("pin.toml", CONFIG), &["--pin", "away:2027-01-10..2027-01-12"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("pinned 10 Jan..12 Jan"), "{text}");
    assert!(text.contains("2 flights, 8 hours in transit"), "{text}");
    assert!(text.contains(&format!("Jan 27 {}aaa{}", "H".repeat(9), "H".repeat(19))), "{text}");
}

#[test]
fn start_and_end_override_the_window() {
    let out = run(&config_file("window.toml", CONFIG), &["--start", "2027-01-10", "--end", "2027-01-19"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("(10 days)"), "{}", stdout(&out));
}

#[test]
fn month_rows_are_indented_to_the_start_day() {
    let out = run(&config_file("indent.toml", CONFIG), &["--start", "2027-01-29", "--end", "2027-02-02"]);
    let text = stdout(&out);
    assert!(text.contains(&format!("Jan 27 {}HHH\n", " ".repeat(28))), "{text}");
    assert!(text.contains("Feb 27 HH\n"), "{text}");
}

#[test]
fn impossible_pins_fail_with_an_explanation() {
    let out = run(&config_file("impossible.toml", CONFIG), &["--pin", "away:2027-01-01..2027-01-25"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("no feasible plan"), "{}", stderr(&out));
    assert!(stdout(&out).is_empty());
}

#[test]
fn bad_input_fails_cleanly() {
    let config = config_file("bad.toml", CONFIG);
    let cases: [(&[&str], &str); 4] = [
        (&["--pin", "tokyo:2027-01-05"], "unknown city 'tokyo'"),
        (&["--pin", "away"], "expected city:FROM..TO"),
        (&["--pin", "away:2027-01-40"], "bad date"),
        (&["--end", "2026-01-01"], "end is before start"),
    ];
    for (args, message) in cases {
        let out = run(&config, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}");
        assert!(stderr(&out).contains(message), "{args:?}: {}", stderr(&out));
    }
}

#[test]
fn missing_or_invalid_config_fails_cleanly() {
    let out = run(&PathBuf::from("/nonexistent/planner.toml"), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("reading /nonexistent/planner.toml"), "{}", stderr(&out));

    let out = run(&config_file("typo.toml", &CONFIG.replace("hour_penalty", "hour_penalti")), &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("hour_penalti"), "{}", stderr(&out));
}

#[test]
fn holiday_week_is_reported_and_overridable() {
    let config = config_file("holiday.toml", &format!("{CONFIG}\n[[holidays]]\nid = \"gf_birthday\"\nname = \"Birthday\"\ndate = \"01-15\"\n"));
    let text = stdout(&run(&config, &[]));
    assert!(text.contains("Birthday") && text.contains("12 Jan to 18 Jan 2027  in Home"), "{text}");

    let text = stdout(&run(&config, &["--holiday", "gf_birthday=02-10"]));
    assert!(text.contains("07 Feb to 13 Feb 2027  in Home"), "{text}");

    // A pin that starts mid-week forces the whole week to be spent there.
    let text = stdout(&run(&config, &["--pin", "away:2027-01-15..2027-01-16"]));
    assert!(text.contains("12 Jan to 18 Jan 2027  in Away"), "{text}");

    let out = run(&config, &["--holiday", "gf_birthday=24-09"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("is not MM-DD"), "{}", stderr(&out));
}

#[test]
fn surprise_draws_trips_and_save_persists_them() {
    let config = config_file("surprise.toml", &format!("visited = [\"Indonesia\"]\n{CONFIG}"));
    let first = run(&config, &["--surprise", "1", "--seed", "5"]);
    assert!(first.status.success(), "{}", stderr(&first));
    let text = stdout(&first);
    assert!(text.contains("Surprise trips (seed 5, dates chosen by the optimizer)") && text.contains("Trips not saved"), "{text}");
    assert!(text.contains("Countries: 2 of 196 covered, 194 to go."), "{text}");
    assert_eq!(std::fs::read_to_string(&config).unwrap().matches("[[trips]]").count(), 0);

    // Same seed, same trip; --save writes it to the file.
    let saved = run(&config, &["--surprise", "1", "--seed", "5", "--save"]);
    let trip_line = |t: &str| t.lines().nth(1).unwrap().to_string();
    assert_eq!(trip_line(&stdout(&saved)), trip_line(&text));
    assert_eq!(std::fs::read_to_string(&config).unwrap().matches("[[trips]]").count(), 1);

    // The saved trip is now part of every plan and counts as visited.
    let text = stdout(&run(&config, &[]));
    assert!(text.contains("  trip\n") && text.contains("Countries: 2 of 196"), "{text}");
    let text = stdout(&run(&config, &["--surprise", "1", "--seed", "5"]));
    assert!(text.contains("Countries: 3 of 196"), "{text}");
}

#[test]
fn surprise_flags_are_validated() {
    let config = config_file("flags.toml", CONFIG);
    assert_eq!(run(&config, &["--save"]).status.code(), Some(2), "--save needs --surprise");
    let out = run(&config_file("typo_country.toml", &format!("visited = [\"Atlantis\"]\n{CONFIG}")), &[]);
    assert!(stderr(&out).contains("unknown country 'Atlantis'"), "{}", stderr(&out));
}

#[test]
fn flight_rows_show_route_and_own_jet_changes_hours() {
    let config = config_file("flights.toml", CONFIG);
    let pin = ["--pin", "away:2027-01-10..2027-01-12"];
    let text = stdout(&run(&config, &pin));
    assert!(text.contains("commercial flights"), "{text}");
    assert!(text.contains("    10 Jan  Home -> Away via Singapore or Tokyo, 4.0h"), "{text}");
    assert!(text.contains("    13 Jan  Away -> Home via Singapore or Tokyo, 4.0h"), "{text}");

    let text = stdout(&run(&config, &["--own-jet", pin[0], pin[1]]));
    assert!(text.contains("own jet"), "{text}");
    assert!(text.contains("    10 Jan  Home -> Away via Singapore or Tokyo, 3.0h"), "{text}");
    assert!(text.contains("2 flights, 6 hours in transit"), "{text}");
}

#[test]
fn window_defaults_to_two_years_past_the_start() {
    let config = config_file("default_window.toml", &CONFIG.replace("start = \"2027-01-01\"\nend = \"2027-02-28\"\n", ""));
    let text = stdout(&run(&config, &["--start", "2026-12-05"]));
    assert!(text.contains("Plan 2026-12-05 to 2028-12-31 (758 days)"), "{text}");
    assert!(text.contains("Days by year") && text.contains("  2026  Home 27") && text.contains("  2028  Home 366"), "{text}");
}

#[test]
fn current_location_is_kept_and_routed_from() {
    // Day limits count per calendar year, so allow the 27 December days away.
    let config = config_file("current.toml", &CONFIG.replace("2027-01-01", "2026-12-05").replace("max = 20", "max = 40"));
    // Typed with the year slip from the example: January 2026 means January 2027.
    let out = run(&config, &["--current", "Away, 5 December 2026 - 10 January 2026"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stderr(&out).contains("reading the end date as 2027-01-10"), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Away                       Sat 05 Dec 2026  Sun 10 Jan 2027    37  current 05 Dec..10 Jan"), "{text}");
    // Already there on day one, so the only flight is the one home afterwards.
    assert!(text.contains("    11 Jan  Away -> Home via Singapore or Tokyo, 4.0h"), "{text}");
    assert!(text.contains("1 flights, 4 hours in transit"), "{text}");

    let out = run(&config, &["--current", "Atlantis, 5 December 2026 - 10 January 2027"]);
    assert!(stderr(&out).contains("unknown city 'Atlantis'"), "{}", stderr(&out));
    let out = run(&config, &["--current", "Away 5 December"]);
    assert!(stderr(&out).contains("expected 'City, start date - end date'"), "{}", stderr(&out));
}

#[test]
fn flight_rows_show_time_at_the_connection() {
    let config = config_file("stops.toml", &CONFIG.replace("jet_hours = 3.0", "jet_hours = 3.0\nstop_hours = 1.5\njet_stop_hours = 0.5"));
    let pin = ["--pin", "away:2027-01-10..2027-01-12"];
    let text = stdout(&run(&config, &pin));
    assert!(text.contains("    10 Jan  Home -> Away via Singapore or Tokyo (1.5h stop), 4.0h total (2.5h flying)"), "{text}");
    let text = stdout(&run(&config, &["--own-jet", pin[0], pin[1]]));
    assert!(text.contains("    13 Jan  Away -> Home via Singapore or Tokyo (0.5h stop), 3.0h total (2.5h flying)"), "{text}");
}

#[test]
fn random_dates_flag_restores_random_placement() {
    let config = config_file("random_dates.toml", CONFIG);
    let text = stdout(&run(&config, &["--surprise", "1", "--seed", "5", "--random-dates"]));
    assert!(text.contains("Surprise trips (seed 5, random dates)"), "{text}");
    assert_eq!(run(&config, &["--random-dates"]).status.code(), Some(2), "needs --surprise");
}

/// Runs with the calendar remembered in `state` rather than switched off.
fn run_remembering(config: &PathBuf, state: &PathBuf, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_calendar_optimizer"))
        .arg("--config")
        .arg(config)
        .arg("--state")
        .arg(state)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn calendar_is_remembered_between_runs() {
    let config = config_file("memory.toml", CONFIG);
    let state = config.with_file_name("memory_state.toml");
    let _ = std::fs::remove_file(&state);

    // First run: nothing to load, the plan and the block are saved.
    let first = run_remembering(&config, &state, &["--current", "Away, 1 January 2027 - 7 January 2027"]);
    assert!(first.status.success(), "{}", stderr(&first));
    let text = stdout(&first);
    assert!(!text.contains("Previous calendar loaded"), "{text}");
    assert!(text.contains(&format!("Calendar saved to {}", state.display())), "{text}");
    let saved = std::fs::read_to_string(&state).unwrap();
    assert!(saved.contains("[[pins]]") && saved.contains("note = \"current\"") && saved.contains("[[stays]]"), "{saved}");

    // Second run, no arguments: the block is reapplied and nothing changes.
    let text = stdout(&run_remembering(&config, &state, &[]));
    assert!(text.contains("Previous calendar loaded"), "{text}");
    assert!(text.contains("remembered: Away 2027-01-01 to 2027-01-07 (current)"), "{text}");
    assert!(text.contains("Away                       Fri 01 Jan 2027  Thu 07 Jan 2027     7  current"), "{text}");
    assert!(text.contains("No changes from the previous calendar."), "{text}");

    // A new pin shows up as a change against the remembered calendar.
    let text = stdout(&run_remembering(&config, &state, &["--pin", "away:2027-02-01..2027-02-05"]));
    assert!(text.contains("Changes from the previous calendar (5 days)"), "{text}");
    assert!(text.contains("01 Feb 2027 to 05 Feb 2027  Home -> Away"), "{text}");

    // A new block overlapping a remembered one replaces it.
    let text = stdout(&run_remembering(&config, &state, &["--current", "Home, 1 January 2027 - 3 January 2027"]));
    assert!(!text.contains("remembered: Away 2027-01-01"), "{text}");
    assert!(text.contains("remembered: away 2027-02-01 to 2027-02-05"), "{text}");
    assert!(text.contains("Home -> Away") || text.contains("Away -> Home"), "{text}");

    // --forget starts over; --no-state leaves the file untouched.
    let text = stdout(&run_remembering(&config, &state, &["--forget"]));
    assert!(!text.contains("Previous calendar loaded") && !text.contains("  pinned"), "{text}");
    assert!(!std::fs::read_to_string(&state).unwrap().contains("[[pins]]"));
    let before = std::fs::read_to_string(&state).unwrap();
    assert!(!stdout(&run(&config, &["--pin", "away:2027-02-01..2027-02-05"])).contains("Calendar saved"));
    assert_eq!(std::fs::read_to_string(&state).unwrap(), before);

    // A failed run does not overwrite the calendar, and a broken file is reported.
    assert_eq!(run_remembering(&config, &state, &["--pin", "tokyo:2027-01-05"]).status.code(), Some(1));
    assert_eq!(std::fs::read_to_string(&state).unwrap(), before);
    std::fs::write(&state, "this is not a calendar").unwrap();
    let out = run_remembering(&config, &state, &[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("--forget"), "{}", stderr(&out));
}

#[test]
fn hot_season_is_reported() {
    let config = config_file(
        "heat.toml",
        &format!(
            "{}\n[heat]\nabove = 35.0\npenalty = 6.0\n",
            CONFIG
                .replace("end = \"2027-02-28\"", "end = \"2027-12-31\"")
                .replace("name = \"Home\"", "name = \"Home\"\nhigh_c = [24.0, 25.0, 28.0, 32.5, 36.5, 39.5, 41.0, 41.0, 39.0, 35.0, 30.5, 26.0]")
                .replace("max = 20", "max = 300")
        ),
    );
    let out = run(&config, &[]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Hot season (expected high above 35C)"), "{text}");
    assert!(text.contains("  Home         0") && text.contains("May 2027 to 1"), "{text}");
    // Home scores 2 a day but only -4 when hot, so the hot season is spent away.
    assert!(text.contains("(0 hot days spent there)"), "{text}");
}

#[test]
fn visits_are_listed_by_year_with_gaps() {
    let config = config_file(
        "visits.toml",
        &format!("{}\n[visits]\ncity = \"away\"\nname = \"Parents\"\ncount = 0\n", CONFIG.replace("end = \"2027-02-28\"", "end = \"2028-01-31\"")),
    );
    let out = run(&config, &["--pin", "away:2027-01-10..2027-01-14", "--pin", "away:2027-03-01..2027-03-07", "--pin", "away:2028-01-05..2028-01-09"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("Parents (Away)\n  2027  2 visits, 12 days\n"), "{text}");
    assert!(text.contains("    Sun 10 Jan to Thu 14 Jan 2027    5 days\n"), "{text}");
    assert!(text.contains("    Mon 01 Mar to Sun 07 Mar 2027    7 days  after 45 days away\n"), "{text}");
    assert!(text.contains("  2028  1 visit, 5 days\n    Wed 05 Jan to Sun 09 Jan 2028    5 days  after 303 days away\n"), "{text}");
    assert!(text.contains("  Longest time away: 303 days"), "{text}");
}
