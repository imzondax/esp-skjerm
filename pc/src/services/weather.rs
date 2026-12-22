//! The forecast from MET Norway (the one on yr.no) for the chosen city, for plugins/25-vaer.

use std::collections::BTreeMap;

use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate, TimeDelta, TimeZone, Timelike, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Service, request};
use crate::{Hub, lang::{english, tr}};

const AGENT: &str = concat!("esp-skjerm/", env!("CARGO_PKG_VERSION")); // MET refuses programs without a name

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct City {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

impl Default for City {
    fn default() -> Self {
        Self { name: "Oslo".into(), lat: 59.9127, lon: 10.7461 }
    }
}

/// Cities all over the world, with a longer name that tells equal ones apart.
pub fn search(text: &str) -> Result<Vec<(String, City)>> {
    #[derive(Deserialize)]
    struct Answer {
        #[serde(default)]
        results: Vec<Place>,
    }
    #[derive(Deserialize)]
    struct Place {
        name: String,
        admin1: Option<String>,
        country: Option<String>,
        latitude: f64,
        longitude: f64,
    }
    let ask = request("https://geocoding-api.open-meteo.com/v1/search").query("name", text).query("count", "8");
    let answer: Answer = serde_json::from_str(&ask.query("language", if english() { "en" } else { "nb" }).call()?.body_mut().read_to_string()?)?;
    let row = |p: Place| {
        let long = [Some(p.name.clone()), p.admin1, p.country].into_iter().flatten().collect::<Vec<_>>().join(", ");
        (long, City { name: p.name, lat: p.latitude, lon: p.longitude })
    };
    Ok(answer.results.into_iter().map(row).collect())
}

#[derive(Deserialize)]
struct Hour {
    time: DateTime<Utc>,
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    instant: Instant,
    next_1_hours: Option<Period>,
    next_6_hours: Option<Period>,
}

#[derive(Deserialize)]
struct Instant {
    details: Details,
}

#[derive(Deserialize)]
struct Details {
    air_temperature: f64,
    wind_speed: f64,
}

#[derive(Deserialize)]
struct Period {
    summary: Summary,
    details: Rain,
}

#[derive(Deserialize)]
struct Summary {
    symbol_code: String,
}

#[derive(Deserialize)]
struct Rain {
    #[serde(default)]
    precipitation_amount: f64,
}

pub struct Weather {
    hub: &'static Hub,
    city: City,
    hours: Vec<Hour>,
    /// When to ask again.
    next: DateTime<Utc>,
}

impl Weather {
    pub fn new(hub: &'static Hub) -> Self {
        Self { hub, city: City::default(), hours: Vec::new(), next: DateTime::UNIX_EPOCH }
    }
}

impl Service for Weather {
    fn name(&self) -> &'static str {
        "weather"
    }

    fn interval(&self) -> std::time::Duration {
        std::time::Duration::from_secs(1)
    }

    fn poll(&mut self) -> Value {
        let city = self.hub.config.borrow().city.clone();
        if city != self.city {
            (self.city, self.hours, self.next) = (city, Vec::new(), DateTime::UNIX_EPOCH);
        }
        let now = Utc::now();
        if now >= self.next {
            match download(&self.city) {
                // MET tells when there is a new forecast, and wants nobody to ask before that.
                Ok((hours, expires)) => (self.hours, self.next) = (hours, expires.max(now + TimeDelta::minutes(10))),
                Err(_) => {
                    self.next = now + TimeDelta::minutes(5);
                    self.hub.log(tr("Vær: fikk ikke svar fra MET", "Weather: no answer from MET").into());
                }
            }
        }
        let mut value = summary(&self.hours, Local::now()).unwrap_or_else(|| json!({"error": true}));
        value["place"] = json!(self.city.name);
        value
    }
}

fn download(city: &City) -> Result<(Vec<Hour>, DateTime<Utc>)> {
    // More than four decimals is refused.
    let url = format!("https://api.met.no/weatherapi/locationforecast/2.0/compact?lat={:.4}&lon={:.4}", city.lat, city.lon);
    let mut answer = request(&url).header("User-Agent", AGENT).call()?;
    let expires = answer.headers().get("expires").and_then(|e| DateTime::parse_from_rfc2822(e.to_str().ok()?).ok());
    let mut all: Value = serde_json::from_str(&answer.body_mut().read_to_string()?)?;
    let hours = all.pointer_mut("/properties/timeseries").context("no forecast")?.take();
    Ok((serde_json::from_value(hours)?, expires.map_or(DateTime::UNIX_EPOCH, |e| e.to_utc())))
}

/// Now, every third hour, and the next days.
/// shortcut: hours and days follow the clock of the PC, so a city far away is shown in the PC's time.
fn summary<Tz: TimeZone>(hours: &[Hour], now: DateTime<Tz>) -> Option<Value> {
    // The forecast is by the hour for two to three days, and then for every six hours.
    let at = hours.iter().rposition(|h| h.time <= now)?;
    let period = |h: &Hour| h.data.next_1_hours.as_ref().or(h.data.next_6_hours.as_ref()).map(|p| (p.summary.symbol_code.clone(), p.details.precipitation_amount));
    let show = |h: &Hour| {
        let (symbol, rain) = period(h)?;
        let d = &h.data.instant.details;
        Some(json!({"time": h.time.timestamp_millis(), "temp": d.air_temperature, "wind": d.wind_speed, "symbol": symbol, "rain": rain}))
    };
    let current = show(&hours[at])?;
    let next: Vec<_> = (1..=5).filter_map(|n| hours.iter().find(|h| h.time == hours[at].time + TimeDelta::hours(3 * n))).filter_map(show).collect();

    let mut days: BTreeMap<NaiveDate, Vec<&Hour>> = BTreeMap::new();
    for h in &hours[at..] {
        days.entry(h.time.with_timezone(&now.timezone()).date_naive()).or_default().push(h);
    }
    days.remove(&now.date_naive());
    let day = |(date, hours): (NaiveDate, Vec<&Hour>)| {
        let hour = |h: &Hour| h.time.with_timezone(&now.timezone()).hour();
        // The weather of the day is that of the six hours that begin closest to noon.
        let noon = hours.iter().filter(|h| (9..=15).contains(&hour(h))).min_by_key(|h| hour(h).abs_diff(12))?;
        let temps = || hours.iter().map(|h| h.data.instant.details.air_temperature);
        let symbol = &noon.data.next_6_hours.as_ref()?.summary.symbol_code;
        Some(json!({"date": date, "symbol": symbol, "max": temps().reduce(f64::max), "min": temps().reduce(f64::min)}))
    };
    let days: Vec<_> = days.into_iter().filter_map(day).take(5).collect();
    Some(json!({"now": current, "hours": next, "days": days}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_now_the_next_hours_and_whole_days() {
        let start: DateTime<Utc> = "2026-12-22T15:00:00Z".parse().unwrap();
        let period = |code: &str| json!({"summary": {"symbol_code": code}, "details": {"precipitation_amount": 0.4}});
        // By the hour for 48 hours, then every six; the temperature is the hour in UTC.
        let times = (0..48).chain((51..120).step_by(6)).map(|n| start + TimeDelta::hours(n));
        let hours = times.map(|t| {
            let near = t - start < TimeDelta::hours(48);
            let mut data = json!({"instant": {"details": {"air_temperature": t.hour(), "wind_speed": 3.0}}, "next_6_hours": period(if t.hour() == 11 || t.hour() == 12 { "rain" } else { "cloudy" })});
            if near {
                data["next_1_hours"] = period("fog");
            }
            json!({"time": t, "data": data})
        });
        let mut all: Vec<Hour> = serde_json::from_value(hours.collect()).unwrap();
        // The last entry has no periods.
        all.push(serde_json::from_value(json!({"time": "2026-12-28T00:00:00Z", "data": {"instant": {"details": {"air_temperature": -9, "wind_speed": 1}}}})).unwrap());

        let oslo = chrono::FixedOffset::east_opt(3600).unwrap();
        let s = summary(&all, "2026-12-22T16:40:00Z".parse::<DateTime<Utc>>().unwrap().with_timezone(&oslo)).unwrap();
        assert_eq!((&s["now"]["temp"], &s["now"]["symbol"]), (&json!(16.0), &json!("fog")));
        let temps: Vec<_> = s["hours"].as_array().unwrap().iter().map(|h| h["temp"].as_f64().unwrap()).collect();
        assert_eq!(temps, [19.0, 22.0, 1.0, 4.0, 7.0]);
        let days = s["days"].as_array().unwrap();
        assert_eq!(days[0], json!({"date": "2026-12-23", "symbol": "rain", "max": 23.0, "min": 0.0}));
        assert_eq!((days.len(), &days[3]["symbol"]), (5, &json!("rain")));

        assert!(summary(&all, start - TimeDelta::hours(1)).is_none());
        assert!(summary(&[], start).is_none());
    }

    /// cargo test weather -- --ignored --nocapture   (asks the real services)
    #[test]
    #[ignore]
    fn real_answers() {
        for (long, city) in search("Bodø").unwrap().into_iter().take(1) {
            let (hours, expires) = download(&city).unwrap();
            println!("{long} {city:?}, until {expires}\n{:#}", summary(&hours, Local::now()).unwrap());
        }
        assert!(search("qqqxyzzy").unwrap().is_empty());
    }
}
