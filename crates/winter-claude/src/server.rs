//! The local server that Claude Code's HTTP hooks post to.
//!
//! One thread accepts connections on `127.0.0.1`; each connection gets a short-lived thread. Most
//! events are answered at once with an empty `200`. A permission request keeps its connection open
//! until the user answers on a card, the connection closes (the user answered inside Claude Code),
//! or [`ServerOptions::give_up`] passes; then Claude Code gets the answer or an empty body.
//!
//! No async runtime: a few threads, mostly asleep, cost far less memory.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::hooks::{tool_summary, HookInput, Host};
use crate::permission::{permission_body, Decision, PendingRequest};
use crate::settings_file::{ENTRY_HEADER, TERM_HEADER, TOKEN_HEADER, URL_PATH};

/// What the server tells the app. `notify` is called on a server thread.
#[derive(Debug)]
pub enum ServerMsg {
    /// Any hook event (also permission requests, so the session state moves)
    Event(HookInput, Host),
    /// A permission request waits for a card answer
    Permission(PendingRequest),
    /// A permission request ended, however it ended
    PermissionGone(u64),
}

pub type Notify = Arc<dyn Fn(ServerMsg) + Send + Sync>;

#[derive(Clone, Copy, Debug)]
pub struct ServerOptions {
    /// How long a client may take to send its request
    pub read_timeout: Duration,
    /// How long a permission request waits for a card answer (under the hook's 600 s timeout)
    pub give_up: Duration,
    /// How often a waiting request checks whether Claude Code closed the connection
    pub check_every: Duration,
}

impl Default for ServerOptions {
    fn default() -> Self {
        Self { read_timeout: Duration::from_secs(5), give_up: Duration::from_secs(540), check_every: Duration::from_millis(500) }
    }
}

const MAX_HEADER: usize = 16 * 1024;

/// Tools whose "allow" must carry the user's answer (`updatedInput`): a card cannot give one, so
/// these go straight back to Claude Code
pub const ANSWER_IN_CLAUDE: [&str; 2] = ["AskUserQuestion", "ExitPlanMode"];
const MAX_BODY: usize = 1024 * 1024;

struct Shared {
    token: String,
    cards: AtomicBool,
    stop: AtomicBool,
    next_id: AtomicU64,
    waiting: Mutex<HashMap<u64, Sender<Decision>>>,
    notify: Notify,
    options: ServerOptions,
}

pub struct Server {
    shared: Arc<Shared>,
    addr: SocketAddr,
    accept: Option<thread::JoinHandle<()>>,
}

impl Server {
    /// Listen on `127.0.0.1:port`
    pub fn start(port: u16, token: String, notify: Notify) -> io::Result<Server> {
        Self::start_on(SocketAddr::from(([127, 0, 0, 1], port)), token, notify, ServerOptions::default())
    }

    pub fn start_on(addr: SocketAddr, token: String, notify: Notify, options: ServerOptions) -> io::Result<Server> {
        let listener = TcpListener::bind(addr)?;
        let addr = listener.local_addr()?;
        let shared = Arc::new(Shared {
            token,
            cards: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            next_id: AtomicU64::new(1),
            waiting: Mutex::new(HashMap::new()),
            notify,
            options,
        });
        let s = shared.clone();
        let accept = thread::Builder::new().name("winter-claude-accept".into()).stack_size(64 * 1024).spawn(move || {
            for conn in listener.incoming() {
                if s.stop.load(Ordering::Acquire) {
                    break;
                }
                let Ok(stream) = conn else { continue };
                let s = s.clone();
                let _ = thread::Builder::new()
                    .name("winter-claude-conn".into())
                    .stack_size(128 * 1024)
                    .spawn(move || handle(&s, stream));
            }
        })?;
        Ok(Server { shared, addr, accept: Some(accept) })
    }

    pub fn port(&self) -> u16 {
        self.addr.port()
    }

    /// Answer an open permission request. Does nothing when it already ended.
    pub fn answer(&self, id: u64, d: Decision) {
        let tx = self.shared.waiting.lock().ok().and_then(|mut w| w.remove(&id));
        if let Some(tx) = tx {
            let _ = tx.send(d);
        }
    }

    /// With cards off, permission requests go straight back to Claude Code's own prompt
    pub fn set_cards_enabled(&self, on: bool) {
        self.shared.cards.store(on, Ordering::Release);
        if !on {
            let ids: Vec<u64> = self.shared.waiting.lock().map(|w| w.keys().copied().collect()).unwrap_or_default();
            for id in ids {
                self.answer(id, Decision::Release);
            }
        }
    }

    /// Stop accepting and hand every open request back to Claude Code
    pub fn stop(&mut self) {
        if self.shared.stop.swap(true, Ordering::AcqRel) {
            return;
        }
        let ids: Vec<u64> = self.shared.waiting.lock().map(|w| w.keys().copied().collect()).unwrap_or_default();
        for id in ids {
            self.answer(id, Decision::Release);
        }
        // Wake the accept loop so it sees the flag
        let _ = TcpStream::connect_timeout(&self.addr, Duration::from_millis(200));
        if let Some(t) = self.accept.take() {
            let _ = t.join();
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Request {
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Request> {
    let mut buf = Vec::with_capacity(2048);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i;
        }
        if buf.len() > MAX_HEADER {
            return None;
        }
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = std::str::from_utf8(&buf[..head_end]).ok()?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split_whitespace();
    let method = first.next()?;
    let path = first.next()?.to_string();
    if method != "POST" {
        return Some(Request { path: String::new(), headers: Vec::new(), body: Vec::new() });
    }
    let headers: Vec<(String, String)> = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    let len: usize = headers.iter().find(|(k, _)| k == "content-length").and_then(|(_, v)| v.parse().ok()).unwrap_or(0);
    if len > MAX_BODY {
        return None;
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = stream.read(&mut chunk).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Some(Request { path, headers, body })
}

fn respond(stream: &mut TcpStream, status: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body);
    let _ = stream.flush();
    let _ = stream.shutdown(Shutdown::Write);
}

/// True when the other side closed the connection (or it broke)
fn peer_closed(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let mut b = [0u8; 1];
    let closed = match stream.peek(&mut b) {
        Ok(0) => true,
        Ok(_) => false,
        Err(e) => e.kind() != io::ErrorKind::WouldBlock,
    };
    let _ = stream.set_nonblocking(false);
    closed
}

fn handle(s: &Shared, mut stream: TcpStream) {
    let _ = stream.set_read_timeout(Some(s.options.read_timeout));
    let _ = stream.set_nodelay(true);
    let Some(req) = read_request(&mut stream) else { return };
    if req.header("origin").is_some() {
        respond(&mut stream, "403 Forbidden", b"");
        return;
    }
    if req.header(TOKEN_HEADER) != Some(s.token.as_str()) {
        respond(&mut stream, "401 Unauthorized", b"");
        return;
    }
    let Some(event) = req.path.strip_prefix(URL_PATH) else {
        respond(&mut stream, "404 Not Found", b"");
        return;
    };
    let Some(mut input) = HookInput::parse(&req.body) else {
        respond(&mut stream, "400 Bad Request", b"");
        return;
    };
    if input.hook_event_name.is_empty() {
        input.hook_event_name = event.to_string();
    }
    let host = Host::from_headers(req.header(TERM_HEADER), req.header(ENTRY_HEADER));

    if input.hook_event_name != "PermissionRequest"
        || !s.cards.load(Ordering::Acquire)
        || ANSWER_IN_CLAUDE.contains(&input.tool_name.as_str())
    {
        // Tell the app first: a fast PreToolUse/PostToolUse pair must arrive in the order it was sent,
        // and Claude Code sends the next event only after this answer
        let is_request = input.hook_event_name == "PermissionRequest";
        if is_request {
            respond(&mut stream, "200 OK", b"");
            (s.notify)(ServerMsg::Event(input, host));
        } else {
            (s.notify)(ServerMsg::Event(input, host));
            respond(&mut stream, "200 OK", b"");
        }
        return;
    }

    // A permission request: wait for the card
    let id = s.next_id.fetch_add(1, Ordering::Relaxed);
    let suggestion = input.permission_suggestions.first().cloned();
    let pending = PendingRequest {
        id,
        session_id: input.session_id.clone(),
        cwd: input.cwd.clone(),
        host: host.clone(),
        tool: input.tool_name.clone(),
        summary: tool_summary(&input.tool_name, &input.tool_input),
        suggestion: suggestion.clone(),
    };
    let (tx, rx) = mpsc::channel();
    if let Ok(mut w) = s.waiting.lock() {
        w.insert(id, tx.clone());
    }
    // Cards may have been switched off between the check above and now
    if !s.cards.load(Ordering::Acquire) {
        let _ = tx.send(Decision::Release);
    }
    drop(tx);
    (s.notify)(ServerMsg::Event(input, host));
    (s.notify)(ServerMsg::Permission(pending));

    let started = Instant::now();
    let decision = loop {
        match rx.recv_timeout(s.options.check_every) {
            Ok(d) => break Some(d),
            Err(RecvTimeoutError::Disconnected) => break Some(Decision::Release),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if s.stop.load(Ordering::Acquire) || started.elapsed() >= s.options.give_up {
            break Some(Decision::Release);
        }
        if peer_closed(&stream) {
            break None; // answered inside Claude Code
        }
    };
    if let Ok(mut w) = s.waiting.lock() {
        w.remove(&id);
    }
    if let Some(d) = decision {
        respond(&mut stream, "200 OK", &permission_body(d, suggestion.as_ref()));
    }
    (s.notify)(ServerMsg::PermissionGone(id));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;

    fn server(opts: ServerOptions) -> (Server, Receiver<ServerMsg>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let notify: Notify = Arc::new(move |m| {
            let _ = tx.lock().unwrap().send(m);
        });
        let s = Server::start_on(SocketAddr::from(([127, 0, 0, 1], 0)), "tok".into(), notify, opts).unwrap();
        (s, rx)
    }

    fn fast() -> ServerOptions {
        ServerOptions { read_timeout: Duration::from_millis(300), give_up: Duration::from_secs(5), check_every: Duration::from_millis(20) }
    }

    fn send(port: u16, event: &str, body: &str, extra: &str) -> TcpStream {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let req = format!(
            "POST {URL_PATH}{event} HTTP/1.1\r\nHost: x\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n{body}",
            body.len()
        );
        c.write_all(req.as_bytes()).unwrap();
        c
    }

    fn reply(mut c: TcpStream) -> (String, String) {
        let mut s = String::new();
        c.read_to_string(&mut s).unwrap();
        let (head, body) = s.split_once("\r\n\r\n").unwrap();
        (head.lines().next().unwrap().to_string(), body.to_string())
    }

    const AUTH: &str = "x-winter-token: tok\r\nx-winter-term: ghostty\r\n";
    const STOP: &str = r#"{"hook_event_name":"Stop","session_id":"s1","cwd":"/p","last_assistant_message":"ok"}"#;
    const PERM: &str = r#"{"hook_event_name":"PermissionRequest","session_id":"s1","cwd":"/p","tool_name":"Bash","tool_input":{"command":"ls"},"permission_suggestions":[{"type":"addRules","rules":[{"toolName":"Bash","ruleContent":"ls"}],"behavior":"allow","destination":"localSettings"}]}"#;

    fn next_permission(rx: &Receiver<ServerMsg>) -> PendingRequest {
        loop {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                ServerMsg::Permission(p) => return p,
                _ => continue,
            }
        }
    }

    fn next_gone(rx: &Receiver<ServerMsg>) -> u64 {
        loop {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                ServerMsg::PermissionGone(id) => return id,
                _ => continue,
            }
        }
    }

    #[test]
    fn an_event_reaches_the_app_before_the_answer_is_written() {
        use std::sync::atomic::AtomicBool;
        let seen = Arc::new(AtomicBool::new(false));
        let flag = seen.clone();
        // A slow app: if the answer were written first, the client would read it while `seen` is false
        let notify: Notify = Arc::new(move |_| {
            std::thread::sleep(Duration::from_millis(250));
            flag.store(true, Ordering::SeqCst);
        });
        let s = Server::start_on(SocketAddr::from(([127, 0, 0, 1], 0)), "tok".into(), notify, fast()).unwrap();
        let (status, _) = reply(send(s.port(), "Stop", STOP, AUTH));
        assert!(status.contains("200"));
        assert!(seen.load(Ordering::SeqCst), "the answer came before the app was told");
    }

    #[test]
    fn rejects_without_token() {
        let (s, rx) = server(fast());
        let (status, _) = reply(send(s.port(), "Stop", STOP, "x-winter-token: wrong\r\n"));
        assert!(status.contains("401"), "{status}");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn rejects_origin() {
        let (s, rx) = server(fast());
        let (status, _) = reply(send(s.port(), "Stop", STOP, "x-winter-token: tok\r\nOrigin: https://evil.example\r\n"));
        assert!(status.contains("403"), "{status}");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn event_is_forwarded() {
        let (s, rx) = server(fast());
        let (status, body) = reply(send(s.port(), "Stop", STOP, AUTH));
        assert!(status.contains("200"));
        assert!(body.is_empty());
        match rx.recv_timeout(Duration::from_secs(2)).unwrap() {
            ServerMsg::Event(e, host) => {
                assert_eq!(e.hook_event_name, "Stop");
                assert_eq!(e.last_assistant_message, "ok");
                assert_eq!(host, Host::Ghostty);
            }
            m => panic!("{m:?}"),
        }
    }

    #[test]
    fn permission_allow_round_trip() {
        let (s, rx) = server(fast());
        let c = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p = next_permission(&rx);
        assert_eq!(p.summary, "ls");
        assert_eq!(p.host, Host::Ghostty);
        s.answer(p.id, Decision::AllowAlways);
        let (status, body) = reply(c);
        assert!(status.contains("200"));
        let v: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(v["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(v["hookSpecificOutput"]["decision"]["updatedPermissions"][0]["destination"], "localSettings");
        assert_eq!(next_gone(&rx), p.id);
    }

    #[test]
    fn two_permissions_one_session_answered_separately() {
        let (s, rx) = server(fast());
        let c1 = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p1 = next_permission(&rx);
        let c2 = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p2 = next_permission(&rx);
        assert_ne!(p1.id, p2.id);
        s.answer(p2.id, Decision::Deny);
        let (_, b2) = reply(c2);
        assert!(b2.contains("deny"));
        s.answer(p1.id, Decision::Allow);
        let (_, b1) = reply(c1);
        assert!(b1.contains("allow"));
    }

    #[test]
    fn release_gives_empty_body() {
        let (s, rx) = server(fast());
        let c = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p = next_permission(&rx);
        s.answer(p.id, Decision::Release);
        let (status, body) = reply(c);
        assert!(status.contains("200"));
        assert!(body.is_empty());
    }

    #[test]
    fn client_close_sends_gone() {
        let (s, rx) = server(fast());
        let c = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p = next_permission(&rx);
        drop(c);
        assert_eq!(next_gone(&rx), p.id);
        s.answer(p.id, Decision::Allow); // too late: nothing happens
    }

    #[test]
    fn cards_off_answers_empty_at_once() {
        let (s, rx) = server(fast());
        s.set_cards_enabled(false);
        let (status, body) = reply(send(s.port(), "PermissionRequest", PERM, AUTH));
        assert!(status.contains("200"));
        assert!(body.is_empty());
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), ServerMsg::Event(..)));
    }

    #[test]
    fn questions_go_back_to_claude() {
        let (s, rx) = server(fast());
        let q = r#"{"hook_event_name":"PermissionRequest","session_id":"s1","tool_name":"AskUserQuestion","tool_input":{}}"#;
        let (status, body) = reply(send(s.port(), "PermissionRequest", q, AUTH));
        assert!(status.contains("200"));
        assert!(body.is_empty());
        assert!(matches!(rx.recv_timeout(Duration::from_secs(2)).unwrap(), ServerMsg::Event(..)));
    }

    #[test]
    fn give_up_returns_empty() {
        let (s, rx) = server(ServerOptions { give_up: Duration::from_millis(200), ..fast() });
        let c = send(s.port(), "PermissionRequest", PERM, AUTH);
        let p = next_permission(&rx);
        let (_, body) = reply(c);
        assert!(body.is_empty());
        assert_eq!(next_gone(&rx), p.id);
        drop(s);
    }

    #[test]
    fn silent_client_times_out() {
        let (s, rx) = server(fast());
        let mut c = TcpStream::connect(("127.0.0.1", s.port())).unwrap();
        c.write_all(b"POST /winter-claude/Stop HTTP/1.1\r\n").unwrap();
        c.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let mut b = Vec::new();
        let n = c.read_to_end(&mut b).unwrap_or(0);
        assert_eq!(n, 0, "the server closes without an answer");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn stop_releases_waiting_requests() {
        let (mut s, rx) = server(fast());
        let c = send(s.port(), "PermissionRequest", PERM, AUTH);
        let _ = next_permission(&rx);
        s.stop();
        let (_, body) = reply(c);
        assert!(body.is_empty());
    }
}
