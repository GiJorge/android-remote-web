use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode},
    middleware::{self, Next},
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Router,
};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::io::Write;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::{mpsc, oneshot, Mutex};

const MAX_LOG_LINES: usize = 120;
const INDEX_HTML: &str = include_str!("../web/index.html");

const MANIFEST_JSON: &str = include_str!("../web/manifest.json");
const SW_JS: &str = include_str!("../web/sw.js");
use axum::http::header;

//const INDEX_HTML: &str = include_str!("../web/index.html");
const STYLE_CSS: &str = include_str!("../web/style.css");
const APP_JS: &str = include_str!("../web/app.js");
const FAVICON_SVG: &str = include_str!("../web/favicon.svg");

async fn manifest_json() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/manifest+json; charset=utf-8",
        )],
        MANIFEST_JSON,
    )
}

async fn sw_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        SW_JS,
    )
}

async fn index() -> Html<&'static str> {
    Html(INDEX_HTML)
}

async fn style_css() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "text/css; charset=utf-8")], STYLE_CSS)
}

async fn app_js() -> impl IntoResponse {
    (
        [(
            header::CONTENT_TYPE,
            "application/javascript; charset=utf-8",
        )],
        APP_JS,
    )
}

async fn favicon_svg() -> impl IntoResponse {
    ([(header::CONTENT_TYPE, "image/svg+xml")], FAVICON_SVG)
}

#[derive(Deserialize)]
struct PairReq {
    pair_addr: String, // e.g. "192.168.1.50:37123"
    pin: String,       // 6-digit pairing code
}

#[derive(Deserialize)]
struct SeekReq {
    dir: String, // "forward" | "backward"
}

enum AdbCommand {
    Connect {
        addr: String,
        reply: oneshot::Sender<Result<String, String>>,
    },
    Disconnect {
        reply: oneshot::Sender<()>,
    },
    Shell {
        cmd: String,
        label: String,
        reply: oneshot::Sender<Result<SentEvent, String>>,
    },
    Pair {
        pair_addr: String,
        pin: String,
        reply: oneshot::Sender<Result<String, String>>,
    },
}

#[derive(Clone, Serialize)]
struct SentEvent {
    seq: u64,
    cmd: String,
    label: String,
    ts: String,
}

#[derive(Clone, Serialize)]
struct LogLine {
    ts: String,
    text: String,
    kind: String, // "info" | "ok" | "warn" | "err"
}

#[derive(Clone, Serialize)]
struct AppStateSnapshot {
    connected: bool,
    addr: String,
    sent_count: u64,
    last_feedback: String,
    logs: Vec<LogLine>,
    auth_required: bool,
}

struct SharedState {
    connected: bool,
    addr: String,
    sent_count: u64,
    last_feedback: String,
    logs: VecDeque<LogLine>,
    auth_token: Option<String>,
}

impl SharedState {
    fn new(default_addr: String, auth_token: Option<String>) -> Self {
        let mut logs = VecDeque::with_capacity(MAX_LOG_LINES);
        logs.push_back(LogLine {
            ts: now_hms_ms(),
            text: "Server started; ready to connect via ADB TCP".to_string(),
            kind: "info".to_string(),
        });
        Self {
            connected: false,
            addr: default_addr,
            sent_count: 0,
            last_feedback: "Ready".to_string(),
            logs,
            auth_token,
        }
    }

    fn push_log(&mut self, text: String, kind: &str) {
        if self.logs.len() >= MAX_LOG_LINES {
            self.logs.pop_front();
        }
        self.logs.push_back(LogLine {
            ts: now_hms_ms(),
            text,
            kind: kind.to_string(),
        });
    }

    fn snapshot(&self) -> AppStateSnapshot {
        AppStateSnapshot {
            connected: self.connected,
            addr: self.addr.clone(),
            sent_count: self.sent_count,
            last_feedback: self.last_feedback.clone(),
            logs: self.logs.iter().cloned().collect(),
            auth_required: self.auth_token.is_some(),
        }
    }
}

#[derive(Clone)]
struct ServerCtx {
    state: Arc<Mutex<SharedState>>,
    adb_tx: mpsc::Sender<AdbCommand>,
}

struct AdbWorker {
    child: Option<Child>,
    stdin: Option<ChildStdin>,
    seq: u64,
}

impl AdbWorker {
    fn new() -> Self {
        Self {
            child: None,
            stdin: None,
            seq: 0,
        }
    }

    fn disconnect(&mut self) {
        self.stdin.take();
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }

    fn connect(&mut self, addr: &str) -> Result<String, String> {
        self.disconnect();

        let output = Command::new("adb")
            .args(["connect", addr])
            .output()
            .map_err(|e| format!("Failed to run adb: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);
        if !output.status.success()
            || stdout.contains("cannot connect")
            || stdout.contains("failed")
        {
            return Err(format!("{} {}", stdout.trim(), stderr.trim()).trim().to_string());
        }

        let mut child = Command::new("adb")
            .args(["-s", addr, "shell"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to spawn adb shell: {e}"))?;

        let stdin = child
            .stdin
            .take()
            .ok_or_else(|| "Failed to open adb shell stdin".to_string())?;

        self.child = Some(child);
        self.stdin = Some(stdin);
        Ok(addr.to_string())
    }

    fn send(&mut self, cmd: &str, label: &str) -> Result<SentEvent, String> {
        let stdin = self
            .stdin
            .as_mut()
            .ok_or_else(|| "Not connected".to_string())?;
        writeln!(stdin, "{cmd}").map_err(|e| format!("Write failed: {e}"))?;
        stdin.flush().map_err(|e| format!("Flush failed: {e}"))?;
        self.seq += 1;
        Ok(SentEvent {
            seq: self.seq,
            cmd: cmd.to_string(),
            label: label.to_string(),
            ts: now_hms_ms(),
        })
        
    }
    fn pair(&mut self, pair_addr: &str, pin: &str) -> Result<String, String> {
        let output = Command::new("adb")
            .args(["pair", pair_addr.trim(), pin.trim()])
            .output()
            .map_err(|e| format!("Failed to run adb pair: {e}"))?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let combined = format!("{stdout} {stderr}").trim().to_string();

        if !output.status.success()
            || combined.to_lowercase().contains("failed")
            || combined.to_lowercase().contains("error")
        {
            return Err(if combined.is_empty() {
                "Pairing failed".to_string()
            } else {
                combined
            });
        }

        Ok(if combined.is_empty() {
            format!("Paired with {pair_addr}")
        } else {
            combined
        })
    }
}

fn now_hms_ms() -> String {
    let dur = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let secs_in_day = dur.as_secs() % 86_400;
    let h = secs_in_day / 3600;
    let m = (secs_in_day % 3600) / 60;
    let s = secs_in_day % 60;
    let ms = dur.subsec_millis();
    format!("{h:02}:{m:02}:{s:02}.{ms:03}")
}

fn spawn_adb_worker(mut rx: mpsc::Receiver<AdbCommand>) {
    std::thread::spawn(move || {
        let mut worker = AdbWorker::new();
        while let Some(cmd) = rx.blocking_recv() {
            match cmd {
                AdbCommand::Connect { addr, reply } => {
                    let _ = reply.send(worker.connect(&addr));
                }
                AdbCommand::Disconnect { reply } => {
                    worker.disconnect();
                    let _ = reply.send(());
                }
                AdbCommand::Pair {
        pair_addr,
        pin,
        reply,
    } => {
        let _ = reply.send(worker.pair(&pair_addr, &pin));
    }
                AdbCommand::Shell { cmd, label, reply } => {
                    let res = worker.send(&cmd, &label);
                    if res.is_err() {
                        worker.disconnect();
                    }
                    let _ = reply.send(res);
                }
                
            }
        }
        worker.disconnect();
    });
}

async fn auth_middleware(
    State(ctx): State<ServerCtx>,
    headers: HeaderMap,
    req: Request,
    next: Next,
) -> Result<impl IntoResponse, StatusCode> {
    let expected = {
        let guard = ctx.state.lock().await;
        guard.auth_token.clone()
    };

    if let Some(token) = expected {
        let provided = headers
            .get("x-remote-token")
            .and_then(|v| v.to_str().ok())
            .or_else(|| {
                headers
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    .and_then(|s| s.strip_prefix("Bearer "))
            });

        if provided != Some(token.as_str()) {
            return Err(StatusCode::UNAUTHORIZED);
        }
    }

    Ok(next.run(req).await)
}

#[derive(Deserialize)]
struct ConnectReq {
    addr: String,
}

#[derive(Deserialize)]
struct KeyReq {
    code: u32,
    label: Option<String>,
}

#[derive(Deserialize)]
struct CmdReq {
    cmd: String,
    label: Option<String>,
}

#[derive(Deserialize)]
struct TextReq {
    text: String,
}

// async fn index() -> Html<&'static str> {
//     Html(INDEX_HTML)
// }

async fn get_state(State(ctx): State<ServerCtx>) -> Json<AppStateSnapshot> {
    let guard = ctx.state.lock().await;
    Json(guard.snapshot())
}

async fn post_connect(
    State(ctx): State<ServerCtx>,
    Json(payload): Json<ConnectReq>,
) -> impl IntoResponse {
    let addr = payload.addr.trim().to_string();
    if addr.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "Address required" })),
        );
    }

    {
        let mut st = ctx.state.lock().await;
        st.addr = addr.clone();
        st.last_feedback = format!("Connecting to {addr}...");
    }

    let (tx, rx) = oneshot::channel();
    if ctx
        .adb_tx
        .send(AdbCommand::Connect {
            addr: addr.clone(),
            reply: tx,
        })
        .await
        .is_err()
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Worker stopped" })),
        );
    }

    match rx.await {
        Ok(Ok(connected_addr)) => {
            let mut st = ctx.state.lock().await;
            st.connected = true;
            st.addr = connected_addr.clone();
            st.last_feedback = format!("Connected to {connected_addr}");
            st.push_log(
                format!("✓ connected to {connected_addr}"),
                "ok",
            );
            (StatusCode::OK, Json(serde_json::json!(st.snapshot())))
        }
        Ok(Err(err)) => {
            let mut st = ctx.state.lock().await;
            st.connected = false;
            st.last_feedback = format!("Error: {err}");
            st.push_log(format!("✗ {err}"), "err");
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": err, "state": st.snapshot() })),
            )
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Connect channel dropped" })),
        ),
    }
}

async fn post_disconnect(State(ctx): State<ServerCtx>) -> impl IntoResponse {
    let (tx, rx) = oneshot::channel();
    let _ = ctx.adb_tx.send(AdbCommand::Disconnect { reply: tx }).await;
    let _ = rx.await;

    let mut st = ctx.state.lock().await;
    st.connected = false;
    st.last_feedback = "Disconnected".to_string();
    st.push_log("• disconnected".to_string(), "info");
    Json(st.snapshot())
}

async fn dispatch_shell(
    ctx: &ServerCtx,
    cmd: String,
    label: String,
) -> impl IntoResponse {
    {
        let st = ctx.state.lock().await;
        if !st.connected {
            return (
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "ok": false,
                    "error": format!("Not connected (skipped: {label})")
                })),
            );
        }
    }

    let (tx, rx) = oneshot::channel();
    if ctx
        .adb_tx
        .send(AdbCommand::Shell {
            cmd,
            label,
            reply: tx,
        })
        .await
        .is_err()
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Worker stopped" })),
        );
    }

    match rx.await {
        Ok(Ok(ev)) => {
            let mut st = ctx.state.lock().await;
            st.sent_count = ev.seq;
            st.last_feedback = format!("Sent #{}: {}", ev.seq, ev.cmd);
            st.push_log(format!("#{}  {}", ev.seq, ev.cmd), "ok");
            (StatusCode::OK, Json(serde_json::json!(st.snapshot())))
        }
        Ok(Err(err)) => {
            let mut st = ctx.state.lock().await;
            st.connected = false;
            st.last_feedback = format!("Error: {err}");
            st.push_log(format!("✗ {err}"), "err");
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": err })),
            )
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Shell channel dropped" })),
        ),
    }
}

async fn post_key(State(ctx): State<ServerCtx>, Json(payload): Json<KeyReq>) -> impl IntoResponse {
    let label = payload
        .label
        .unwrap_or_else(|| format!("Key {}", payload.code));
    dispatch_shell(&ctx, format!("input keyevent {}", payload.code), label).await
}

async fn post_cmd(State(ctx): State<ServerCtx>, Json(payload): Json<CmdReq>) -> impl IntoResponse {
    let cmd = payload.cmd.trim().to_string();
    if cmd.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "Command required" })),
        )
            .into_response();
    }
    let label = payload.label.unwrap_or_else(|| cmd.clone());
    dispatch_shell(&ctx, cmd, label).await.into_response()
}

async fn post_text(
    State(ctx): State<ServerCtx>,
    Json(payload): Json<TextReq>,
) -> impl IntoResponse {
    let trimmed = payload.text.trim();
    if trimmed.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "Text required" })),
        )
            .into_response();
    }
    let escaped = trimmed
        .replace('\\', "\\\\")
        .replace(' ', "%s")
        .replace('\'', "\\'")
        .replace('"', "\\\"")
        .replace('&', "\\&")
        .replace('(', "\\(")
        .replace(')', "\\)");
    dispatch_shell(&ctx, format!("input text \"{escaped}\""), "Text".to_string())
        .await
        .into_response()
}

#[tokio::main]
async fn main() {
    let bind_addr = std::env::var("BIND_ADDR").unwrap_or_else(|_| "0.0.0.0:8010".to_string());
    let default_phone =
        std::env::var("PHONE_ADDR").unwrap_or_else(|_| "127.0.0.1:5555".to_string());
    let auth_token = std::env::var("REMOTE_TOKEN")
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let (adb_tx, adb_rx) = mpsc::channel::<AdbCommand>(128);
    spawn_adb_worker(adb_rx);

    let ctx = ServerCtx {
        state: Arc::new(Mutex::new(SharedState::new(default_phone, auth_token))),
        adb_tx,
    };

let protected_api = Router::new()

        .route("/api/state", get(get_state))
        .route("/api/pair", post(post_pair))
        .route("/api/connect", post(post_connect))
        .route("/api/disconnect", post(post_disconnect))
        .route("/api/key", post(post_key))
        .route("/api/cmd", post(post_cmd))
        .route("/api/text", post(post_text))
        .route("/api/seek", post(post_seek))
       
        .layer(middleware::from_fn_with_state(ctx.clone(), auth_middleware));
    let app = Router::new()
        .route("/", get(index))
        .route("/style.css", get(style_css))
        .route("/app.js", get(app_js))
        .route("/favicon.svg", get(favicon_svg))
        .route("/manifest.json", get(manifest_json))
        .route("/sw.js", get(sw_js))
        .merge(protected_api)
        .with_state(ctx);

    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .unwrap_or_else(|e| panic!("Failed to bind {bind_addr}: {e}"));

    println!("Android Remote Web listening on http://{bind_addr}");
    axum::serve(listener, app).await.unwrap();
}





    async fn post_pair(
    State(ctx): State<ServerCtx>,
    Json(payload): Json<PairReq>,
) -> impl IntoResponse {
    let pair_addr = payload.pair_addr.trim().to_string();
    let pin = payload.pin.trim().to_string();
    if pair_addr.is_empty() || pin.is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "ok": false, "error": "Pair IP:port and PIN required" })),
        );
    }

    let (tx, rx) = oneshot::channel();
    if ctx
        .adb_tx
        .send(AdbCommand::Pair {
            pair_addr: pair_addr.clone(),
            pin,
            reply: tx,
        })
        .await
        .is_err()
    {
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Worker stopped" })),
        );
    }

    match rx.await {
        Ok(Ok(msg)) => {
            let mut st = ctx.state.lock().await;
            st.last_feedback = format!("Paired ({pair_addr}): {msg}");
            st.push_log(format!("✓ paired {pair_addr} — {msg}"), "ok");
            (StatusCode::OK, Json(serde_json::json!(st.snapshot())))
        }
        Ok(Err(err)) => {
            let mut st = ctx.state.lock().await;
            st.last_feedback = format!("Pair error: {err}");
            st.push_log(format!("✗ pair {pair_addr}: {err}"), "err");
            (
                StatusCode::BAD_GATEWAY,
                Json(serde_json::json!({ "ok": false, "error": err, "state": st.snapshot() })),
            )
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "ok": false, "error": "Pair channel dropped" })),
        ),
    }
}

async fn post_seek(
    State(ctx): State<ServerCtx>,
    Json(payload): Json<SeekReq>,
) -> impl IntoResponse {
    let (cmd, label) = match payload.dir.as_str() {
        "forward" => ("cmd media_session dispatch fast-forward", "Seek +"),
        "backward" => ("cmd media_session dispatch rewind", "Seek -"),
        _ => {
            return (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "ok": false, "error": "dir must be 'forward' or 'backward'" })),
            )
                .into_response();
        }
    };
    dispatch_shell(&ctx, cmd.to_string(), label.to_string())
        .await
        .into_response()
}