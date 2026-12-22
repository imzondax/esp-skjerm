//! Gives the hidden Chrome the plugin files and the service data. Not reachable from the network.

use std::{
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

use anyhow::Result;
use axum::{
    Json, Router,
    extract::{Path, Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use tokio::net::TcpListener;
use tower_http::services::ServeDir;

use crate::{Hub, pages};

pub const ADDR: &str = "127.0.0.1:8787";

pub async fn serve(listener: TcpListener, hub: &'static Hub) -> Result<()> {
    let app = Router::new()
        .route("/api/{service}", get(api))
        .route("/show", post(show))
        .nest_service("/plugins", ServeDir::new(pages::dir()))
        .layer(middleware::from_fn(local_only))
        .with_state(hub);
    axum::serve(listener, app).await?;
    Ok(())
}

async fn show(State(hub): State<&'static Hub>) {
    hub.show.send_modify(|n| *n += 1);
}

/// Asks a program that is already running to show its window. False if there is none.
pub fn show_running() -> bool {
    let ask = || -> std::io::Result<bool> {
        let mut link = TcpStream::connect_timeout(&ADDR.parse().unwrap(), Duration::from_millis(300))?;
        link.set_read_timeout(Some(Duration::from_secs(1)))?;
        let ask = format!("POST /show HTTP/1.1\r\nHost: {ADDR}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        link.write_all(ask.as_bytes())?;
        let mut answer = [0; 12];
        link.read_exact(&mut answer)?;
        Ok(&answer == b"HTTP/1.1 200")
    };
    ask().unwrap_or(false)
}

/// Stops other websites open in the user's browser from reading the service data.
async fn local_only(req: Request, next: Next) -> Response {
    if allowed(req.headers()) { next.run(req).await } else { StatusCode::FORBIDDEN.into_response() }
}

fn allowed(headers: &HeaderMap) -> bool {
    let host_ok = headers.get(header::HOST).is_some_and(|h| h == ADDR);
    let origin_ok = headers.get(header::ORIGIN).is_none_or(|o| o == format!("http://{ADDR}").as_str());
    host_ok && origin_ok
}

async fn api(State(hub): State<&'static Hub>, Path(service): Path<String>) -> Response {
    match hub.data.lock().unwrap().get(service.as_str()) {
        Some(v) => Json(v.clone()).into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_page_is_allowed() {
        let check = |host: &str, origin: Option<&str>| {
            let mut h = HeaderMap::new();
            h.insert(header::HOST, host.parse().unwrap());
            if let Some(o) = origin {
                h.insert(header::ORIGIN, o.parse().unwrap());
            }
            allowed(&h)
        };
        assert!(check(ADDR, None));
        assert!(check(ADDR, Some("http://127.0.0.1:8787")));
        assert!(!check(ADDR, Some("https://evil.example")));
        assert!(!check("evil.example:8787", None));
    }
}
