//! The news from Fædrelandsvennen (RSS), for plugins/45-nyheter.

use std::time::Duration;

use anyhow::Result;
use serde_json::{Value, json};

use super::{Service, request};
use crate::{Hub, lang::tr};

/// All sections: the paper no longer has feeds for just one.
const FEED: &str = "https://www.fvn.no/rss";

pub struct News {
    hub: &'static Hub,
    /// As it came; the browser has what is needed to read it.
    rss: Option<String>,
    failed: bool,
}

impl News {
    pub fn new(hub: &'static Hub) -> Self {
        Self { hub, rss: None, failed: false }
    }
}

impl Service for News {
    fn name(&self) -> &'static str {
        "news"
    }

    fn interval(&self) -> Duration {
        Duration::from_secs(if self.failed { 60 } else { 600 })
    }

    /// The last good answer stays when the paper does not answer.
    fn poll(&mut self) -> Value {
        let answer = (|| -> Result<_> { Ok(request(FEED).call()?.body_mut().read_to_string()?) })();
        if answer.is_err() && !self.failed {
            self.hub.log(tr("Nyheter: fikk ikke svar fra fvn.no", "News: no answer from fvn.no").into());
        }
        self.failed = answer.is_err();
        self.rss = answer.ok().or(self.rss.take());
        json!({"rss": self.rss})
    }
}
