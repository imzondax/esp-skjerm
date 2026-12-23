//! Renders the active plugin in headless Chrome and publishes its frames.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, bail};
use base64::{Engine, prelude::BASE64_STANDARD};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, BufReader},
    net::TcpStream,
    process::{Child, Command},
    sync::mpsc::UnboundedReceiver,
    time::MissedTickBehavior,
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use windows::{
    Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    core::{HSTRING, w},
};

use crate::{
    HEIGHT, Hub, Input, Phase, WIDTH,
    actions::{Action, Binding, Guard},
    gesture::{Meaning, Touch},
    keys::Keyboard,
    patch::{Frame, Shot},
    pages::{self, Zone, Zones},
    server,
    lang::{self, tr, trf},
};

struct Page {
    ws: WebSocketStream<MaybeTlsStream<TcpStream>>,
    session: Option<String>,
    next_id: u64,
}

impl Page {
    async fn send(&mut self, method: &str, params: Value) -> Result<u64> {
        self.next_id += 1;
        let mut msg = json!({"id": self.next_id, "method": method, "params": params});
        if let Some(s) = &self.session {
            msg["sessionId"] = json!(s);
        }
        self.ws.send(Message::text(msg.to_string())).await.context(tr("Chrome ble lukket", "Chrome was closed"))?;
        Ok(self.next_id)
    }

    async fn recv(&mut self) -> Result<Value> {
        loop {
            match self.ws.next().await.and_then(Result::ok).context(tr("Chrome ble lukket", "Chrome was closed"))? {
                Message::Text(t) => return Ok(serde_json::from_str(&t)?),
                Message::Close(_) => bail!(tr("Chrome ble lukket", "Chrome was closed")),
                _ => {}
            }
        }
    }

    /// Only for setup: messages that arrive before the reply are dropped.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params).await?;
        loop {
            let mut msg = self.recv().await?;
            if msg["id"] == id {
                if !msg["error"].is_null() {
                    bail!("{method}: {}", msg["error"]);
                }
                return Ok(msg["result"].take());
            }
        }
    }

    async fn show(&mut self, hub: &Hub, id: &str, dir: i32) -> Result<Turning> {
        hub.status.send_modify(|s| {
            s.active = id.to_owned();
            s.zones.clear(); // zones.js in the new page reports its own
        });
        let lang = if lang::english() { "en" } else { "no" };
        let url = format!("http://{}/plugins/{id}/?lang={lang}", server::ADDR); // read by zones.js
        self.send("Page.navigate", json!({"url": url})).await?;
        Ok(Turning { dir, image: None, zones: None, until: Instant::now() + Duration::from_secs(2) })
    }

    async fn mouse(&mut self, phase: Phase, x: i32, y: i32) -> Result<()> {
        let (kind, buttons) = match phase {
            Phase::Down => ("mousePressed", 1),
            Phase::Move => ("mouseMoved", 1),
            Phase::Up => ("mouseReleased", 0),
        };
        let params = json!({"type": kind, "x": x, "y": y, "button": "left", "buttons": buttons, "clickCount": 1});
        self.send("Input.dispatchMouseEvent", params).await?;
        Ok(())
    }

    /// Lets zones.js light or clear a data-toggle button, but only for a tap that counted.
    async fn fired(&mut self, zone: &Zone, counted: bool) -> Result<()> {
        if counted {
            self.send("Runtime.evaluate", json!({"expression": format!("espFired({})", json!(zone.btn))})).await?;
        }
        Ok(())
    }
}

/// The old page stays on the screen until the new one is complete, so nobody sees it load.
struct Turning {
    dir: i32,
    image: Option<Frame>,
    /// The new page's buttons; they appear together with the page.
    zones: Option<Vec<Zone>>,
    until: Instant,
}

/// Chrome is asked for a sign of life every second. After so many without an answer it is started again.
const QUIET: u32 = 15;

/// How long the slide takes on the ESP32, roughly. Taps in that time could hit a button that isn't there yet.
const SLIDE: Duration = Duration::from_millis(500);

pub async fn run(hub: &Hub, input: &mut UnboundedReceiver<Input>, keyboard: &Keyboard) -> Result<()> {
    let mut scan = pages::scan(&pages::dir())?;
    let mut english = lang::english();
    let publish = |found: &[String]| {
        hub.status.send_modify(|s| s.found = found.to_vec());
        hub.config.send_if_modified(|c| pages::merge(&mut c.pages, found));
    };
    let first = || {
        let (config, status) = (hub.config.borrow(), hub.status.borrow());
        let mut shown = config.pages.iter().filter(|p| status.found.contains(&p.id));
        shown.clone().find(|p| p.enabled).or(shown.next()).map(|p| p.id.clone()).unwrap_or_default()
    };
    publish(&scan.0);

    let started = tokio::time::timeout(Duration::from_secs(60), launch()).await;
    let (_chrome, mut page) = started.context(tr("Chrome svarte ikke", "Chrome did not answer"))??; // _chrome: killed on drop
    // After a restart: ignore taps from the time without a picture, and go on with the same page.
    while input.try_recv().is_ok() {}
    let active = hub.status.borrow().active.clone();
    let mut turning = Some(page.show(hub, &if scan.0.contains(&active) { active } else { first() }, 0).await?);
    // Number of page changes, and which way the last one went.
    let mut turn = hub.frame.borrow().as_ref().map_or((0, 0), |shot| (shot.turn, shot.dir));
    hub.status.send_modify(|s| s.error = None);
    let mut settled = Instant::now();

    let mut touch = Touch::default();
    let mut guard = Guard::default();
    // One web page for each tap, so a plugin cannot open anything by itself.
    let mut tapped: Option<Instant> = None;
    let restart_wait = || hub.status.send_modify(|s| s.shown_at = Some(Instant::now()));
    restart_wait();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(MissedTickBehavior::Delay); // not one for every second the PC was asleep
    let mut quiet = 0;
    loop {
        let mut go = None;
        tokio::select! {
            msg = page.recv() => {
                let msg = msg?;
                quiet = 0;
                let p = &msg["params"];
                if msg["method"] == "Page.screencastFrame" {
                    page.send("Page.screencastFrameAck", json!({"sessionId": p["sessionId"]})).await?;
                    let png = BASE64_STANDARD.decode(p["data"].as_str().unwrap_or_default())?;
                    let image: Frame = image::load_from_memory(&png)?.to_rgb8().into();
                    match &mut turning {
                        Some(t) => t.image = Some(image),
                        None => _ = hub.frame.send_replace(Some(Shot { image, turn: turn.0, dir: turn.1 })),
                    }
                } else if msg["method"] == "Runtime.bindingCalled" && p["name"] == "espOpen" {
                    let url = p["payload"].as_str().unwrap_or_default();
                    if tapped.take().is_some_and(|t| t.elapsed() < Duration::from_secs(1)) && web_address(url) {
                        hub.log(trf!("Åpner {url}", "Opening {url}"));
                        open(url);
                    }
                } else if msg["method"] == "Runtime.bindingCalled" {
                    // A late report from the previous page is ignored.
                    let active = hub.status.borrow().active.clone();
                    match serde_json::from_str::<Zones>(p["payload"].as_str().unwrap_or_default()) {
                        Ok(report) if report.page == active => {
                            if let Some(t) = &mut turning {
                                if t.zones.replace(report.zones).is_none() {
                                    t.image = None; // may still be the old page
                                    t.until = Instant::now() + Duration::from_millis(200);
                                }
                            } else {
                                hub.status.send_modify(|s| s.zones = report.zones);
                            }
                        }
                        Ok(_) => {}
                        Err(e) => hub.log(trf!("Feil i knappene på {active}: {e}", "Error in the buttons on {active}: {e}")),
                    }
                } else if !msg["error"].is_null() {
                    hub.log(format!("Chrome: {}", msg["error"]));
                }
            }
            // Without a picture there is nothing to show yet; the next one ends the wait.
            _ = tokio::time::sleep_until(turning.as_ref().map_or_else(Instant::now, |t| t.until).into()),
                if turning.as_ref().is_some_and(|t| t.image.is_some()) =>
            {
                if let Some(Turning { dir, image: Some(image), zones, .. }) = turning.take() {
                    hub.status.send_modify(|s| s.zones = zones.unwrap_or_default());
                    if dir != 0 {
                        turn = (turn.0 + 1, dir);
                    }
                    hub.frame.send_replace(Some(Shot { image, turn: turn.0, dir: turn.1 }));
                    settled = Instant::now() + if dir == 0 { Duration::ZERO } else { SLIDE };
                }
            }
            Some(event) = input.recv() => {
                restart_wait(); // never change page under someone's finger
                match event {
                    Input::Show(id) => {
                        let config = hub.config.borrow();
                        let at = |id: &str| config.pages.iter().position(|p| p.id == id);
                        let dir = at(&id).cmp(&at(&hub.status.borrow().active)) as i32;
                        go = Some((id, dir));
                    }
                    Input::Step(dir) => go = neighbour(hub, dir),
                    Input::Touch(phase, x, y) => {
                        let pinned = hub.status.borrow().pinned;
                        let mut zone = None;
                        if phase == Phase::Down {
                            let still = turning.is_none() && Instant::now() >= settled;
                            zone = pages::hit(&hub.status.borrow().zones, x, y).filter(|_| still).cloned();
                            let name = zone.as_ref().map_or(String::new(), |z| format!(" {}", z.btn));
                            hub.status.send_modify(|s| s.last_touch = format!("{x}, {y}{name}"));
                        }
                        // A locked page has no swipes to wait for, so its buttons react at once.
                        // The page must see the finger on the button too, or it does not light up.
                        let (px, py) = zone.as_ref().map_or((x, y), |z| z.nearest(x, y));
                        let at_once = pinned && zone.as_ref().is_some_and(|z| binding(hub, z).hold_ms == 0);
                        match touch.feed(phase, x, y, zone, at_once) {
                            Meaning::Swipe(dir) => {
                                page.mouse(Phase::Up, -10, -10).await?; // off the page, so a swipe never clicks
                                if !pinned {
                                    go = neighbour(hub, dir);
                                }
                            }
                            Meaning::Press(zone, down) => {
                                let (x, y) = zone.nearest(x, y);
                                page.mouse(phase, x, y).await?;
                                page.fired(&zone, fire(hub, &mut guard, keyboard, &zone, down)).await?;
                            }
                            Meaning::Nothing => {
                                tapped = (phase == Phase::Up).then(Instant::now);
                                page.mouse(phase, px, py).await?;
                            }
                        }
                    }
                }
            }
            _ = tick.tick() => {
                quiet += 1;
                if quiet > QUIET {
                    bail!(tr("Chrome svarte ikke", "Chrome did not answer"));
                }
                page.send("Browser.getVersion", json!({})).await?;
                // Keep the last good list while files are being moved around.
                if let Ok(now) = pages::scan(&pages::dir()) && now != scan {
                    scan = now;
                    publish(&scan.0);
                    let active = hub.status.borrow().active.clone();
                    go = Some(if scan.0.contains(&active) { (active, 0) } else { (first(), 1) });
                } else if english != lang::english() {
                    english = !english;
                    go = Some((hub.status.borrow().active.clone(), 0));
                } else {
                    let (config, status) = (hub.config.borrow(), hub.status.borrow());
                    let seconds = config.pages.iter().find(|p| p.id == status.active).map_or(15, |p| p.seconds);
                    let waited = status.shown_at.is_some_and(|t| t.elapsed() >= Duration::from_secs(seconds.into()));
                    if config.playing && !status.pinned && waited {
                        go = pages::step(&config.pages, &status.found, &status.active, 1).map(|id| (id, 1));
                    }
                }
                // The window saves its own copy of the settings, and can overwrite a page that was just added.
                hub.config.send_if_modified(|c| pages::merge(&mut c.pages, &scan.0));
            }
        }
        if let Some((id, dir)) = go {
            touch.cancel();
            tapped = None;
            restart_wait();
            tick.reset(); // so the change comes on time and not up to a second late
            turning = Some(page.show(hub, &id, dir).await?);
        }
    }
}

fn neighbour(hub: &Hub, dir: isize) -> Option<(String, i32)> {
    let (config, status) = (hub.config.borrow(), hub.status.borrow());
    Some((pages::step(&config.pages, &status.found, &status.active, dir)?, dir as i32))
}

fn binding(hub: &Hub, zone: &Zone) -> Binding {
    let (config, status) = (hub.config.borrow(), hub.status.borrow());
    config.pages.iter().find(|p| p.id == status.active).map(|p| pages::binding(p, zone)).unwrap_or_default()
}

/// Returns whether the tap counted.
fn fire(hub: &Hub, guard: &mut Guard, keyboard: &Keyboard, zone: &Zone, down: Instant) -> bool {
    let page = hub.status.borrow().active.clone();
    let binding = binding(hub, zone);
    let (counted, result) = match guard.check(&page, &zone.btn, &binding, down, Instant::now()) {
        Err(why) => (false, trf!("ignorert, {why}", "ignored, {why}")),
        Ok(()) if binding.action == Action::None => (true, tr("ingen handling valgt", "no action chosen").into()),
        Ok(()) => match keyboard.run(&binding.action) {
            Ok(()) => (true, format!("{:?}", binding.action)),
            Err(e) => (false, trf!("feilet: {e}", "failed: {e}")),
        },
    };
    hub.log(format!("{page} / {}: {result}", zone.btn));
    counted
}

/// Windows starts programs and files from the same call, so nothing but plain web addresses gets there.
fn web_address(url: &str) -> bool {
    (url.starts_with("https://") || url.starts_with("http://")) && url.bytes().all(|b| b.is_ascii_graphic() && b != b'"')
}

/// In the user's own browser. On a thread, because it can take a while to start.
fn open(url: &str) {
    let url = HSTRING::from(url);
    std::thread::spawn(move || {
        unsafe { ShellExecuteW(None, w!("open"), &url, None, None, SW_SHOWNORMAL) };
    });
}

fn find_browser() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("CHROME") {
        return Ok(p.into());
    }
    [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
    .context(tr("fant ikke Chrome eller Edge; sett miljøvariabelen CHROME til programfilen", "did not find Chrome or Edge; set the environment variable CHROME to the program file"))
}

/// If we were killed, our Chrome is still running and holds the profile, so a new one can't start.
async fn close_leftover(profile: &Path) -> Result<()> {
    let file = std::fs::read_to_string(profile.join("DevToolsActivePort"))?;
    let (port, path) = file.trim().split_once('\n').context("DevToolsActivePort")?;
    // The path holds a random id, so this can only reach our own Chrome.
    let (ws, _) = connect_async(format!("ws://127.0.0.1:{}{}", port.trim(), path.trim())).await?;
    let mut old = Page { ws, session: None, next_id: 0 };
    old.send("Browser.close", json!({})).await?;
    while old.recv().await.is_ok() {}
    tokio::time::sleep(Duration::from_secs(1)).await; // it releases the profile just after the socket closes
    Ok(())
}

async fn launch() -> Result<(Child, Page)> {
    let profile = std::env::temp_dir().join("esp-skjerm-chrome");
    // Fails when there is nothing to close, which is the normal case.
    let _ = tokio::time::timeout(Duration::from_secs(5), close_leftover(&profile)).await;

    let mut child = Command::new(find_browser()?)
        .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--hide-scrollbars"])
        // Things our pages do not use, which cost time at the start and 50 MB on the disk.
        .args(["--disable-extensions", "--disable-component-update", "--disable-background-networking", "--disable-sync", "--disable-default-apps"])
        .arg("--disable-features=OptimizationHints,OptimizationGuideModelDownloading,Translate,MediaRouter")
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg("about:blank")
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;

    let mut log = BufReader::new(child.stderr.take().context("stderr")?).lines();
    let find_url = async {
        while let Some(line) = log.next_line().await? {
            if let Some(url) = line.strip_prefix("DevTools listening on ") {
                return Ok(url.trim().to_owned());
            }
        }
        bail!(tr("Chrome startet ikke. Henger en gammel Chrome igjen fra forrige kjøring?", "Chrome did not start. Is an old Chrome left over from last time?"))
    };
    let url = tokio::time::timeout(Duration::from_secs(20), find_url).await.context(tr("Chrome svarte ikke", "Chrome did not answer"))??;
    // Chrome blocks or fails on a full or closed stderr pipe, so keep draining it.
    tokio::spawn(async move { while let Ok(Some(_)) = log.next_line().await {} });

    let mut page = Page { ws: connect_async(url).await?.0, session: None, next_id: 0 };
    let target = page.call("Target.createTarget", json!({"url": "about:blank"})).await?;
    let attach = json!({"targetId": target["targetId"], "flatten": true});
    let session = page.call("Target.attachToTarget", attach).await?;
    page.session = session["sessionId"].as_str().map(Into::into);

    page.call("Page.enable", json!({})).await?;
    page.call("Runtime.enable", json!({})).await?;
    for name in ["espZones", "espOpen"] {
        page.call("Runtime.addBinding", json!({"name": name})).await?;
    }
    page.call("Page.addScriptToEvaluateOnNewDocument", json!({"source": include_str!("zones.js")})).await?;
    page.call("Network.enable", json!({})).await?;
    page.call("Network.setCacheDisabled", json!({"cacheDisabled": true})).await?;
    let metrics = json!({"width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false});
    page.call("Emulation.setDeviceMetricsOverride", metrics).await?;
    // No everyNthFrame: it can skip the only frame a static page ever draws.
    let cast = json!({"format": "png", "maxWidth": WIDTH, "maxHeight": HEIGHT});
    page.call("Page.startScreencast", cast).await?;
    Ok((child, page))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_web_addresses_are_opened() {
        assert!(web_address("https://www.fvn.no/nyheter/i/8PBLMW/s%C3%B8k?a=1&b=2"));
        for bad in ["", "calc.exe", "file:///C:/Windows/notepad.exe", "ms-settings:", "https://a.no/\" --flag", "https://a.no/ b", "https://a.no/\n", " https://a.no"] {
            assert!(!web_address(bad), "{bad}");
        }
    }
}
