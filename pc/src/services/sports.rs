//! Upcoming events for Manchester United, UFC and Formula 1, for plugins/50-sports and 55-formel1.
//! The last good answer from every source is kept on disk, so the page also works when a source is down.

use std::{collections::BTreeMap, fs, sync::atomic::Ordering, time::Duration};

use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, TimeDelta, Utc, Weekday};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use super::Service;
use crate::{Hub, config, lang::{english, tr, trf}};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SportCategory {
    ManUtd,
    Ufc,
    Formula1,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SportEvent {
    pub category: SportCategory,
    pub title: String,
    pub subtitle: String,
    pub start_time_utc: DateTime<Utc>,
    pub venue: Option<String>,
}

struct Source {
    name: &'static str,
    /// An address that does not exist yet is fine, as long as one does: next year's calendar comes late.
    urls: fn(DateTime<Utc>) -> Vec<String>,
    parse: fn(&str) -> Result<Vec<SportEvent>>,
}

const SOURCES: [Source; 5] = [
    Source {
        name: "Premier League",
        urls: |now| {
            let season = if now.month() >= 7 { now.year() } else { now.year() - 1 };
            vec![format!("https://fixturedownload.com/feed/json/epl-{season}/man-utd")]
        },
        parse: premier_league,
    },
    // The free key gives only the very next match, but that includes the cups.
    Source {
        name: "Cup",
        urls: |_| vec!["https://www.thesportsdb.com/api/v1/json/123/eventsnext.php?id=133612".into()],
        parse: next_match,
    },
    Source {
        name: "UFC",
        urls: |_| vec!["https://raw.githubusercontent.com/clarencechaan/ufc-cal/ics/UFC.ics".into()],
        parse: ufc,
    },
    Source {
        name: "Formel 1",
        urls: |now| {
            let url = |year| format!("https://raw.githubusercontent.com/sportstimes/f1/main/_db/f1/{year}.json");
            vec![url(now.year()), url(now.year() + 1)]
        },
        parse: formula1,
    },
    Source {
        name: "OpenF1",
        urls: |now| [0, 1].map(|n| format!("https://api.openf1.org/v1/sessions?year={}", now.year() + n)).into(),
        parse: openf1,
    },
];

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    fetched: Option<DateTime<Utc>>,
    /// Source name -> its events.
    events: BTreeMap<String, Vec<SportEvent>>,
}

impl Cache {
    /// Returns the sources that failed; those keep their old events.
    fn refresh(&mut self, now: DateTime<Utc>, get: impl Fn(&str) -> Result<Option<String>>) -> Vec<&'static str> {
        let mut failed = Vec::new();
        for source in &SOURCES {
            let answer = |url: &String| get(url)?.map(|text| (source.parse)(&text)).transpose();
            // All or nothing, or a passing error on one address would wipe the events it gave last time.
            match (source.urls)(now).iter().filter_map(|url| answer(url).transpose()).collect::<Result<Vec<_>>>() {
                Ok(answers) if !answers.is_empty() => {
                    self.events.insert(source.name.into(), answers.concat());
                    self.fetched = Some(now);
                }
                _ => failed.push(source.name),
            }
        }
        failed
    }

    fn upcoming(&self, now: DateTime<Utc>) -> Vec<SportEvent> {
        let mut out: Vec<SportEvent> = Vec::new();
        for event in SOURCES.iter().filter_map(|s| self.events.get(s.name)).flatten() {
            // Two sources know most events. A team never plays twice in half a day.
            let same = |e: &&mut SportEvent| {
                let apart = (e.start_time_utc - event.start_time_utc).abs();
                e.category == event.category
                    && apart < TimeDelta::hours(12)
                    && match e.category {
                        SportCategory::ManUtd => true,
                        SportCategory::Ufc => false,
                        SportCategory::Formula1 => e.subtitle == event.subtitle,
                    }
            };
            match out.iter_mut().find(same) {
                // The calendar has the names, but OpenF1 was right where their times differed.
                Some(known) if known.category == SportCategory::Formula1 => known.start_time_utc = event.start_time_utc,
                Some(_) => {}
                None => out.push(event.clone()),
            }
        }
        // Something that has started stays for as long as it may last.
        out.retain(|e| e.start_time_utc + lasts(e) > now);
        out.sort_by_key(|e| e.start_time_utc);
        out
    }
}

/// About how long it goes on.
fn lasts(event: &SportEvent) -> TimeDelta {
    TimeDelta::hours(match (event.category, event.subtitle.as_str()) {
        (SportCategory::Formula1, _) if event.title == TESTING => 8,
        (SportCategory::Formula1, name) if name != RACE => 1,
        _ => 3,
    })
}

const TESTING: &str = "Testing før sesongen";
const RACE: &str = "Løp";

pub struct Sports {
    hub: &'static Hub,
    cache: Cache,
    tried: Option<DateTime<Utc>>,
    failed: Vec<&'static str>,
    /// How many presses on "Oppdater nå" are done.
    presses: u32,
    started: bool,
}

impl Sports {
    pub fn new(hub: &'static Hub) -> Self {
        let text = fs::read_to_string(config::file("sports.json")).unwrap_or_default();
        let cache: Cache = serde_json::from_str(&text).unwrap_or_default();
        Self { hub, tried: cache.fetched, cache, failed: Vec::new(), presses: 0, started: false }
    }
}

impl Service for Sports {
    fn name(&self) -> &'static str {
        "sports"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn poll(&mut self) -> Value {
        let now = Utc::now();
        let presses = self.hub.refresh_sports.load(Ordering::Relaxed);
        let wait = if self.failed.is_empty() { self.hub.config.borrow().sports_minutes } else { 5 };
        let due = self.tried.is_none_or(|t| (now - t).abs() >= TimeDelta::minutes(wait.into()));
        // The first round only shows what is saved, so the page never waits for the network.
        if std::mem::replace(&mut self.started, true) && (due || presses != self.presses) {
            self.failed = self.cache.refresh(now, download);
            (self.tried, self.presses) = (Some(now), presses);
            if !self.failed.is_empty() {
                let names: Vec<_> = self.failed.iter().map(|name| translated(name)).collect();
                self.hub.log(trf!("Sport: fikk ikke svar fra {}", "Sports: no answer from {}", names.join(", ")));
            }
            let saved = serde_json::to_string(&self.cache).map(|text| fs::write(config::file("sports.json"), text));
            if !matches!(saved, Ok(Ok(()))) {
                self.hub.log(tr("Sport: fikk ikke lagret kampene på disken", "Sports: could not save the events on disk").into());
            }
        }
        let mut events = self.cache.upcoming(now);
        for event in &mut events {
            event.title = translated(&event.title);
            event.subtitle = translated(&event.subtitle);
        }
        json!({
            "events": events,
            "fetched": self.cache.fetched,
            "failed": self.failed.iter().map(|name| translated(name)).collect::<Vec<_>>(),
            "presses": self.presses,
        })
    }
}

/// The saved events are in Norwegian.
fn translated(text: &str) -> String {
    if !english() {
        return text.into();
    }
    match text {
        "Formel 1" => "Formula 1".into(),
        TESTING => "Pre-season testing".into(),
        RACE => "Race".into(),
        "Hovedkort" => "Main card".into(),
        "Sprintkvalifisering" => "Sprint qualifying".into(),
        "Kvalifisering" => "Qualifying".into(),
        _ => text.replace("Trening ", "Practice ").replace("Dag ", "Day "),
    }
}

/// None = there is no such page.
fn download(url: &str) -> Result<Option<String>> {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    let request = ureq::get(url).config().tls_config(tls).timeout_global(Some(Duration::from_secs(15))).build();
    match request.call() {
        Err(ureq::Error::StatusCode(404)) => Ok(None),
        answer => Ok(Some(answer?.body_mut().read_to_string()?)),
    }
}

fn premier_league(text: &str) -> Result<Vec<SportEvent>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "PascalCase")]
    struct Match {
        date_utc: String,
        location: Option<String>,
        home_team: String,
        away_team: String,
    }
    let matches: Vec<Match> = serde_json::from_str(text)?;
    ensure!(!matches.is_empty(), "no matches");
    let event = |m: Match| {
        Ok(SportEvent {
            category: SportCategory::ManUtd,
            title: format!("{} vs {}", m.home_team, m.away_team),
            subtitle: "Premier League".into(),
            start_time_utc: NaiveDateTime::parse_from_str(&m.date_utc, "%Y-%m-%d %H:%M:%SZ")?.and_utc(),
            venue: m.location,
        })
    };
    matches.into_iter().map(event).collect()
}

fn next_match(text: &str) -> Result<Vec<SportEvent>> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Match {
        str_event: String,
        str_league: String,
        str_timestamp: String,
        str_venue: Option<String>,
    }
    #[derive(Deserialize)]
    struct Answer {
        events: Option<Vec<Match>>, // null between seasons
    }
    let event = |m: Match| {
        Ok(SportEvent {
            category: SportCategory::ManUtd,
            title: m.str_event.replace("Manchester United", "Man Utd"),
            subtitle: m.str_league,
            start_time_utc: m.str_timestamp.parse::<NaiveDateTime>()?.and_utc(),
            venue: m.str_venue.filter(|v| !v.is_empty()),
        })
    };
    serde_json::from_str::<Answer>(text)?.events.unwrap_or_default().into_iter().map(event).collect()
}

/// An iCal file. The time is the start of the main card.
fn ufc(text: &str) -> Result<Vec<SportEvent>> {
    // Long lines continue on the next one after a space or tab.
    let text = text.replace("\r\n", "\n").replace("\n ", "").replace("\n\t", "");
    let events: Result<Vec<_>> = text
        .split("BEGIN:VEVENT")
        .skip(1)
        .map(|block| {
            let field = |name: &str| {
                let line = block.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?;
                Some(line.replace("\\,", ",").replace("\\;", ";"))
            };
            let start = field("DTSTART").context("DTSTART")?;
            Ok(SportEvent {
                category: SportCategory::Ufc,
                title: field("SUMMARY").context("SUMMARY")?,
                subtitle: "Hovedkort".into(),
                start_time_utc: NaiveDateTime::parse_from_str(&start, "%Y%m%dT%H%M%SZ")?.and_utc(),
                venue: field("LOCATION"),
            })
        })
        .collect();
    match events {
        Ok(events) if events.is_empty() => bail!("no events"),
        events => events,
    }
}

fn formula1(text: &str) -> Result<Vec<SportEvent>> {
    #[derive(Deserialize)]
    struct Race {
        name: String,
        location: String,
        sessions: BTreeMap<String, DateTime<Utc>>,
    }
    #[derive(Deserialize)]
    struct Season {
        races: Vec<Race>,
    }
    let mut events = Vec::new();
    for race in serde_json::from_str::<Season>(text)?.races {
        let names = [
            ("fp1", "Trening 1"),
            ("fp2", "Trening 2"),
            ("fp3", "Trening 3"),
            ("sprintQualifying", "Sprintkvalifisering"),
            ("sprint", "Sprint"),
            ("qualifying", "Kvalifisering"),
            ("gp", RACE),
        ];
        for (key, name) in names {
            if let Some(start) = race.sessions.get(key) {
                events.push(SportEvent {
                    category: SportCategory::Formula1,
                    title: format!("{} GP", race.name),
                    subtitle: name.into(),
                    start_time_utc: *start,
                    venue: Some(race.location.clone()),
                });
            }
        }
    }
    Ok(events)
}

/// All sessions, and the only source with the test days.
fn openf1(text: &str) -> Result<Vec<SportEvent>> {
    #[derive(Deserialize)]
    struct Session {
        session_name: String,
        date_start: DateTime<Utc>,
        gmt_offset: String,
        location: String,
        #[serde(default)]
        is_cancelled: bool,
    }
    let sessions: Vec<Session> = serde_json::from_str(text)?;
    let event = |s: Session| {
        let testing = s.session_name.strip_prefix("Day ");
        let name = match s.session_name.as_str() {
            "Practice 1" => "Trening 1".into(),
            "Practice 2" => "Trening 2".into(),
            "Practice 3" => "Trening 3".into(),
            "Sprint Qualifying" => "Sprintkvalifisering".into(),
            "Sprint" => "Sprint".into(),
            "Qualifying" => "Kvalifisering".into(),
            "Race" => RACE.into(),
            _ => format!("Dag {}", testing?),
        };
        // They use the offset of the race day for the whole weekend, but summer time in Melbourne
        // ends on the first Sunday of April, which can be that day.
        let local = s.date_start + TimeDelta::hours(10);
        let first_sunday = NaiveDate::from_weekday_of_month_opt(local.year(), 4, Weekday::Sun, 1)?;
        let summer = s.location == "Melbourne" && s.gmt_offset == "10:00:00" && local.date_naive() < first_sunday;
        (!s.is_cancelled).then(|| SportEvent {
            category: SportCategory::Formula1,
            title: if testing.is_some() { TESTING.into() } else { format!("{} GP", s.location) },
            subtitle: name,
            start_time_utc: s.date_start - TimeDelta::hours(summer.into()),
            venue: Some(s.location),
        })
    };
    Ok(sessions.into_iter().filter_map(event).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAGUE: &str = r#"[{"DateUtc":"2026-12-27 16:30:00Z","Location":"Old Trafford","HomeTeam":"Man Utd","AwayTeam":"Nott'm Forest"}]"#;
    const NEXT: &str = r#"{"events":[{"strEvent":"Manchester United vs Nottingham Forest","strLeague":"English Premier League","strTimestamp":"2026-12-27T16:30:00","strVenue":""}]}"#;
    const UFC: &str = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:UFC 336: Van vs \r\n Kape\r\nDTSTART:20270131T010000Z\r\nLOCATION:Scotiabank Arena\\, Toronto\r\nEND:VEVENT\r\n";
    const F1: &str = r#"{"races":[{"name":"Bahrain","location":"Sakhir","sessions":{"fp1":"2027-03-12T11:30:00Z","gp":"2027-03-14T15:00:00Z"}}]}"#;

    const TESTS: &str = r#"[{"session_name":"Day 1","date_start":"2027-02-24T04:00:00+00:00","gmt_offset":"04:00:00","location":"Sakhir","is_cancelled":false},
        {"session_name":"Day 2","date_start":"2027-02-25T04:00:00+00:00","gmt_offset":"04:00:00","location":"Sakhir","is_cancelled":true},
        {"session_name":"Practice 1","date_start":"2027-03-12T12:30:00+00:00","gmt_offset":"04:00:00","location":"Sakhir"},
        {"session_name":"Qualifying","date_start":"2027-04-03T06:00:00+00:00","gmt_offset":"10:00:00","location":"Melbourne"},
        {"session_name":"Race","date_start":"2027-04-04T05:00:00+00:00","gmt_offset":"10:00:00","location":"Melbourne"}]"#;

    fn internet(url: &str) -> Result<Option<String>> {
        Ok(Some(match url {
            u if u.contains("epl-2026") => LEAGUE,
            u if u.contains("thesportsdb") => NEXT,
            u if u.contains("UFC.ics") => UFC,
            u if u.contains("2027.json") => F1,
            u if u.contains("year=2027") => TESTS,
            _ => return Ok(None),
        }
        .into()))
    }

    #[test]
    fn all_sources_become_the_same_kind_of_event() {
        let now = "2026-12-22T12:00:00Z".parse().unwrap();
        let mut cache = Cache::default();
        assert!(cache.refresh(now, internet).is_empty());
        let found = cache.upcoming(now);
        let titles: Vec<_> = found.iter().map(|e| (e.title.as_str(), e.subtitle.as_str())).collect();
        // The match that both football sources have is there once.
        let wanted = [("Man Utd vs Nott'm Forest", "Premier League"), ("UFC 336: Van vs Kape", "Hovedkort"), (TESTING, "Dag 1"), ("Bahrain GP", "Trening 1"), ("Bahrain GP", "Løp"),
            ("Melbourne GP", "Kvalifisering"), ("Melbourne GP", "Løp")];
        assert_eq!(titles, wanted);
        assert_eq!(found[1].venue.as_deref(), Some("Scotiabank Arena, Toronto"));
        let start = |i: usize| found[i].start_time_utc.format("%d %H:%M").to_string();
        // OpenF1 decides the time; one hour off for Melbourne until summer time ends.
        assert_eq!([start(3), start(5), start(6)], ["12 12:30", "03 05:00", "04 05:00"]);
        assert_eq!(found[4].start_time_utc.to_rfc3339(), "2027-03-14T15:00:00+00:00");
    }

    #[test]
    fn all_session_names_are_translated() {
        crate::lang::set(crate::lang::Language::English);
        let all: Vec<_> = ["Trening 1", "Sprintkvalifisering", "Dag 2", TESTING, "Bahrain GP"].map(translated).into();
        crate::lang::set(crate::lang::Language::Norwegian); // the other tests expect it
        assert_eq!(all, ["Practice 1", "Sprint qualifying", "Day 2", "Pre-season testing", "Bahrain GP"]);
    }

    #[test]
    fn old_events_survive_without_internet_and_past_ones_disappear() {
        let now = "2026-12-22T12:00:00Z".parse().unwrap();
        let mut cache = Cache::default();
        cache.refresh(now, internet);
        let mut cache: Cache = serde_json::from_str(&serde_json::to_string(&cache).unwrap()).unwrap();
        assert_eq!(cache.refresh(now, |_| bail!("offline")).len(), 5);
        assert_eq!(cache.refresh(now, |_| Ok(Some("<html>Access Denied</html>".into()))).len(), 5);
        assert_eq!((cache.upcoming(now).len(), cache.fetched), (7, Some(now)));
        assert_eq!(cache.upcoming("2026-12-27T18:00:00Z".parse().unwrap()).len(), 7); // being played
        assert_eq!(cache.upcoming("2026-12-27T20:00:00Z".parse().unwrap()).len(), 6);
        // This year's calendar answers, but next year's breaks off: keep what we had.
        let broken = |url: &str| if url.contains("2027") { bail!("timeout") } else { Ok(Some(F1.replace("2027", "2026"))) };
        assert!(cache.refresh(now, broken).contains(&"Formel 1"));
        assert_eq!(cache.upcoming(now).last().unwrap().subtitle, RACE);
    }
}
