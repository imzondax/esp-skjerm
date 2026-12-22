//! The day that plugins/10-klokke counts down to.

use std::time::Duration;

use chrono::{Local, TimeZone};
use serde_json::{Value, json};

use super::Service;
use crate::{Hub, holidays};

pub struct Clock(pub &'static Hub);

impl Service for Clock {
    fn name(&self) -> &'static str {
        "clock"
    }

    fn interval(&self) -> Duration {
        Duration::from_millis(500)
    }

    /// null when the user wants no countdown.
    fn poll(&mut self) -> Value {
        let choice = self.0.config.borrow().countdown.clone();
        let Some(day) = holidays::target(&choice, Local::now().naive_local()) else { return Value::Null };
        let start = Local.from_local_datetime(&day.start).earliest().map(|t| t.timestamp_millis());
        json!({ "name": day.name, "greeting": day.greeting, "theme": day.theme, "start": start })
    }
}
