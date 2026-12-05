//! The calendar remembered between runs: the last plan and the blocks given
//! on the command line, kept in a file beside the program.

use std::path::{Path, PathBuf};

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::config::Pin;

pub const FILE_NAME: &str = "calendar_state.toml";

#[derive(Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct State {
    /// Day the calendar was saved.
    pub saved: Option<NaiveDate>,
    /// Blocks given with --pin and --current, reapplied on later runs.
    #[serde(default)]
    pub pins: Vec<Pin>,
    /// The plan as last printed.
    #[serde(default)]
    pub stays: Vec<Stay>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Stay {
    /// A city id, or `trip:Country` for a trip.
    pub city: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
}

/// The state file beside the running program.
pub fn default_path() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("locating the program: {e}"))?;
    Ok(exe.with_file_name(FILE_NAME))
}

/// Reads the state file; a missing file is simply no memory yet.
pub fn load(path: &Path) -> Result<Option<State>, String> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("reading {}: {e}", path.display())),
    };
    toml::from_str(&text)
        .map(Some)
        .map_err(|e| format!("{}: {e}\nFix or delete the file, or rerun with --forget.", path.display()))
}

pub fn save(path: &Path, state: &State) -> Result<(), String> {
    let text = toml::to_string(state).map_err(|e| format!("encoding the calendar: {e}"))?;
    let header = "# Written by calendar_optimizer on every run; delete it to start fresh.\n";
    std::fs::write(path, format!("{header}{text}")).map_err(|e| format!("saving {}: {e}", path.display()))
}

/// Collapses a day-by-day list of labels into stays.
pub fn stays(start: NaiveDate, labels: &[String]) -> Vec<Stay> {
    let mut out: Vec<Stay> = Vec::new();
    for (d, label) in labels.iter().enumerate() {
        let date = start + chrono::Duration::days(d as i64);
        match out.last_mut() {
            Some(stay) if stay.city == *label => stay.to = date,
            _ => out.push(Stay { city: label.clone(), from: date, to: date }),
        }
    }
    out
}

/// Where the remembered calendar had you on `date`.
pub fn city_on(stays: &[Stay], date: NaiveDate) -> Option<&str> {
    stays.iter().find(|s| s.from <= date && date <= s.to).map(|s| s.city.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn stays_collapse_runs_and_look_up_by_date() {
        let labels: Vec<String> = ["dubai", "dubai", "sf", "trip:Japan", "trip:Japan", "dubai"].map(String::from).into();
        let s = stays(date("2026-12-30"), &labels);
        assert_eq!(s.len(), 4);
        assert_eq!(s[0], Stay { city: "dubai".into(), from: date("2026-12-30"), to: date("2026-12-31") });
        assert_eq!(s[2], Stay { city: "trip:Japan".into(), from: date("2027-01-02"), to: date("2027-01-03") });
        assert_eq!(city_on(&s, date("2027-01-01")), Some("sf"));
        assert_eq!(city_on(&s, date("2027-01-04")), Some("dubai"));
        assert_eq!(city_on(&s, date("2027-01-05")), None);
        assert!(stays(date("2027-01-01"), &[]).is_empty());
    }

    #[test]
    fn round_trips_through_the_file() {
        let path = std::env::temp_dir().join(format!("calendar_state_test_{}.toml", std::process::id()));
        let _ = std::fs::remove_file(&path);
        assert!(load(&path).unwrap().is_none(), "no file yet");

        let state = State {
            saved: Some(date("2026-12-05")),
            pins: vec![
                Pin { city: "dubai".into(), from: date("2026-12-05"), to: date("2027-01-10"), note: Some("current".into()) },
                Pin { city: "sf".into(), from: date("2027-05-10"), to: date("2027-05-21"), note: None },
            ],
            stays: stays(date("2026-12-05"), &["dubai".to_string(), "dubai".to_string(), "sf".to_string()]),
        };
        save(&path, &state).unwrap();
        let back = load(&path).unwrap().unwrap();
        assert_eq!(back.saved, state.saved);
        assert_eq!(back.stays, state.stays);
        assert_eq!(back.pins.len(), 2);
        assert_eq!(back.pins[0].note.as_deref(), Some("current"));
        assert_eq!((back.pins[1].city.as_str(), back.pins[1].note.as_deref()), ("sf", None));

        std::fs::write(&path, "stays = 3").unwrap();
        assert!(load(&path).err().expect("corrupt file").contains("--forget"));
        std::fs::remove_file(&path).unwrap();
    }

    #[test]
    fn default_path_sits_beside_the_program() {
        let path = default_path().unwrap();
        assert_eq!(path.file_name().unwrap(), FILE_NAME);
        assert_eq!(path.parent(), std::env::current_exe().unwrap().parent());
    }
}
