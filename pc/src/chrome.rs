//! Renders the active plugin in headless Chrome and publishes its frames as JPEG.

use std::{
    path::{Path, PathBuf},
    process::Stdio,
    time::{Duration, SystemTime},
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
};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async, tungstenite::Message};

use crate::{HEIGHT, Hub, Input, Phase, WIDTH, gesture::Swipe, plugin_dir, server};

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
        self.ws.send(Message::text(msg.to_string())).await?;
        Ok(self.next_id)
    }

    async fn recv(&mut self) -> Result<Value> {
        loop {
            match self.ws.next().await.context("Chrome ble lukket")?? {
                Message::Text(t) => return Ok(serde_json::from_str(&t)?),
                Message::Close(_) => bail!("Chrome ble lukket"),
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

    async fn show(&mut self, hub: &Hub, index: usize) -> Result<()> {
        hub.status.send_modify(|s| s.active = index);
        let name = hub.status.borrow().plugins[index].clone();
        let url = format!("http://{}/plugins/{name}/", server::ADDR);
        self.send("Page.navigate", json!({"url": url})).await?;
        Ok(())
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
}

pub async fn run(hub: &Hub, mut input: UnboundedReceiver<Input>) -> Result<()> {
    let mut plugins = scan(&plugin_dir())?;
    hub.status.send_modify(|s| s.plugins = plugins.0.clone());

    let (_chrome, mut page) = launch().await?; // _chrome: killed on drop
    page.show(hub, 0).await?;

    let mut swipe = Swipe::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    loop {
        tokio::select! {
            msg = page.recv() => {
                let msg = msg?;
                if msg["method"] == "Page.screencastFrame" {
                    let p = &msg["params"];
                    let jpeg = BASE64_STANDARD.decode(p["data"].as_str().unwrap_or_default())?;
                    hub.frame.send_replace(jpeg.into());
                    page.send("Page.screencastFrameAck", json!({"sessionId": p["sessionId"]})).await?;
                } else if !msg["error"].is_null() {
                    println!("[chrome] {}", msg["error"]);
                }
            }
            Some(event) = input.recv() => {
                let (count, active) = { let s = hub.status.borrow(); (s.plugins.len(), s.active) };
                match event {
                    Input::Go(i) if i < count => page.show(hub, i).await?,
                    Input::Go(_) => {}
                    Input::Touch(phase, x, y) => match swipe.feed(phase, x, y) {
                        Some(step) => {
                            page.mouse(Phase::Up, -10, -10).await?; // off the page, so a swipe never clicks
                            page.show(hub, (active as isize + step).rem_euclid(count as isize) as usize).await?;
                        }
                        None => page.mouse(phase, x, y).await?,
                    },
                }
            }
            _ = tick.tick() => {
                // Keep the last good list while files are being moved around.
                if let Ok(now) = scan(&plugin_dir()) && now != plugins {
                    let active = {
                        let s = hub.status.borrow();
                        now.0.iter().position(|n| *n == s.plugins[s.active]).unwrap_or(0)
                    };
                    hub.status.send_modify(|s| { s.plugins = now.0.clone(); s.active = active; });
                    plugins = now;
                    page.show(hub, active).await?;
                }
            }
        }
    }
}

type Scan = (Vec<String>, Vec<(PathBuf, SystemTime)>);

/// Plugin folders in name order, plus every file's timestamp so any edit is noticed.
fn scan(dir: &Path) -> Result<Scan> {
    let mut names = Vec::new();
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).with_context(|| format!("finner ikke mappen {}", dir.display()))? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        // Names go straight into URLs.
        let safe = name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        if safe && entry.path().join("index.html").is_file() {
            names.push(name);
        }
        stamps(&entry.path(), &mut files)?;
    }
    if names.is_empty() {
        bail!("ingen plugins i {}", dir.display());
    }
    names.sort();
    files.sort();
    Ok((names, files))
}

fn stamps(path: &Path, out: &mut Vec<(PathBuf, SystemTime)>) -> Result<()> {
    if path.is_dir() {
        for entry in std::fs::read_dir(path)? {
            stamps(&entry?.path(), out)?;
        }
    } else {
        out.push((path.to_owned(), path.metadata()?.modified()?));
    }
    Ok(())
}

fn find_browser() -> Result<PathBuf> {
    if let Some(p) = std::env::var_os("CHROME") {
        return Ok(p.into());
    }
    [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        "/usr/bin/chromium",
        "/usr/bin/google-chrome",
    ]
    .iter()
    .map(PathBuf::from)
    .find(|p| p.is_file())
    .context("fant ikke Chrome eller Edge; sett miljøvariabelen CHROME til programfilen")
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
        bail!("Chrome startet ikke. Henger en gammel Chrome igjen fra forrige kjøring?")
    };
    let url = tokio::time::timeout(Duration::from_secs(20), find_url).await.context("Chrome svarte ikke")??;
    // Chrome blocks or fails on a full or closed stderr pipe, so keep draining it.
    tokio::spawn(async move { while let Ok(Some(_)) = log.next_line().await {} });

    let mut page = Page { ws: connect_async(url).await?.0, session: None, next_id: 0 };
    let target = page.call("Target.createTarget", json!({"url": "about:blank"})).await?;
    let attach = json!({"targetId": target["targetId"], "flatten": true});
    let session = page.call("Target.attachToTarget", attach).await?;
    page.session = session["sessionId"].as_str().map(Into::into);

    page.call("Page.enable", json!({})).await?;
    page.call("Network.enable", json!({})).await?;
    page.call("Network.setCacheDisabled", json!({"cacheDisabled": true})).await?;
    let metrics = json!({"width": WIDTH, "height": HEIGHT, "deviceScaleFactor": 1, "mobile": false});
    page.call("Emulation.setDeviceMetricsOverride", metrics).await?;
    // No everyNthFrame: it can skip the only frame a static page ever draws.
    let cast = json!({"format": "jpeg", "quality": 85, "maxWidth": WIDTH, "maxHeight": HEIGHT});
    page.call("Page.startScreencast", cast).await?;
    Ok((child, page))
}
