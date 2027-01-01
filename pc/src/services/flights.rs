//! Planes in the air within 50 km, from adsb.fi, for plugins/35-fly.
//! The place is in %APPDATA%\ESP-skjerm\fly.json: {"name": "…", "lat": 58.1, "lon": 7.9}. Without the file it is the city of the weather page.

use std::{
    fs,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use serde_json::{Value, json};

use super::{Service, request, weather::City};
use crate::{Hub, config, lang::tr};

const PAGE: &str = "35-fly";

pub struct Flights {
    hub: &'static Hub,
    answer: Value,
    /// When to ask again.
    next: Option<Instant>,
    failed: bool,
}

impl Flights {
    pub fn new(hub: &'static Hub) -> Self {
        Self { hub, answer: Value::Null, next: None, failed: false }
    }
}

impl Service for Flights {
    fn name(&self) -> &'static str {
        "flights"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    /// Asks only while the page is shown: adsb.fi is free and run by volunteers.
    fn poll(&mut self) -> Value {
        if self.hub.status.borrow().active != PAGE {
            (self.answer, self.next) = (Value::Null, None);
        } else if self.next.is_none_or(|next| Instant::now() >= next) {
            self.next = Some(Instant::now() + Duration::from_secs(10));
            let own = fs::read_to_string(config::file("fly.json")).ok().and_then(|text| serde_json::from_str(&text).ok());
            let place = own.unwrap_or_else(|| self.hub.config.borrow().city.clone());
            let answer = download(&place);
            if answer.is_err() && !self.failed {
                self.hub.log(tr("Fly: fikk ikke svar fra adsb.fi", "Flights: no answer from adsb.fi").into());
            }
            self.failed = answer.is_err();
            self.answer = answer.unwrap_or_else(|_| json!({"error": true}));
            self.answer["place"] = json!(place.name);
            // Pages can use the internet, so they get no more than adsb.fi does.
            (self.answer["lat"], self.answer["lon"]) = (json!(rounded(place.lat)), json!(rounded(place.lon)));
        }
        self.answer.clone()
    }
}

/// Two decimals (about 1 km) are enough, and do not tell which house it is.
fn rounded(degrees: f64) -> f64 {
    (degrees * 100.0).round() / 100.0
}

fn download(place: &City) -> Result<Value> {
    // 27 nautical miles = 50 km.
    let url = format!("https://opendata.adsb.fi/api/v2/lat/{}/lon/{}/dist/27", rounded(place.lat), rounded(place.lon));
    summary(&serde_json::from_str(&request(&url).call()?.body_mut().read_to_string()?)?)
}

/// Those in the air, the closest first.
fn summary(all: &Value) -> Result<Value> {
    let plane = |p: &Value| {
        let feet = p["alt_baro"].as_f64()?; // "ground" when it has landed
        let km = p["dst"].as_f64()? * 1.852;
        let name = ["flight", "r", "hex"].iter().filter_map(|k| p[k].as_str()).map(str::trim).find(|n| !n.is_empty())?;
        let kind = p["desc"].as_str().or(p["t"].as_str());
        Some((km, json!({"hex": p["hex"], "name": name, "reg": p["r"], "type": kind, "altitude": feet * 0.3048, "distance": km, "direction": p["dir"], "track": p["track"], "speed": p["gs"].as_f64().map(|knots| knots * 1.852)})))
    };
    let mut planes: Vec<_> = all["aircraft"].as_array().context("no list of aircraft")?.iter().filter_map(plane).collect();
    planes.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(json!({"planes": planes.into_iter().map(|p| p.1).collect::<Vec<_>>()}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closest_first_and_only_in_the_air() {
        let s = summary(&json!({"aircraft": [
            {"hex": "a", "flight": "FAR1    ", "alt_baro": 10000, "dst": 20.0, "dir": 90.0, "track": 180.0, "gs": 10.0, "desc": "BOEING 737-800", "t": "B738"},
            {"hex": "b", "flight": "PARKED", "alt_baro": "ground", "dst": 1.0},
            {"hex": "c", "flight": "        ", "r": "LN-ABC", "alt_baro": 1000, "dst": 10.0, "t": "C172"},
            {"hex": "d", "alt_baro": 1000},
        ]}))
        .unwrap();
        assert_eq!(s["planes"].as_array().unwrap().len(), 2);
        assert_eq!((&s["planes"][0]["reg"], &s["planes"][0]["type"], &s["planes"][0]["track"]), (&json!("LN-ABC"), &json!("C172"), &Value::Null));
        assert_eq!((&s["planes"][1]["name"], &s["planes"][1]["altitude"], &s["planes"][1]["distance"]), (&json!("FAR1"), &json!(3048.0), &json!(37.04)));
        assert_eq!((&s["planes"][1]["hex"], &s["planes"][1]["speed"], &s["planes"][0]["speed"]), (&json!("a"), &json!(18.52), &Value::Null));
        assert_eq!(summary(&json!({"aircraft": []})).unwrap()["planes"], json!([]));
        assert!(summary(&json!({"message": "busy"})).is_err());
        assert_eq!((rounded(59.9127), rounded(-10.7461)), (59.91, -10.75));
    }

    /// cargo test flights -- --ignored --nocapture   (asks the real service)
    #[test]
    #[ignore]
    fn real_answer() {
        println!("{:#}", download(&City::default()).unwrap());
    }
}
