//! # plcloudsim-protocol
//!
//! Transport-independent implementation of the
//! [PLCloudSim protocol](../../docs/protocol.md) (JSON-RPC 2.0).
//!
//! A [`Hub`] owns one virtual PLC and any number of client sessions. The
//! transport (WebSocket server, WebAssembly bindings, tests) only moves
//! strings around:
//!
//! ```
//! use std::time::Duration;
//! use plcloudsim_protocol::Hub;
//!
//! let mut hub = Hub::new();
//! let client = hub.connect();
//! let reply = hub.handle(client, r#"{"jsonrpc":"2.0","id":1,"method":"session.hello","params":{"protocolVersion":"0.1"}}"#);
//! assert!(reply.response.unwrap().contains("PLCloudSim"));
//!
//! hub.tick(Duration::from_millis(10)); // runs one scan if the PLC is in RUN
//! for (session, message) in hub.drain() {
//!     // send `message` to `session`
//! }
//! ```

pub mod json;

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use plcloudsim_compiler::StProgram;
use plcloudsim_core::{Plc, PlcState, Value};
use serde_json::{Map, Value as Json, json};

/// Protocol version implemented by this crate.
pub const PROTOCOL_VERSION: &str = "0.1";

/// Default and minimum `intervalMs` of `monitor.subscribe`.
pub const DEFAULT_INTERVAL_MS: u64 = 100;
pub const MIN_INTERVAL_MS: u64 = 10;

/// Error codes (protocol section 7).
pub mod code {
    pub const PARSE_ERROR: i64 = -32700;
    pub const INVALID_REQUEST: i64 = -32600;
    pub const METHOD_NOT_FOUND: i64 = -32601;
    pub const INVALID_PARAMS: i64 = -32602;
    pub const NOT_INITIALIZED: i64 = -32000;
    pub const UNKNOWN_TAG: i64 = -32001;
    pub const TYPE_MISMATCH: i64 = -32002;
    pub const INVALID_STATE: i64 = -32003;
    pub const UNSUPPORTED_VERSION: i64 = -32004;
    pub const PROGRAM_ERROR: i64 = -32005;
}

/// Identifies one connected client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SessionId(u64);

/// Result of handling one incoming message.
#[derive(Debug, Default)]
pub struct Reply {
    /// The JSON-RPC response; `None` for notifications.
    pub response: Option<String>,
    /// The transport should close the connection after sending the response.
    pub close: bool,
}

#[derive(Debug)]
struct RpcError {
    code: i64,
    message: String,
    data: Option<Json>,
}

impl RpcError {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    fn with_data(mut self, data: Json) -> Self {
        self.data = Some(data);
        self
    }

    fn params(message: impl Into<String>) -> Self {
        Self::new(code::INVALID_PARAMS, message)
    }
}

type RpcResult = Result<Json, RpcError>;

struct Subscription {
    id: String,
    /// `None`: all tags.
    names: Option<Vec<String>>,
    interval_ms: u64,
    last_sent_ms: Option<u64>,
    last: HashMap<String, Value>,
}

#[derive(Default)]
struct Session {
    initialized: bool,
    subscriptions: Vec<Subscription>,
    next_subscription: u64,
}

/// One virtual PLC shared by all connected clients.
pub struct Hub {
    plc: Plc,
    program_loaded: bool,
    program_name: Option<String>,
    forces: BTreeMap<String, Value>,
    /// Values written while not in RUN; applied again after the startup
    /// routine, which would otherwise reset them to their initial values.
    pending: BTreeMap<String, Value>,
    sessions: BTreeMap<SessionId, Session>,
    next_session: u64,
    /// Host time, advanced by [`Hub::tick`]; drives monitoring intervals.
    clock: Duration,
    last_state: PlcState,
    outbox: Vec<(SessionId, String)>,
}

impl Default for Hub {
    fn default() -> Self {
        Self::new()
    }
}

fn notification(method: &str, params: Json) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}

fn state_name(state: PlcState) -> &'static str {
    match state {
        PlcState::Stop => "STOP",
        PlcState::Run => "RUN",
        PlcState::Fault => "FAULT",
    }
}

fn millis(d: Duration) -> u64 {
    u64::try_from(d.as_millis()).unwrap_or(u64::MAX)
}

/// `MAJOR.MINOR`; while MAJOR is 0 the minor version must match too.
fn compatible(client: &str) -> bool {
    let parse = |v: &str| -> Option<(u64, u64)> {
        let (major, minor) = v.trim().split_once('.')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    };
    match (parse(client), parse(PROTOCOL_VERSION)) {
        (Some((a, b)), Some((c, d))) => a == c && (a != 0 || b == d),
        _ => false,
    }
}

fn string_list(params: &Json, key: &str) -> Result<Option<Vec<String>>, RpcError> {
    match params.get(key) {
        None | Some(Json::Null) => Ok(None),
        Some(Json::Array(items)) => items
            .iter()
            .map(|v| {
                v.as_str()
                    .map(str::to_string)
                    .ok_or_else(|| RpcError::params(format!("'{key}' must be a list of strings")))
            })
            .collect::<Result<_, _>>()
            .map(Some),
        Some(_) => Err(RpcError::params(format!(
            "'{key}' must be a list of strings"
        ))),
    }
}

impl Hub {
    pub fn new() -> Self {
        let plc = Plc::new();
        let last_state = plc.state();
        Self {
            plc,
            program_loaded: false,
            program_name: None,
            forces: BTreeMap::new(),
            pending: BTreeMap::new(),
            sessions: BTreeMap::new(),
            next_session: 1,
            clock: Duration::ZERO,
            last_state,
            outbox: Vec::new(),
        }
    }

    /// The simulated PLC (read-only; change it through requests).
    pub fn plc(&self) -> &Plc {
        &self.plc
    }

    /// Registers a new client connection.
    pub fn connect(&mut self) -> SessionId {
        let id = SessionId(self.next_session);
        self.next_session += 1;
        self.sessions.insert(id, Session::default());
        id
    }

    /// Removes a client; its subscriptions end.
    pub fn disconnect(&mut self, id: SessionId) {
        self.sessions.remove(&id);
        self.outbox.retain(|(s, _)| *s != id);
    }

    /// Notifications waiting to be sent, with their recipient.
    pub fn drain(&mut self) -> Vec<(SessionId, String)> {
        std::mem::take(&mut self.outbox)
    }

    /// Loads a Structured Text program directly (e.g. from the command line).
    /// Same as a `program.load` request.
    pub fn load_st(&mut self, name: Option<&str>, source: &str) -> Result<usize, Vec<String>> {
        match self.load(name, source) {
            Ok(n) => Ok(n),
            Err(errors) => Err(errors.iter().map(ToString::to_string).collect()),
        }
    }

    /// Switches the PLC to RUN (same as `plc.start`).
    pub fn start(&mut self) -> bool {
        let ok = self.start_plc().is_ok();
        self.check_state();
        ok
    }

    /// Advances host time by `delta`: runs one scan if the PLC is in RUN,
    /// then queues state changes and monitoring updates.
    pub fn tick(&mut self, delta: Duration) {
        self.clock += delta;
        if self.plc.state() == PlcState::Run {
            self.apply_forces();
            self.plc.scan(delta);
            self.apply_forces();
        }
        self.check_state();
        self.monitor();
    }

    /// Handles one incoming text message from `session`.
    pub fn handle(&mut self, session: SessionId, text: &str) -> Reply {
        let reply = self.handle_inner(session, text);
        self.check_state();
        reply
    }

    fn handle_inner(&mut self, session: SessionId, text: &str) -> Reply {
        let respond = |id: &Json, result: RpcResult| -> String {
            match result {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err(e) => {
                    let mut error = json!({ "code": e.code, "message": e.message });
                    if let Some(data) = e.data {
                        error["data"] = data;
                    }
                    json!({ "jsonrpc": "2.0", "id": id, "error": error })
                }
            }
            .to_string()
        };

        let request: Json = match serde_json::from_str(text) {
            Ok(v) => v,
            Err(e) => {
                let err = RpcError::new(code::PARSE_ERROR, format!("invalid JSON: {e}"));
                return Reply {
                    response: Some(respond(&Json::Null, Err(err))),
                    close: false,
                };
            }
        };
        let id = request.get("id").cloned();
        let invalid = |message: &str| Reply {
            response: Some(respond(
                id.as_ref().unwrap_or(&Json::Null),
                Err(RpcError::new(code::INVALID_REQUEST, message)),
            )),
            close: false,
        };
        if request.is_array() {
            return invalid("batch requests are not supported");
        }
        if request.get("jsonrpc").and_then(Json::as_str) != Some("2.0") {
            return invalid("expected \"jsonrpc\": \"2.0\"");
        }
        let Some(method) = request.get("method").and_then(Json::as_str) else {
            return invalid("missing \"method\"");
        };
        let params = request.get("params").cloned().unwrap_or(Json::Null);
        if !(params.is_object() || params.is_null()) {
            return invalid("\"params\" must be an object");
        }

        let mut close = false;
        let result = self.dispatch(session, method, &params, &mut close);
        Reply {
            // Requests without an id are notifications and get no response.
            response: id.map(|id| respond(&id, result)),
            close,
        }
    }

    fn dispatch(
        &mut self,
        session: SessionId,
        method: &str,
        params: &Json,
        close: &mut bool,
    ) -> RpcResult {
        let initialized = self.sessions.get(&session).is_some_and(|s| s.initialized);
        if method == "session.hello" {
            let result = self.hello(params);
            match &result {
                Ok(_) => {
                    if let Some(s) = self.sessions.get_mut(&session) {
                        s.initialized = true;
                    }
                }
                Err(e) if e.code == code::UNSUPPORTED_VERSION => *close = true,
                Err(_) => {}
            }
            return result;
        }
        if !initialized {
            return Err(RpcError::new(
                code::NOT_INITIALIZED,
                "send session.hello first",
            ));
        }
        match method {
            "plc.getState" => Ok(self.state_json(true)),
            "plc.start" => self.start_plc().map(|()| self.state_json(false)),
            "plc.stop" => {
                self.plc.stop();
                Ok(self.state_json(false))
            }
            "program.load" => self.program_load(params),
            "tags.list" => Ok(self.tags_list()),
            "tags.read" => self.tags_read(params),
            "tags.write" => self.tags_write(params, false),
            "tags.force" => self.tags_write(params, true),
            "tags.unforce" => self.tags_unforce(params),
            "monitor.subscribe" => self.subscribe(session, params),
            "monitor.unsubscribe" => self.unsubscribe(session, params),
            _ => Err(RpcError::new(
                code::METHOD_NOT_FOUND,
                format!("unknown method '{method}'"),
            )),
        }
    }

    // ── Methods ──────────────────────────────────────────────────────────

    fn hello(&self, params: &Json) -> RpcResult {
        let Some(version) = params.get("protocolVersion").and_then(Json::as_str) else {
            return Err(RpcError::params("missing 'protocolVersion'"));
        };
        if !compatible(version) {
            return Err(RpcError::new(
                code::UNSUPPORTED_VERSION,
                format!("protocol version {version} is not supported; this simulator speaks {PROTOCOL_VERSION}"),
            )
            .with_data(json!({ "supported": [PROTOCOL_VERSION] })));
        }
        Ok(json!({
            "protocolVersion": PROTOCOL_VERSION,
            "server": format!("PLCloudSim {}", env!("CARGO_PKG_VERSION")),
            "capabilities": { "programFormats": ["st"], "force": true, "monitor": true },
        }))
    }

    fn state_json(&self, details: bool) -> Json {
        let mut out = json!({ "state": state_name(self.plc.state()) });
        if details {
            out["scanCount"] = json!(self.plc.scan_count());
            out["uptimeMs"] = json!(millis(self.plc.uptime()));
            if let Some(name) = &self.program_name {
                out["program"] = json!(name);
            }
        }
        if let Some(fault) = self.plc.fault() {
            out["fault"] = json!(fault);
        }
        out
    }

    fn start_plc(&mut self) -> Result<(), RpcError> {
        if !self.program_loaded {
            return Err(RpcError::new(code::INVALID_STATE, "no program loaded"));
        }
        if self.plc.state() != PlcState::Run {
            self.plc.start();
            for (name, value) in std::mem::take(&mut self.pending) {
                if self
                    .plc
                    .tags()
                    .get(&name)
                    .is_none_or(|old| old.same_type(&value))
                {
                    self.plc.tags_mut().set(name, value);
                }
            }
            self.apply_forces();
        }
        Ok(())
    }

    fn load(
        &mut self,
        name: Option<&str>,
        source: &str,
    ) -> Result<usize, Vec<plcloudsim_compiler::Diagnostic>> {
        let program = StProgram::compile(source)?;
        let compiled = program.program();
        let initial: Vec<(String, Value)> = compiled
            .tags
            .iter()
            .map(|t| (t.name.clone(), compiled.image[t.slot].clone()))
            .collect();
        let program_name = name.map_or_else(|| compiled.name.clone(), str::to_string);

        self.forces.clear();
        self.pending.clear();
        self.plc.load_program(Box::new(program));
        for (name, value) in initial {
            self.plc.tags_mut().set(name, value);
        }
        self.program_loaded = true;
        self.program_name = Some(program_name);
        Ok(self.plc.tags().len())
    }

    fn program_load(&mut self, params: &Json) -> RpcResult {
        let format = params.get("format").and_then(Json::as_str).unwrap_or("st");
        if format != "st" {
            return Err(RpcError::params(format!(
                "unsupported program format '{format}'; supported: \"st\""
            )));
        }
        let Some(source) = params.get("source").and_then(Json::as_str) else {
            return Err(RpcError::params("missing 'source'"));
        };
        let name = params.get("name").and_then(Json::as_str);
        match self.load(name, source) {
            Ok(tags) => Ok(json!({ "state": state_name(self.plc.state()), "tags": tags })),
            Err(diagnostics) => {
                let list: Vec<Json> = diagnostics
                    .iter()
                    .map(|d| json!({ "line": d.line, "column": d.column, "message": d.message }))
                    .collect();
                Err(RpcError::new(code::PROGRAM_ERROR, "program has errors")
                    .with_data(json!({ "diagnostics": list })))
            }
        }
    }

    fn tags_list(&self) -> Json {
        let tags: Vec<Json> = self
            .plc
            .tags()
            .iter()
            .map(|(name, value)| {
                json!({
                    "name": name,
                    "type": value.type_name(),
                    "forced": self.forces.contains_key(name),
                })
            })
            .collect();
        json!({ "tags": tags })
    }

    fn unknown(names: Vec<String>) -> RpcError {
        let message = if names.len() == 1 {
            format!("unknown tag '{}'", names[0])
        } else {
            format!("unknown tags: {}", names.join(", "))
        };
        RpcError::new(code::UNKNOWN_TAG, message).with_data(json!({ "names": names }))
    }

    fn tags_read(&self, params: &Json) -> RpcResult {
        let tags = self.plc.tags();
        let mut values = Map::new();
        match string_list(params, "names")? {
            None => {
                for (name, value) in tags.iter() {
                    values.insert(name.to_string(), json::encode(value));
                }
            }
            Some(names) => {
                let missing: Vec<String> = names
                    .iter()
                    .filter(|n| tags.get(n).is_none())
                    .cloned()
                    .collect();
                if !missing.is_empty() {
                    return Err(Self::unknown(missing));
                }
                for name in names {
                    let value = json::encode(tags.get(&name).expect("checked"));
                    values.insert(name, value);
                }
            }
        }
        Ok(json!({ "values": values }))
    }

    /// `tags.write` and `tags.force`: validate everything first (atomic).
    fn tags_write(&mut self, params: &Json, force: bool) -> RpcResult {
        let Some(Json::Object(entries)) = params.get("values") else {
            return Err(RpcError::params(
                "'values' must be an object of { name: { type, value } }",
            ));
        };
        let mut decoded = Vec::new();
        for (name, v) in entries {
            let value = json::decode(v).map_err(|e| match e {
                json::DecodeError::Invalid(m) => RpcError::params(format!("'{name}': {m}")),
                json::DecodeError::UnknownType(t) => {
                    RpcError::params(format!("'{name}': unknown type '{t}'"))
                }
            })?;
            if let Some(old) = self.plc.tags().get(name)
                && !old.same_type(&value)
            {
                return Err(RpcError::new(
                    code::TYPE_MISMATCH,
                    format!("'{name}' is {}, not {}", old.type_name(), value.type_name()),
                )
                .with_data(json!({ "name": name, "expected": old.type_name() })));
            }
            decoded.push((name.clone(), value));
        }
        let running = self.plc.state() == PlcState::Run;
        for (name, value) in decoded {
            if !running {
                self.pending.insert(name.clone(), value.clone());
            }
            if force {
                self.forces.insert(name.clone(), value.clone());
            }
            self.plc.tags_mut().set(name, value);
        }
        Ok(json!({}))
    }

    fn tags_unforce(&mut self, params: &Json) -> RpcResult {
        match string_list(params, "names")? {
            None => self.forces.clear(),
            Some(names) => {
                for name in names {
                    self.forces.remove(&name);
                }
            }
        }
        Ok(json!({}))
    }

    fn subscribe(&mut self, session: SessionId, params: &Json) -> RpcResult {
        let names = string_list(params, "names")?;
        if let Some(names) = &names {
            let missing: Vec<String> = names
                .iter()
                .filter(|n| self.plc.tags().get(n).is_none())
                .cloned()
                .collect();
            if !missing.is_empty() {
                return Err(Self::unknown(missing));
            }
        }
        let interval_ms = match params.get("intervalMs") {
            None | Some(Json::Null) => DEFAULT_INTERVAL_MS,
            Some(v) => v
                .as_u64()
                .ok_or_else(|| RpcError::params("'intervalMs' must be a positive integer"))?
                .max(MIN_INTERVAL_MS),
        };
        let s = self.sessions.get_mut(&session).expect("connected");
        s.next_subscription += 1;
        let id = format!("s{}", s.next_subscription);
        s.subscriptions.push(Subscription {
            id: id.clone(),
            names,
            interval_ms,
            last_sent_ms: None,
            last: HashMap::new(),
        });
        Ok(json!({ "subscriptionId": id, "intervalMs": interval_ms }))
    }

    fn unsubscribe(&mut self, session: SessionId, params: &Json) -> RpcResult {
        let Some(id) = params.get("subscriptionId").and_then(Json::as_str) else {
            return Err(RpcError::params("missing 'subscriptionId'"));
        };
        let s = self.sessions.get_mut(&session).expect("connected");
        let before = s.subscriptions.len();
        s.subscriptions.retain(|sub| sub.id != id);
        if s.subscriptions.len() == before {
            return Err(RpcError::params(format!("no subscription '{id}'")));
        }
        Ok(json!({}))
    }

    // ── Background work ──────────────────────────────────────────────────

    fn apply_forces(&mut self) {
        for (name, value) in &self.forces {
            self.plc.tags_mut().set(name.clone(), value.clone());
        }
    }

    fn check_state(&mut self) {
        let state = self.plc.state();
        if state == self.last_state {
            return;
        }
        self.last_state = state;
        let mut params = json!({ "state": state_name(state) });
        if let Some(fault) = self.plc.fault() {
            params["fault"] = json!(fault);
        }
        let message = notification("plc.stateChanged", params);
        for (id, session) in &self.sessions {
            if session.initialized {
                self.outbox.push((*id, message.clone()));
            }
        }
    }

    fn monitor(&mut self) {
        let now = millis(self.clock);
        let tags = self.plc.tags();
        for (id, session) in &mut self.sessions {
            for sub in &mut session.subscriptions {
                if sub
                    .last_sent_ms
                    .is_some_and(|last| now.saturating_sub(last) < sub.interval_ms)
                {
                    continue;
                }
                let mut changed = Map::new();
                let mut check = |name: &str, value: &Value| {
                    if sub.last.get(name) != Some(value) {
                        sub.last.insert(name.to_string(), value.clone());
                        changed.insert(name.to_string(), json::encode(value));
                    }
                };
                match &sub.names {
                    None => tags.iter().for_each(|(n, v)| check(n, v)),
                    Some(names) => {
                        for name in names {
                            if let Some(value) = tags.get(name) {
                                check(name, value);
                            }
                        }
                    }
                }
                if changed.is_empty() {
                    continue;
                }
                sub.last_sent_ms = Some(now);
                let params = json!({
                    "subscriptionId": sub.id,
                    "scanCount": self.plc.scan_count(),
                    "uptimeMs": millis(self.plc.uptime()),
                    "values": changed,
                });
                self.outbox
                    .push((*id, notification("monitor.update", params)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
