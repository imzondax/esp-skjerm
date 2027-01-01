//! Data for the plugins. Each service runs on its own thread; pages read it from /api/<name>.
//! To add one: create a file here that implements `Service`, and list it in `all()`.

mod apps;
mod clock;
mod flights;
mod media;
mod news;
mod pc;
mod plex;
mod sensors;
pub mod sim;
mod sports;
pub mod weather;

use std::{thread, time::Duration};

use serde_json::Value;
use ureq::{RequestBuilder, tls::{RootCerts, TlsConfig, TlsProvider}, typestate::WithoutBody};

use crate::Hub;

pub trait Service: Send {
    fn name(&self) -> &'static str;
    fn interval(&self) -> Duration;
    fn poll(&mut self) -> Value;
}

fn all(hub: &'static Hub) -> Vec<Box<dyn Service>> {
    vec![Box::new(apps::Apps), Box::new(clock::Clock(hub)), Box::new(flights::Flights::new(hub)), Box::new(media::Media::default()), Box::new(news::News::new(hub)), Box::new(plex::Plex::default()), Box::new(sim::Sim::new()), Box::new(sports::Sports::new(hub)), Box::new(weather::Weather::new(hub)), Box::new(pc::Pc(sysinfo::System::new().expect("systeminfo"), sensors::Gpu::new()))]
}

/// For https, with the certificates of Windows.
fn request(url: &str) -> RequestBuilder<WithoutBody> {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::get(url).config().tls_config(tls).timeout_global(Some(Duration::from_secs(15))).build()
}

pub fn start(hub: &'static Hub) {
    for mut service in all(hub) {
        thread::spawn(move || {
            loop {
                let value = service.poll();
                hub.data.lock().unwrap().insert(service.name(), value);
                thread::sleep(service.interval());
            }
        });
    }
}
