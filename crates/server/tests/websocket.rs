//! Starts the real `plcloudsim` binary and talks to it over WebSocket.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, connect_async};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

struct Server {
    child: Child,
    port: u16,
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn start_server(extra: &[&str]) -> Server {
    // Ask the OS for a free port.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let mut child = Command::new(env!("CARGO_BIN_EXE_plcloudsim"))
        .args(["serve", "--port", &port.to_string()])
        .args(extra)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("start plcloudsim");
    let stdout = child.stdout.take().unwrap();
    let mut lines = BufReader::new(stdout).lines();
    loop {
        let line = lines.next().expect("server exited").unwrap();
        if line.contains("listening on") {
            break;
        }
    }
    // Keep draining stdout so the server never blocks on a full pipe.
    std::thread::spawn(move || for _ in lines {});
    Server { child, port }
}

async fn connect(server: &Server) -> Ws {
    let (ws, _) = connect_async(format!("ws://127.0.0.1:{}/v0", server.port))
        .await
        .expect("connect");
    ws
}

async fn recv(ws: &mut Ws) -> Value {
    loop {
        let message = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("timed out waiting for a message")
            .expect("connection closed")
            .expect("websocket error");
        if let Message::Text(text) = message {
            return serde_json::from_str(&text).unwrap();
        }
    }
}

/// Sends a request and returns its response, skipping notifications.
async fn call(ws: &mut Ws, id: u64, method: &str, params: Value) -> Value {
    let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
    ws.send(Message::text(request.to_string())).await.unwrap();
    loop {
        let message = recv(ws).await;
        if message["id"] == json!(id) {
            return message;
        }
    }
}

const PROGRAM: &str = "PROGRAM Main
VAR Start : BOOL; Count : DINT; END_VAR
    IF Start THEN Count := Count + 1; END_IF;
END_PROGRAM";

#[tokio::test]
async fn full_session_over_websocket() {
    let server = start_server(&[]);
    let mut ws = connect(&server).await;

    let hello = call(
        &mut ws,
        1,
        "session.hello",
        json!({ "protocolVersion": "0.1" }),
    )
    .await;
    assert_eq!(hello["result"]["protocolVersion"], json!("0.1"));

    let load = call(
        &mut ws,
        2,
        "program.load",
        json!({ "format": "st", "source": PROGRAM }),
    )
    .await;
    assert_eq!(load["result"], json!({ "state": "STOP", "tags": 2 }));

    let sub = call(
        &mut ws,
        3,
        "monitor.subscribe",
        json!({ "names": ["Count"], "intervalMs": 20 }),
    )
    .await;
    assert_eq!(sub["result"]["subscriptionId"], json!("s1"));

    call(
        &mut ws,
        4,
        "tags.write",
        json!({ "values": { "Start": { "type": "BOOL", "value": true } } }),
    )
    .await;
    let start = call(&mut ws, 5, "plc.start", json!({})).await;
    assert_eq!(start["result"]["state"], json!("RUN"));

    // The PLC scans on its own: wait for monitor updates with a rising count.
    let mut seen_state_change = false;
    let mut last_count = 0;
    while last_count < 5 {
        let n = recv(&mut ws).await;
        match n["method"].as_str() {
            Some("plc.stateChanged") => seen_state_change = true,
            Some("monitor.update") => {
                if let Some(v) = n["params"]["values"]["Count"]["value"].as_i64() {
                    assert!(v >= last_count);
                    last_count = v;
                }
            }
            _ => {}
        }
    }
    assert!(seen_state_change);

    let state = call(&mut ws, 6, "plc.getState", json!({})).await;
    assert!(state["result"]["scanCount"].as_u64().unwrap() >= 5);
}

#[tokio::test]
async fn two_clients_share_one_plc() {
    let server = start_server(&[]);
    let mut a = connect(&server).await;
    let mut b = connect(&server).await;
    call(
        &mut a,
        1,
        "session.hello",
        json!({ "protocolVersion": "0.1" }),
    )
    .await;
    call(
        &mut b,
        1,
        "session.hello",
        json!({ "protocolVersion": "0.1" }),
    )
    .await;

    call(
        &mut a,
        2,
        "program.load",
        json!({ "format": "st", "source": PROGRAM }),
    )
    .await;
    call(&mut a, 3, "plc.start", json!({})).await;
    // B learns about the state change from A.
    let n = recv(&mut b).await;
    assert_eq!(n["method"], json!("plc.stateChanged"));
    assert_eq!(n["params"]["state"], json!("RUN"));
}

#[tokio::test]
async fn foreign_origins_are_rejected() {
    let server = start_server(&[]);
    let url = format!("ws://127.0.0.1:{}/v0", server.port);

    let mut request = url.clone().into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", "https://evil.example".parse().unwrap());
    assert!(connect_async(request).await.is_err());

    let mut request = url.into_client_request().unwrap();
    request
        .headers_mut()
        .insert("Origin", "http://localhost:5173".parse().unwrap());
    assert!(connect_async(request).await.is_ok());
}

#[tokio::test]
async fn allow_origin_flag_and_preloaded_program() {
    let dir = std::env::temp_dir().join(format!("plcloudsim-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("main.st");
    std::fs::write(&path, PROGRAM).unwrap();

    let server = start_server(&[
        "--allow-origin",
        "https://plcloud.example.com",
        "--start",
        path.to_str().unwrap(),
    ]);
    let mut request = format!("ws://127.0.0.1:{}/v0", server.port)
        .into_client_request()
        .unwrap();
    request
        .headers_mut()
        .insert("Origin", "https://plcloud.example.com".parse().unwrap());
    let (mut ws, _) = connect_async(request).await.expect("allowed origin");

    call(
        &mut ws,
        1,
        "session.hello",
        json!({ "protocolVersion": "0.1" }),
    )
    .await;
    let state = call(&mut ws, 2, "plc.getState", json!({})).await;
    assert_eq!(state["result"]["state"], json!("RUN"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn incompatible_version_closes_the_connection() {
    let server = start_server(&[]);
    let mut ws = connect(&server).await;
    let reply = call(
        &mut ws,
        1,
        "session.hello",
        json!({ "protocolVersion": "9.0" }),
    )
    .await;
    assert_eq!(reply["error"]["code"], json!(-32004));
    let next = tokio::time::timeout(Duration::from_secs(5), ws.next())
        .await
        .unwrap();
    assert!(matches!(
        next,
        Some(Ok(Message::Close(_))) | None | Some(Err(_))
    ));
}
