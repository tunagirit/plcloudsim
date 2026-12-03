//! WebSocket transport for the PLCloudSim protocol.
//!
//! One [`Hub`] (the PLC) is shared by all connections. A scan task advances
//! it every cycle; connection tasks feed it requests. Both take the same
//! lock, so requests are always handled between two scans.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use plcloudsim_protocol::{Hub, SessionId};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;
use tokio_tungstenite::tungstenite::{Message, Utf8Bytes};

/// WebSocket path of protocol version 0.x.
pub const PATH: &str = "/v0";

pub struct Config {
    pub host: IpAddr,
    pub port: u16,
    pub cycle: Duration,
    /// Extra browser origins to accept (exact match, or `*` for any).
    pub allowed_origins: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: IpAddr::V4(Ipv4Addr::LOCALHOST),
            port: 7461,
            cycle: Duration::from_millis(10),
            allowed_origins: Vec::new(),
        }
    }
}

enum Outgoing {
    Text(String),
    Close(String),
}

struct Shared {
    hub: Hub,
    clients: HashMap<SessionId, UnboundedSender<Outgoing>>,
}

impl Shared {
    /// Sends queued notifications to their clients.
    fn flush(&mut self) {
        for (id, message) in self.hub.drain() {
            if let Some(tx) = self.clients.get(&id) {
                let _ = tx.send(Outgoing::Text(message));
            }
        }
    }
}

type State = Arc<Mutex<Shared>>;

fn lock(state: &State) -> MutexGuard<'_, Shared> {
    // A panic while holding the lock is a bug; keep serving anyway.
    state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Browser origins that are always accepted: pages served from this
/// computer and the PLCloud desktop app.
fn is_local_origin(origin: &str) -> bool {
    let Some((scheme, rest)) = origin.split_once("://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    let host = if let Some(v6) = host.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        host.split(':').next().unwrap_or("")
    };
    match scheme {
        "http" | "https" => matches!(host, "localhost" | "127.0.0.1" | "::1" | "tauri.localhost"),
        "tauri" => host == "localhost",
        _ => false,
    }
}

/// Checks the handshake: path and `Origin` (protocol section 8).
pub fn check_handshake(request: &Request, allowed: &[String]) -> Result<(), (StatusCode, String)> {
    if request.uri().path() != PATH {
        return Err((
            StatusCode::NOT_FOUND,
            format!("PLCloudSim listens on {PATH}"),
        ));
    }
    // Clients that are not browsers send no Origin; they can't be tricked
    // into connecting by a web page.
    let Some(origin) = request.headers().get("origin") else {
        return Ok(());
    };
    let origin = origin.to_str().unwrap_or("").trim_end_matches('/');
    if is_local_origin(origin)
        || allowed
            .iter()
            .any(|a| a == "*" || a.eq_ignore_ascii_case(origin))
    {
        return Ok(());
    }
    Err((
        StatusCode::FORBIDDEN,
        format!("origin '{origin}' is not allowed; start plcloudsim with --allow-origin {origin}"),
    ))
}

pub async fn serve(config: Config, hub: Hub) -> Result<(), String> {
    let address = SocketAddr::new(config.host, config.port);
    let listener = TcpListener::bind(address)
        .await
        .map_err(|e| format!("cannot listen on {address}: {e}"))?;
    println!(
        "🔌 PLCloudSim {} listening on ws://{address}{PATH} (protocol {})",
        env!("CARGO_PKG_VERSION"),
        plcloudsim_protocol::PROTOCOL_VERSION
    );
    if !config.host.is_loopback() {
        println!(
            "⚠️  Listening on {} - other computers can connect, and there is no authentication yet.",
            config.host
        );
    }
    println!("   Press Ctrl+C to stop.");

    let state: State = Arc::new(Mutex::new(Shared {
        hub,
        clients: HashMap::new(),
    }));
    tokio::spawn(scan_loop(state.clone(), config.cycle));

    let allowed = Arc::new(config.allowed_origins);
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, peer)) => {
                    let _ = stream.set_nodelay(true);
                    tokio::spawn(connection(state.clone(), stream, peer, allowed.clone()));
                }
                Err(e) => eprintln!("⚠️  accept failed: {e}"),
            },
            _ = tokio::signal::ctrl_c() => {
                println!("\n👋 Stopped");
                return Ok(());
            }
        }
    }
}

/// Runs one scan per cycle with the real elapsed time.
async fn scan_loop(state: State, cycle: Duration) {
    let mut interval = tokio::time::interval(cycle);
    interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last = Instant::now();
    loop {
        interval.tick().await;
        let now = Instant::now();
        let mut shared = lock(&state);
        shared.hub.tick(now - last);
        shared.flush();
        last = now;
    }
}

async fn connection(state: State, stream: TcpStream, peer: SocketAddr, allowed: Arc<Vec<String>>) {
    let callback = |request: &Request, response: Response| -> Result<Response, ErrorResponse> {
        match check_handshake(request, &allowed) {
            Ok(()) => Ok(response),
            Err((status, message)) => {
                eprintln!("🚫 {peer}: {message}");
                let mut error = ErrorResponse::new(Some(message));
                *error.status_mut() = status;
                Err(error)
            }
        }
    };
    let ws = match tokio_tungstenite::accept_hdr_async(stream, callback).await {
        Ok(ws) => ws,
        Err(e) => {
            eprintln!("⚠️  {peer}: handshake failed: {e}");
            return;
        }
    };
    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = unbounded_channel::<Outgoing>();

    let session = {
        let mut shared = lock(&state);
        let id = shared.hub.connect();
        shared.clients.insert(id, tx.clone());
        id
    };
    println!("🟢 {peer} connected");

    // Everything for this client goes through one channel, so responses and
    // notifications keep their order.
    let writer = tokio::spawn(async move {
        while let Some(out) = rx.recv().await {
            let result = match out {
                Outgoing::Text(text) => sink.send(Message::text(text)).await,
                Outgoing::Close(reason) => {
                    let frame = CloseFrame {
                        code: CloseCode::Policy,
                        reason: Utf8Bytes::from(reason),
                    };
                    let _ = sink.send(Message::Close(Some(frame))).await;
                    break;
                }
            };
            if result.is_err() {
                break;
            }
        }
    });

    while let Some(message) = source.next().await {
        let text = match message {
            Ok(Message::Text(text)) => text.to_string(),
            Ok(Message::Binary(bytes)) => match String::from_utf8(bytes.to_vec()) {
                Ok(text) => text,
                Err(_) => continue,
            },
            Ok(Message::Close(_)) | Err(_) => break,
            // Ping/Pong are answered by tungstenite.
            Ok(_) => continue,
        };
        let mut shared = lock(&state);
        let reply = shared.hub.handle(session, &text);
        if let Some(response) = reply.response {
            let _ = tx.send(Outgoing::Text(response));
        }
        shared.flush();
        if reply.close {
            let _ = tx.send(Outgoing::Close("unsupported protocol version".into()));
            break;
        }
    }

    {
        let mut shared = lock(&state);
        shared.hub.disconnect(session);
        shared.clients.remove(&session);
    }
    drop(tx);
    let _ = writer.await;
    println!("⚪ {peer} disconnected");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(path: &str, origin: Option<&str>) -> Request {
        let mut builder = Request::builder().uri(format!("ws://127.0.0.1:7461{path}"));
        if let Some(origin) = origin {
            builder = builder.header("Origin", origin);
        }
        builder.body(()).unwrap()
    }

    #[test]
    fn origins() {
        let none: Vec<String> = Vec::new();
        assert!(check_handshake(&request("/v0", None), &none).is_ok());
        for ok in [
            "http://localhost:5173",
            "http://127.0.0.1",
            "https://localhost",
            "http://[::1]:8080",
            "tauri://localhost",
            "http://tauri.localhost",
        ] {
            assert!(
                check_handshake(&request("/v0", Some(ok)), &none).is_ok(),
                "{ok}"
            );
        }
        for bad in [
            "https://evil.example",
            "http://localhost.evil.example",
            "null",
            "file://",
        ] {
            assert_eq!(
                check_handshake(&request("/v0", Some(bad)), &none)
                    .unwrap_err()
                    .0,
                StatusCode::FORBIDDEN,
                "{bad}"
            );
        }
        let allowed = vec!["https://plcloud.example.com".to_string()];
        assert!(
            check_handshake(
                &request("/v0", Some("https://plcloud.example.com/")),
                &allowed
            )
            .is_ok()
        );
        assert!(check_handshake(&request("/v0", Some("https://x.example")), &["*".into()]).is_ok());
    }

    #[test]
    fn wrong_path_is_rejected() {
        assert_eq!(
            check_handshake(&request("/", None), &[]).unwrap_err().0,
            StatusCode::NOT_FOUND
        );
    }
}
