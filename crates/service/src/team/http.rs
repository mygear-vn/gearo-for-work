//! Trang web cho thành viên. Mọi đường dẫn `/api` trừ `/api/enter` đều cần mã của thành viên,
//! và mỗi lần đều kiểm tra lại quyền từ cơ sở dữ liệu, nên thu hồi là có tác dụng ngay.

use super::hash_code;
use crate::documents::{cites, place_text};
use crate::{Inner, lock, title_from, tools};
use gfw_core::{Error, Lang, Result};
use gfw_storage::{Member, Message, Role, Status, now};
use http_body_util::{BodyExt, Full};
use hyper::body::{Bytes, Incoming};
use hyper::header::{self, HeaderValue};
use hyper::service::service_fn;
use hyper::{Method, Response, StatusCode};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::net::TcpListener;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

const MAX_CONNECTIONS: usize = 64;
const MAX_BODY: usize = 256 * 1024;
const MAX_DRAIN: usize = 8 * MAX_BODY;
const MAX_TEXT: usize = 40_000;
const BODY_TIME: Duration = Duration::from_secs(20);
/// Số lần thử mã sai trong một phút, tính chung mọi người. Mã dài 120 bit nên đây chỉ để đỡ tốn máy.
const MAX_TRIES: u32 = 30;
const COOKIE: &str = "gearo";
/// Không tải gì từ nơi khác, không chạy mã chèn vào trang, không cho trang khác nhúng.
const POLICY: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; connect-src 'self'; \
form-action 'self'; base-uri 'none'; frame-ancestors 'none'";

/// Tên máy được chấp nhận và số lần nhập mã sai.
pub(super) struct Gate {
    port: u16,
    /// (tên máy kèm cổng, có HTTPS không)
    outside: Mutex<Option<(String, bool)>>,
    tries: Mutex<(Instant, u32)>,
}

impl Gate {
    pub fn new(port: u16) -> Self {
        Self { port, outside: Mutex::default(), tries: Mutex::new((Instant::now(), 0)) }
    }

    pub fn allow(&self, url: &str) {
        let secure = url.starts_with("https://");
        *lock(&self.outside) = url.split_once("://").map(|(_, host)| (host.to_string(), secure));
    }

    /// Trang web lạ trỏ tên miền của nó về 127.0.0.1 (DNS rebinding) sẽ mang tên máy lạ và bị chặn ở đây.
    fn knows(&self, host: &str) -> bool {
        let local = [format!("127.0.0.1:{}", self.port), format!("localhost:{}", self.port)];
        local.iter().any(|h| h == host) || lock(&self.outside).as_ref().is_some_and(|(h, _)| h == host)
    }

    fn secure(&self, host: &str) -> bool {
        lock(&self.outside).as_ref().is_some_and(|(h, secure)| h == host && *secure)
    }

    fn too_many(&self) -> bool {
        let mut t = lock(&self.tries);
        if t.0.elapsed() > Duration::from_secs(60) {
            *t = (Instant::now(), 0);
        }
        t.1 >= MAX_TRIES
    }

    fn missed(&self) {
        lock(&self.tries).1 += 1;
    }
}

struct Request {
    method: Method,
    path: String,
    query: HashMap<String, String>,
    host: String,
    code: Option<String>,
    body: Bytes,
}

impl Request {
    fn lang(&self) -> Lang {
        if self.query.get("lang").is_some_and(|l| l == "en") { Lang::En } else { Lang::Vi }
    }

    fn json<T: for<'a> Deserialize<'a>>(&self) -> std::result::Result<T, Reply> {
        serde_json::from_slice(&self.body).map_err(|_| Reply::error(StatusCode::BAD_REQUEST, "bad request"))
    }
}

struct Reply {
    status: StatusCode,
    kind: &'static str,
    body: Bytes,
    cookie: Option<String>,
}

impl Reply {
    fn page(kind: &'static str, body: &'static [u8]) -> Self {
        Self { status: StatusCode::OK, kind, body: Bytes::from_static(body), cookie: None }
    }

    fn json(v: &Value) -> Self {
        Self::with(StatusCode::OK, v)
    }

    fn with(status: StatusCode, v: &Value) -> Self {
        Self { status, kind: "application/json", body: v.to_string().into(), cookie: None }
    }

    fn error(status: StatusCode, text: &str) -> Self {
        Self::with(status, &json!({"error": text}))
    }

    fn failed(e: &Error, lang: Lang) -> Self {
        let status = match e {
            Error::Busy | Error::QueueFull => StatusCode::TOO_MANY_REQUESTS,
            Error::HostNotReady => StatusCode::SERVICE_UNAVAILABLE,
            Error::FieldMissing(_) | Error::MessageTooLong => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        // Chi tiết lỗi hệ thống (đường dẫn, câu SQL) ở lại máy chủ.
        if status == StatusCode::INTERNAL_SERVER_ERROR {
            return Self::error(
                status,
                lang.pick("Máy chủ gặp lỗi. Hãy thử lại.", "The host had a problem. Try again."),
            );
        }
        Self::error(status, &e.message(lang))
    }

    fn missing() -> Self {
        Self::error(StatusCode::NOT_FOUND, "not found")
    }

    fn send(self) -> Response<Full<Bytes>> {
        let mut r = Response::new(Full::new(self.body));
        *r.status_mut() = self.status;
        let h = r.headers_mut();
        for (name, value) in [
            (header::CONTENT_TYPE, self.kind),
            (header::CONTENT_SECURITY_POLICY, POLICY),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::X_FRAME_OPTIONS, "DENY"),
            (header::REFERRER_POLICY, "no-referrer"),
            (header::CACHE_CONTROL, "no-store"),
        ] {
            h.insert(name, HeaderValue::from_static(value));
        }
        h.insert("x-robots-tag", HeaderValue::from_static("noindex, nofollow"));
        if let Some(c) = self.cookie.and_then(|c| HeaderValue::from_str(&c).ok()) {
            h.insert(header::SET_COOKIE, c);
        }
        r
    }
}

pub(super) async fn serve(inner: Arc<Inner>, listener: TcpListener, gate: Arc<Gate>, cancel: CancellationToken) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    loop {
        let stream = tokio::select! {
            r = listener.accept() => r,
            () = cancel.cancelled() => return,
        };
        let Ok((stream, _)) = stream else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let Ok(slot) = slots.clone().try_acquire_owned() else { continue };
        let (inner, gate, cancel) = (inner.clone(), gate.clone(), cancel.clone());
        tokio::spawn(async move {
            let service = service_fn(|r| handle(inner.clone(), gate.clone(), r));
            let connection = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(Duration::from_secs(60))
                .max_buf_size(32 * 1024)
                .serve_connection(TokioIo::new(stream), service);
            tokio::select! {
                _ = connection => {}
                () = cancel.cancelled() => {}
            }
            drop(slot);
        });
    }
}

async fn handle(
    inner: Arc<Inner>,
    gate: Arc<Gate>,
    r: hyper::Request<Incoming>,
) -> std::result::Result<Response<Full<Bytes>>, Infallible> {
    let reply = match read(r).await {
        // SQLite chặn luồng, nên chạy ngoài luồng mạng.
        Ok(request) => tokio::task::spawn_blocking(move || route(&inner, &gate, &request))
            .await
            .unwrap_or_else(|_| Reply::error(StatusCode::INTERNAL_SERVER_ERROR, "error")),
        Err(reply) => reply,
    };
    Ok(reply.send())
}

async fn read(r: hyper::Request<Incoming>) -> std::result::Result<Request, Reply> {
    let (head, body) = r.into_parts();
    let text = |name: header::HeaderName| head.headers.get(name).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let host = text(header::HOST).to_ascii_lowercase();
    // Đọc nội dung trước mọi lần từ chối, lý do ở `collect`.
    let body = match tokio::time::timeout(BODY_TIME, collect(body)).await {
        Ok(Some(b)) => b,
        _ => return Err(Reply::error(StatusCode::PAYLOAD_TOO_LARGE, "too large")),
    };
    if head.method != Method::GET {
        // Trang khác không gửi được JSON tới đây nếu không hỏi trước, và máy chủ không bao giờ đồng ý.
        let origin = text(header::ORIGIN);
        let same = origin.is_empty() || origin.split_once("://").is_some_and(|(_, h)| h.eq_ignore_ascii_case(&host));
        if !same || !text(header::CONTENT_TYPE).starts_with("application/json") {
            return Err(Reply::error(StatusCode::FORBIDDEN, "forbidden"));
        }
    }
    let cookies = text(header::COOKIE);
    let code = cookies.split(';').find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('=')).map(String::from);
    let query = head.uri.query().unwrap_or_default();
    // Chỉ có mã định danh và chữ thường trong tham số, không cần giải mã %.
    let query = query.split('&').filter_map(|p| p.split_once('=')).map(|(k, v)| (k.into(), v.into())).collect();
    let path = head.uri.path().to_string();
    let method = head.method.clone();
    Ok(Request { method, path, query, host, code, body })
}

/// `None` khi quá lớn hoặc đứt giữa chừng. Phần thừa vẫn được đọc rồi bỏ: đóng kết nối khi còn dữ liệu chưa đọc
/// thì trình duyệt mất luôn câu trả lời từ chối.
async fn collect(mut body: Incoming) -> Option<Bytes> {
    let (mut kept, mut size) = (Vec::new(), 0);
    while let Some(frame) = body.frame().await {
        let Ok(data) = frame.ok()?.into_data() else { continue };
        size += data.len();
        if size <= MAX_BODY {
            kept.extend_from_slice(&data);
        } else if size > MAX_DRAIN {
            break;
        }
    }
    (size <= MAX_BODY).then(|| kept.into())
}

fn route(inner: &Arc<Inner>, gate: &Gate, r: &Request) -> Reply {
    if !gate.knows(&r.host) {
        return Reply::error(StatusCode::MISDIRECTED_REQUEST, "unknown host");
    }
    if r.method == Method::GET {
        match r.path.as_str() {
            "/" => return Reply::page("text/html; charset=utf-8", include_bytes!("web/index.html")),
            "/app.js" => return Reply::page("text/javascript; charset=utf-8", include_bytes!("web/app.js")),
            "/app.css" => return Reply::page("text/css; charset=utf-8", include_bytes!("web/app.css")),
            "/icon.png" => return Reply::page("image/png", include_bytes!("web/icon.png")),
            _ => {}
        }
    }
    if r.method == Method::POST && r.path == "/api/enter" {
        return enter(inner, gate, r);
    }
    if !r.path.starts_with("/api/") {
        return Reply::missing();
    }
    let member = r.code.as_deref().and_then(hash_code).and_then(|h| inner.storage.member_by_code(&h).ok().flatten());
    let Some(member) = member else {
        return Reply::error(StatusCode::UNAUTHORIZED, "sign in");
    };
    if member.seen.is_none_or(|t| now() - t > 60) {
        let _ = inner.storage.member_seen(&member.id);
        inner.live(|l| l.revision += 1);
    }
    let parts: Vec<&str> = r.path.trim_start_matches("/api/").split('/').collect();
    let done = match (r.method.as_str(), parts.as_slice()) {
        ("GET", ["me"]) => me(inner, &member, r.lang()),
        ("POST", ["leave"]) => {
            let gone = Reply { cookie: Some(cookie("", 0, gate.secure(&r.host))), ..Reply::json(&json!({})) };
            Ok(gone)
        }
        ("GET", ["chats"]) => chats(inner, &member, r),
        ("GET", ["chats", id]) => chat(inner, &member, id, r.lang()),
        ("DELETE", ["chats", id]) => own(inner, &member, id).and_then(|()| {
            inner.stop_where(|c, _| c == *id);
            inner.storage.delete_conversation(id)?;
            Ok(Reply::json(&json!({})))
        }),
        ("POST", ["chats", id, "stop"]) => own(inner, &member, id).map(|()| {
            inner.stop_where(|c, _| c == *id);
            Reply::json(&json!({}))
        }),
        ("POST", ["ask"]) => match r.json::<Ask>() {
            Ok(a) => ask(inner, &member, &a, r.lang()),
            Err(e) => return e,
        },
        ("GET", ["tasks"]) => shared(inner, r.query.get("workspace")).and_then(|w| tasks(inner, &w)),
        ("POST", ["tasks"]) => match r.json::<NewTask>() {
            Ok(t) => shared(inner, Some(&t.workspace)).and_then(|w| {
                inner.add_task(&w, &t.title, &t.assignee, &t.due, Some(&member))?;
                tasks(inner, &w)
            }),
            Err(e) => return e,
        },
        ("POST", ["tasks", id]) => match (r.json::<Tick>(), id.parse()) {
            (Ok(t), Ok(id)) => shared(inner, Some(&t.workspace)).and_then(|w| {
                inner.storage.set_task_done(&w, id, t.done)?;
                inner.live(|l| l.revision += 1);
                tasks(inner, &w)
            }),
            _ => return Reply::error(StatusCode::BAD_REQUEST, "bad request"),
        },
        _ => return Reply::missing(),
    };
    done.unwrap_or_else(|e| match e {
        // Không nói rõ là "không có" hay "không được phép".
        Error::Unsupported(_) => Reply::missing(),
        e => Reply::failed(&e, r.lang()),
    })
}

fn cookie(value: &str, seconds: u32, secure: bool) -> String {
    let secure = if secure { "; Secure" } else { "" };
    format!("{COOKIE}={value}; Path=/; HttpOnly; SameSite=Strict; Max-Age={seconds}{secure}")
}

#[derive(Deserialize)]
struct Enter {
    code: String,
}

fn enter(inner: &Inner, gate: &Gate, r: &Request) -> Reply {
    let lang = r.lang();
    if gate.too_many() {
        return Reply::error(
            StatusCode::TOO_MANY_REQUESTS,
            lang.pick(
                "Nhập sai quá nhiều lần. Đợi một phút rồi thử lại.",
                "Too many wrong codes. Wait a minute and try again.",
            ),
        );
    }
    let given: Enter = match r.json() {
        Ok(e) => e,
        Err(e) => return e,
    };
    let member = hash_code(&given.code).and_then(|h| inner.storage.member_by_code(&h).ok().flatten());
    let Some(member) = member else {
        gate.missed();
        return Reply::error(
            StatusCode::FORBIDDEN,
            lang.pick("Mã không đúng hoặc đã bị thu hồi.", "This code is wrong or has been withdrawn."),
        );
    };
    inner.audit("member.entered", &member.name);
    // Chỉ còn chữ và số, nên không chèn thêm được thuộc tính nào vào cookie.
    let clean: String = given.code.chars().filter(char::is_ascii_alphanumeric).collect();
    Reply {
        cookie: Some(cookie(&clean, 60 * 60 * 24 * 30, gate.secure(&r.host))),
        ..Reply::json(&json!({"name": member.name}))
    }
}

/// Không gian phải đang được chia sẻ.
fn shared(inner: &Inner, id: Option<&String>) -> Result<String> {
    let all = inner.storage.workspaces()?;
    let found = all.into_iter().find(|w| w.shared && Some(&w.id) == id);
    found.map(|w| w.id).ok_or_else(|| Error::Unsupported("workspace".into()))
}

/// Cuộc trò chuyện phải của chính thành viên này, trong một không gian còn được chia sẻ.
fn own(inner: &Inner, member: &Member, conversation: &str) -> Result<()> {
    let denied = |_| Error::Unsupported("conversation".into());
    if inner.storage.member_of(conversation).map_err(denied)?.as_ref() != Some(&member.id) {
        return Err(Error::Unsupported("conversation".into()));
    }
    let workspace = inner.storage.workspace_of(conversation).map_err(denied)?;
    shared(inner, Some(&workspace)).map(drop)
}

/// Công cụ và mẫu, cùng dạng với phần gửi cho giao diện native.
fn me(inner: &Inner, member: &Member, lang: Lang) -> Result<Reply> {
    let mut spaces = vec![];
    for w in inner.storage.workspaces()?.into_iter().filter(|w| w.shared) {
        let documents: Vec<_> = inner.storage.documents(&w.id)?.into_iter().map(|d| d.name).collect();
        spaces.push(json!({"id": w.id, "name": w.name, "documents": documents}));
    }
    Ok(Reply::json(&json!({
        "name": member.name, "workspaces": spaces, "ready": inner.model_for_team().is_ok(),
        "tools": tools::TOOLS.iter().map(|t| t.describe(lang)).collect::<Vec<_>>(),
    })))
}

fn chats(inner: &Inner, member: &Member, r: &Request) -> Result<Reply> {
    let workspace = shared(inner, r.query.get("workspace"))?;
    let list = inner.storage.member_conversations(&member.id, &workspace)?;
    Ok(Reply::json(&json!({
        "chats": list.iter().map(|c| json!({"id": c.id, "title": c.title})).collect::<Vec<_>>(),
    })))
}

fn message(m: &Message, lang: Lang) -> Value {
    // Đường dẫn trên máy chủ không được gửi đi; chỉ có tên file, vị trí và đoạn trích.
    let source = |(p, n): (&gfw_storage::Passage, usize)| json!({"number": n, "name": p.name, "place": place_text(&p.place, lang), "text": p.text, "cited": cites(&m.content, n)});
    json!({
        "id": m.id, "role": if m.role == Role::User { "user" } else { "assistant" }, "content": m.content,
        "state": match m.status {
            Status::Done => "done", Status::Streaming => "streaming", Status::Stopped => "stopped",
            Status::Truncated => "truncated", Status::Interrupted => "interrupted",
        },
        "sources": m.sources.as_ref().map(|all| all.iter().zip(1..).map(source).collect::<Vec<_>>()),
    })
}

fn chat(inner: &Inner, member: &Member, id: &str, lang: Lang) -> Result<Reply> {
    own(inner, member, id)?;
    let mut messages = inner.storage.messages(id)?;
    let (live, place, error) = {
        let l = lock(&inner.live);
        let live = l.generation.as_ref().filter(|g| g.conversation == id).map(|g| (g.message_id, g.text.clone()));
        // Người đang được trả lời tính là đứng trước.
        let ahead = l.waiting.iter().position(|w| w.conversation == id).map(|i| i + 1);
        (live, ahead, lock(&inner.failures).get(id).cloned())
    };
    if let Some((message, text)) = live
        && let Some(m) = messages.iter_mut().find(|m| m.id == message && m.status == Status::Streaming)
    {
        m.content = text;
    }
    let broken = messages.last().is_some_and(|m| m.status == Status::Interrupted);
    Ok(Reply::json(&json!({
        "messages": messages.iter().map(|m| message(m, lang)).collect::<Vec<_>>(),
        "waiting": place,
        "error": error.filter(|_| broken).map(|e| e.for_member().message(lang)),
    })))
}

#[derive(Deserialize)]
struct Ask {
    workspace: String,
    conversation: Option<String>,
    #[serde(default)]
    text: String,
    tool: Option<String>,
    #[serde(default)]
    values: HashMap<String, String>,
}

fn ask(inner: &Arc<Inner>, member: &Member, a: &Ask, lang: Lang) -> Result<Reply> {
    let workspace = shared(inner, Some(&a.workspace))?;
    if let Some(id) = &a.conversation {
        own(inner, member, id)?;
        if inner.storage.workspace_of(id)? != workspace {
            return Err(Error::Unsupported("conversation".into()));
        }
    }
    if a.text.len() + a.values.values().map(String::len).sum::<usize>() > MAX_TEXT {
        return Err(Error::MessageTooLong);
    }
    let (title, text, rule) = match &a.tool {
        Some(id) => {
            let r = tools::tool(id).ok_or_else(|| Error::Unsupported("tool".into()))?.request(&a.values, lang)?;
            (r.title, r.text, Some(r.rule))
        }
        None => (a.text.trim().into(), a.text.trim().to_string(), None),
    };
    if text.is_empty() {
        return Err(Error::FieldMissing(lang.pick("Câu hỏi", "Question").into()));
    }
    let model = inner.model_for_team()?;
    if inner.has_job(Some(&member.id)) {
        return Err(Error::Busy);
    }
    let id = match &a.conversation {
        Some(id) => id.clone(),
        None => inner.storage.create_member_conversation(&workspace, &member.id, &title_from(&title))?,
    };
    let sent = inner.storage.add_message(&id, Role::User, &text, Status::Done, None)?;
    if let Some(rule) = rule {
        inner.storage.set_rule(sent, &rule)?;
    }
    lock(&inner.failures).remove(&id);
    inner.enqueue(&id, model, Some(member.clone()))?;
    // Đếm lượt dùng, không ghi nội dung.
    inner.audit("member.asked", &member.name);
    Ok(Reply::json(&json!({"conversation": id})))
}

#[derive(Deserialize)]
struct NewTask {
    workspace: String,
    title: String,
    #[serde(default)]
    assignee: String,
    #[serde(default)]
    due: String,
}

#[derive(Deserialize)]
struct Tick {
    workspace: String,
    done: bool,
}

fn tasks(inner: &Inner, workspace: &str) -> Result<Reply> {
    let list = inner.storage.tasks(workspace)?;
    let one = |t: &gfw_storage::Task| json!({"id": t.id, "title": t.title, "assignee": t.assignee, "due": t.due, "done": t.done, "author": t.author});
    Ok(Reply::json(&json!({"tasks": list.iter().map(one).collect::<Vec<_>>()})))
}
