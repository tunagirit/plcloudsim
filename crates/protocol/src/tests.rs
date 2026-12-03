use std::time::Duration;

use serde_json::{Value as Json, json};

use super::*;

const COUNTER: &str = "PROGRAM Main
VAR Start : BOOL; Count : INT; Speed : REAL; Big : LINT; END_VAR
    IF Start THEN Count := Count + 1; END_IF;
    Speed := 12.5;
END_PROGRAM";

struct Client {
    hub: Hub,
    id: SessionId,
    next: u64,
}

impl Client {
    fn new() -> Self {
        let mut hub = Hub::new();
        let id = hub.connect();
        let mut c = Self { hub, id, next: 0 };
        c.ok(
            "session.hello",
            json!({ "protocolVersion": "0.1", "client": "test" }),
        );
        c
    }

    fn call(&mut self, method: &str, params: Json) -> Json {
        self.next += 1;
        let request =
            json!({ "jsonrpc": "2.0", "id": self.next, "method": method, "params": params });
        let reply = self.hub.handle(self.id, &request.to_string());
        let response: Json = serde_json::from_str(&reply.response.expect("response")).unwrap();
        assert_eq!(response["id"], json!(self.next));
        response
    }

    fn ok(&mut self, method: &str, params: Json) -> Json {
        let r = self.call(method, params);
        assert!(r.get("error").is_none(), "{method} failed: {r}");
        r["result"].clone()
    }

    fn err(&mut self, method: &str, params: Json) -> Json {
        let r = self.call(method, params);
        r.get("error")
            .cloned()
            .unwrap_or_else(|| panic!("{method} succeeded: {r}"))
    }

    fn load(&mut self, source: &str) {
        self.ok("program.load", json!({ "format": "st", "source": source }));
    }

    fn scans(&mut self, n: usize) {
        for _ in 0..n {
            self.hub.tick(Duration::from_millis(10));
        }
    }

    fn notifications(&mut self) -> Vec<Json> {
        self.hub
            .drain()
            .into_iter()
            .map(|(_, m)| serde_json::from_str(&m).unwrap())
            .collect()
    }
}

#[test]
fn hello_is_required_and_versions_are_checked() {
    let mut hub = Hub::new();
    let id = hub.connect();
    let reply = hub.handle(id, r#"{"jsonrpc":"2.0","id":1,"method":"plc.getState"}"#);
    assert!(reply.response.unwrap().contains("-32000"));

    let reply = hub.handle(
        id,
        r#"{"jsonrpc":"2.0","id":2,"method":"session.hello","params":{"protocolVersion":"0.2"}}"#,
    );
    assert!(reply.response.unwrap().contains("-32004"));
    assert!(reply.close, "incompatible versions close the connection");

    let mut c = Client::new();
    let hello = c.ok("session.hello", json!({ "protocolVersion": "0.1" }));
    assert_eq!(hello["capabilities"]["programFormats"], json!(["st"]));
}

#[test]
fn malformed_messages() {
    let mut c = Client::new();
    let r = c.hub.handle(c.id, "{ not json");
    assert!(r.response.unwrap().contains("-32700"));
    let r = c.hub.handle(
        c.id,
        r#"[{"jsonrpc":"2.0","id":1,"method":"plc.getState"}]"#,
    );
    assert!(r.response.unwrap().contains("-32600"));
    let r = c.hub.handle(c.id, r#"{"id":1,"method":"plc.getState"}"#);
    assert!(r.response.unwrap().contains("-32600"));
    assert_eq!(c.err("nope", json!({}))["code"], json!(-32601));
    // Notifications get no response, even for errors.
    let r = c.hub.handle(c.id, r#"{"jsonrpc":"2.0","method":"nope"}"#);
    assert!(r.response.is_none());
}

#[test]
fn load_start_read_stop() {
    let mut c = Client::new();
    assert_eq!(c.err("plc.start", json!({}))["code"], json!(-32003));

    let result = c.ok("program.load", json!({ "format": "st", "source": COUNTER }));
    assert_eq!(result, json!({ "state": "STOP", "tags": 4 }));
    // Tags exist with their initial values right after loading.
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Count"] }))["values"]["Count"],
        json!({ "type": "INT", "value": 0 })
    );

    assert_eq!(c.ok("plc.start", json!({}))["state"], json!("RUN"));
    c.ok(
        "tags.write",
        json!({ "values": { "Start": { "type": "BOOL", "value": true } } }),
    );
    c.scans(5);
    let values = c.ok("tags.read", json!({ "names": ["Count", "Speed", "Big"] }))["values"].clone();
    assert_eq!(values["Count"], json!({ "type": "INT", "value": 5 }));
    assert_eq!(values["Speed"], json!({ "type": "REAL", "value": 12.5 }));
    assert_eq!(values["Big"], json!({ "type": "LINT", "value": "0" }));

    let state = c.ok("plc.getState", json!({}));
    assert_eq!(state["scanCount"], json!(5));
    assert_eq!(state["uptimeMs"], json!(50));
    assert_eq!(state["program"], json!("Main"));

    assert_eq!(c.ok("plc.stop", json!({}))["state"], json!("STOP"));
    c.scans(5);
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Count"] }))["values"]["Count"]["value"],
        json!(5)
    );
}

#[test]
fn compile_errors_are_listed() {
    let mut c = Client::new();
    let e = c.err(
        "program.load",
        json!({ "format": "st", "source": "PROGRAM Main\nVAR A : INT; END_VAR\n  B := 1;\nEND_PROGRAM" }),
    );
    assert_eq!(e["code"], json!(-32005));
    assert_eq!(
        e["data"]["diagnostics"],
        json!([{ "line": 3, "column": 3, "message": "unknown variable 'B'" }])
    );
    assert_eq!(
        c.err("program.load", json!({ "format": "il", "source": "" }))["code"],
        json!(-32602)
    );
}

#[test]
fn tag_errors() {
    let mut c = Client::new();
    c.load(COUNTER);
    let e = c.err("tags.read", json!({ "names": ["Count", "Nope", "Gone"] }));
    assert_eq!(e["code"], json!(-32001));
    assert_eq!(e["data"]["names"], json!(["Nope", "Gone"]));

    // Atomic: the valid Start write is not applied either.
    let e = c.err(
        "tags.write",
        json!({ "values": {
            "Start": { "type": "BOOL", "value": true },
            "Count": { "type": "REAL", "value": 1.0 } } }),
    );
    assert_eq!(e["code"], json!(-32002));
    assert_eq!(e["message"], json!("'Count' is INT, not REAL"));
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Start"] }))["values"]["Start"]["value"],
        json!(false)
    );

    let e = c.err(
        "tags.write",
        json!({ "values": { "Count": { "type": "INT", "value": 99999 } } }),
    );
    assert_eq!(e["code"], json!(-32602));
}

#[test]
fn forced_tags_win_over_the_program() {
    let mut c = Client::new();
    c.load(COUNTER);
    c.ok(
        "tags.force",
        json!({ "values": { "Speed": { "type": "REAL", "value": 0.0 } } }),
    );
    c.ok("plc.start", json!({}));
    c.scans(3);
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Speed"] }))["values"]["Speed"]["value"],
        json!(0.0)
    );
    let list = c.ok("tags.list", json!({}))["tags"].clone();
    assert!(
        list.as_array()
            .unwrap()
            .contains(&json!({ "name": "Speed", "type": "REAL", "forced": true }))
    );

    c.ok("tags.unforce", json!({}));
    c.scans(1);
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Speed"] }))["values"]["Speed"]["value"],
        json!(12.5)
    );
}

#[test]
fn monitoring_sends_only_changes_at_the_requested_rate() {
    let mut c = Client::new();
    c.load(COUNTER);
    c.ok("plc.start", json!({}));
    c.notifications();
    let sub = c.ok(
        "monitor.subscribe",
        json!({ "names": ["Count", "Speed"], "intervalMs": 50 }),
    );
    assert_eq!(sub["subscriptionId"], json!("s1"));

    c.scans(1);
    let n = c.notifications();
    assert_eq!(n.len(), 1, "first update has all values");
    assert_eq!(n[0]["method"], json!("monitor.update"));
    assert_eq!(n[0]["params"]["values"]["Speed"]["value"], json!(12.5));

    c.ok(
        "tags.write",
        json!({ "values": { "Start": { "type": "BOOL", "value": true } } }),
    );
    c.scans(10); // 100 ms
    let n = c.notifications();
    assert_eq!(n.len(), 2, "at most one update per 50 ms");
    for update in &n {
        let values = update["params"]["values"].as_object().unwrap();
        assert!(values.contains_key("Count"));
        assert!(
            !values.contains_key("Speed"),
            "unchanged values are not sent"
        );
    }

    c.ok("monitor.unsubscribe", json!({ "subscriptionId": "s1" }));
    c.scans(10);
    assert!(c.notifications().is_empty());
    assert_eq!(
        c.err("monitor.unsubscribe", json!({ "subscriptionId": "s1" }))["code"],
        json!(-32602)
    );
}

#[test]
fn state_changes_are_broadcast_with_faults() {
    let mut c = Client::new();
    let other = c.hub.connect();
    c.hub.handle(
        other,
        r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"protocolVersion":"0.1"}}"#,
    );
    let silent = c.hub.connect(); // never said hello

    c.load("PROGRAM Main VAR A : ARRAY[1..2] OF INT; I : INT := 1; END_VAR A[I] := 0; I := I + 1; END_PROGRAM");
    c.ok("plc.start", json!({}));
    c.scans(3);

    let all = c.hub.drain();
    assert!(all.iter().all(|(s, _)| *s != silent));
    let to_other: Vec<Json> = all
        .iter()
        .filter(|(s, _)| *s == other)
        .map(|(_, m)| serde_json::from_str(m).unwrap())
        .collect();
    assert_eq!(to_other[0]["params"], json!({ "state": "RUN" }));
    assert_eq!(
        to_other[1]["params"],
        json!({ "state": "FAULT", "fault": "array index 3 is out of bounds 1..2" })
    );
    assert_eq!(
        c.ok("plc.getState", json!({}))["fault"],
        json!("array index 3 is out of bounds 1..2")
    );
}

#[test]
fn values_written_in_stop_survive_the_start() {
    let mut c = Client::new();
    c.load(COUNTER);
    c.ok(
        "tags.write",
        json!({ "values": { "Start": { "type": "BOOL", "value": true } } }),
    );
    c.ok("plc.start", json!({}));
    c.scans(2);
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Count"] }))["values"]["Count"]["value"],
        json!(2)
    );

    // A restart without new writes initializes the variables again.
    c.ok("plc.stop", json!({}));
    c.ok("plc.start", json!({}));
    assert_eq!(
        c.ok("tags.read", json!({ "names": ["Start", "Count"] }))["values"],
        json!({ "Start": { "type": "BOOL", "value": false }, "Count": { "type": "INT", "value": 0 } })
    );
}
