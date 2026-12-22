use std::time::Duration;

use serde_json::{Value, json};
use sysinfo::System;

use super::{Service, sensors::{Gpu, cpu_temperature}};

pub struct Pc(pub System, pub Gpu);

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
        let (gpu, gpu_temp) = self.1.read();
        json!({
            "cpu": self.0.global_cpu_usage(),
            "cpu_temp": cpu_temperature(),
            "gpu": gpu,
            "gpu_temp": gpu_temp,
            "ram_used": self.0.used_memory(),
            "ram_total": self.0.total_memory(),
        })
    }
}
