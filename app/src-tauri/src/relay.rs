//! The local bridge: a WebSocket server on 127.0.0.1 that hands each text
//! frame to the web app as a `bridge-in` event, and sends what the web app
//! returns (`bridge_send`). It only accepts this computer, and of browsers
//! only the pages of PLCloud.

use std::collections::HashMap;
use std::io::ErrorKind;
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter};
use tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tungstenite::http::StatusCode;
use tungstenite::{Error, Message, WebSocket};

/// The port engineering apps connect to.
pub const PORT: u16 = 7462;
/// The path of the bridge.
pub const PATH: &str = "/bridge";
/// Event to the web app.
pub const EVENT: &str = "bridge-in";

/// What the web app receives: a message, or that a client went away.
#[derive(Clone, Serialize)]
pub struct Incoming {
    pub conn: u64,
    pub origin: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
    pub closed: bool,
}

enum Out {
    Text(String),
    Close,
}

pub struct Relay {
    clients: Mutex<HashMap<u64, Sender<Out>>>,
    next: AtomicU64,
    bound: Result<String, String>,
}

impl Relay {
    pub fn start(app: AppHandle) -> Arc<Relay> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, PORT));
        let bound = match &listener {
            Ok(_) => Ok(format!("ws://127.0.0.1:{PORT}{PATH}")),
            Err(e) => Err(format!("port {PORT}: {e}")),
        };
        let relay = Arc::new(Relay {
            clients: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
            bound,
        });
        if let Ok(listener) = listener {
            let r = relay.clone();
            thread::Builder::new()
                .name("bridge".into())
                .spawn(move || {
                    for stream in listener.incoming().flatten() {
                        let (r, app) = (r.clone(), app.clone());
                        let _ = thread::Builder::new()
                            .name("bridge-client".into())
                            .spawn(move || r.serve(app, stream));
                    }
                })
                .expect("start the bridge thread");
        }
        relay
    }

    pub fn address(&self) -> Result<String, String> {
        self.bound.clone()
    }

    pub fn send(&self, conn: u64, text: String) {
        if let Some(tx) = self
            .clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&conn)
        {
            let _ = tx.send(Out::Text(text));
        }
    }

    pub fn close(&self, conn: u64) {
        if let Some(tx) = self
            .clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&conn)
        {
            let _ = tx.send(Out::Close);
        }
    }

    fn serve(&self, app: AppHandle, stream: TcpStream) {
        let mut origin = String::new();
        let accepted = tungstenite::accept_hdr(stream, |request: &Request, response: Response| {
            if request.uri().path() != PATH {
                return Err(refuse(StatusCode::NOT_FOUND, "not found"));
            }
            let o = request
                .headers()
                .get("origin")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            if !allowed_origin(o) {
                return Err(refuse(StatusCode::FORBIDDEN, "origin not allowed"));
            }
            origin = o.to_string();
            Ok(response)
        });
        let Ok(mut ws) = accepted else { return };
        // Short reads, so that the same thread also sends.
        let _ = ws
            .get_ref()
            .set_read_timeout(Some(Duration::from_millis(15)));
        let _ = ws.get_ref().set_nodelay(true);

        let conn = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = mpsc::channel();
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(conn, tx);
        pump(&app, &mut ws, &rx, conn, &origin);
        self.clients
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&conn);
        let _ = app.emit(
            EVENT,
            Incoming {
                conn,
                origin,
                text: None,
                closed: true,
            },
        );
    }
}

/// Passes messages both ways until the client or the app closes.
fn pump(
    app: &AppHandle,
    ws: &mut WebSocket<TcpStream>,
    rx: &Receiver<Out>,
    conn: u64,
    origin: &str,
) {
    loop {
        match ws.read() {
            Ok(Message::Text(text)) => {
                let _ = app.emit(
                    EVENT,
                    Incoming {
                        conn,
                        origin: origin.to_string(),
                        text: Some(text.to_string()),
                        closed: false,
                    },
                );
            }
            Ok(Message::Close(_)) => return,
            Ok(_) => {}
            Err(Error::Io(e))
                if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
            Err(_) => return,
        }
        loop {
            match rx.try_recv() {
                Ok(Out::Text(text)) => {
                    if ws.send(Message::text(text)).is_err() {
                        return;
                    }
                }
                Ok(Out::Close) => {
                    let _ = ws.close(None);
                    let _ = ws.flush();
                    return;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => return,
            }
        }
    }
}

fn refuse(status: StatusCode, text: &str) -> ErrorResponse {
    let mut r = ErrorResponse::new(Some(text.to_string()));
    *r.status_mut() = status;
    r
}

/// Native clients send no origin; of browser pages only PLCloud's.
pub fn allowed_origin(origin: &str) -> bool {
    if origin.is_empty() || origin == "tauri://localhost" || origin == "https://tunagirit.github.io"
    {
        return true;
    }
    if origin == "http://tauri.localhost" || origin == "https://tauri.localhost" {
        return true;
    }
    let host = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"))
        .unwrap_or("");
    let name = host.rsplit_once(':').map_or(host, |(h, port)| {
        if port.chars().all(|c| c.is_ascii_digit()) {
            h
        } else {
            host
        }
    });
    matches!(name, "localhost" | "127.0.0.1" | "[::1]")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origins() {
        for ok in [
            "",
            "tauri://localhost",
            "http://tauri.localhost",
            "https://tunagirit.github.io",
            "http://localhost:5173",
            "http://127.0.0.1",
        ] {
            assert!(allowed_origin(ok), "{ok}");
        }
        for bad in [
            "https://evil.example",
            "http://localhost.evil.example",
            "https://tunagirit.github.io.evil",
            "null",
        ] {
            assert!(!allowed_origin(bad), "{bad}");
        }
    }
}
