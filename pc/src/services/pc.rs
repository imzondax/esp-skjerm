use std::time::Duration;

use serde_json::{Value, json};
use sysinfo::System;

use super::Service;

pub struct Pc(pub System);

impl Service for Pc {
    fn name(&self) -> &'static str {
        "pc"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(1)
    }

    fn poll(&mut self) -> Value {
        self.0.refresh_cpu_usage();
        self.0.refresh_memory();
        json!({
            "cpu": self.0.global_cpu_usage(),
            "ram_used": self.0.used_memory(),
            "ram_total": self.0.total_memory(),
        })
    }
}
