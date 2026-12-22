//! Data for the plugins. Each service runs on its own thread; pages read it from /api/<name>.
//! To add one: create a file here that implements `Service`, and list it in `all()`.

mod pc;

use std::{thread, time::Duration};

use serde_json::Value;

use crate::Hub;

pub trait Service: Send {
    fn name(&self) -> &'static str;
    fn interval(&self) -> Duration;
    fn poll(&mut self) -> Value;
}

fn all() -> Vec<Box<dyn Service>> {
    vec![Box::new(pc::Pc(sysinfo::System::new().expect("systeminfo")))]
}

pub fn start(hub: &'static Hub) {
    for mut service in all() {
        thread::spawn(move || {
            loop {
                let value = service.poll();
                hub.data.lock().unwrap().insert(service.name(), value);
                thread::sleep(service.interval());
            }
        });
    }
}
