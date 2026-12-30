//! Máy chủ cho nhóm trong `gearo-core` thật, gọi bằng HTTP thô như một trình duyệt.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

struct Core {
    child: Child,
    lines: Receiver<Value>,
}

impl Core {
    fn start(data: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gearo-core"))
            .env("GEARO_WORK_DATA", data)
            .env("HOME", data)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, lines) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&line).unwrap());
            }
        });
        Self { child, lines }
    }

    fn send(&mut self, v: &Value) {
        writeln!(self.child.stdin.as_mut().unwrap(), "{v}").unwrap();
    }

    fn until(&self, what: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self.lines.recv_timeout(Duration::from_secs(10)).expect("lõi không trả lời");
            if what(&v) {
                return v;
            }
        }
    }

    fn invite(&mut self, name: &str) -> String {
        self.send(&json!({"cmd": "addMember", "arg": name}));
        let v = self.until(|v| v["type"] == "invite");
        assert_eq!(v["name"], name);
        v["code"].as_str().unwrap().into()
    }

    fn open(&mut self) -> String {
        self.send(&json!({"cmd": "openTeam", "arg": "local"}));
        let v = self.until(|v| v["status"]["team"]["state"] == "ready");
        v["status"]["team"]["url"].as_str().unwrap().trim_start_matches("http://").into()
    }
}

impl Drop for Core {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

struct Page {
    status: u16,
    head: String,
    body: String,
}

impl Page {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap()
    }
}

/// `code` rỗng là chưa vào nhóm.
#[track_caller]
fn call(at: &str, method: &str, path: &str, code: &str, extra: &str, body: &Value) -> Page {
    let mut s = TcpStream::connect(at).unwrap();
    let body = if method == "GET" { String::new() } else { body.to_string() };
    let host = if extra.contains("Host:") { String::new() } else { format!("Host: {at}\r\n") };
    write!(
        s,
        "{method} {path} HTTP/1.1\r\n{host}Connection: close\r\nCookie: a=b; gearo={code}\r\nContent-Type: application/json\r\n{extra}Content-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    // Nội dung tới sau phần đầu, như trên mạng thật: máy chủ từ chối sớm vẫn phải để câu trả lời tới nơi.
    if !body.is_empty() {
        std::thread::sleep(Duration::from_millis(20));
        s.write_all(body.as_bytes()).unwrap();
    }
    let mut text = String::new();
    s.read_to_string(&mut text).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    Page { status: head[9..12].parse().unwrap(), head: head.to_lowercase(), body: body.into() }
}

fn get(at: &str, path: &str, code: &str) -> Page {
    call(at, "GET", path, code, "", &Value::Null)
}

#[test]
fn members_reach_only_what_is_theirs() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::start(dir.path());
    core.until(|v| v["type"] == "library");
    core.send(&json!({"cmd": "createWorkspace", "arg": "Nhân sự"}));
    let library = core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 2);
    let private = library["workspaces"][1]["id"].as_str().unwrap().to_string();
    core.send(&json!({"cmd": "shareWorkspace", "arg": {"id": "default", "on": true}}));
    let (lan, minh) = (core.invite("Lan"), core.invite("Minh"));
    let at = core.open();

    // Dữ liệu test: mỗi người một cuộc trò chuyện, chủ máy một cuộc.
    let db = rusqlite::Connection::open(dir.path().join("gearo.sqlite")).unwrap();
    let id =
        |name: &str| db.query_row("SELECT id FROM members WHERE name=?1", [name], |r| r.get::<_, String>(0)).unwrap();
    let add = "INSERT INTO conversations(id,workspace_id,title,updated_at,member_id) VALUES(?1,?2,?1,1,?3)";
    db.execute(add, ("lan-chung", "default", Some(id("Lan")))).unwrap();
    db.execute(add, ("lan-rieng", &private, Some(id("Lan")))).unwrap();
    db.execute(add, ("chu-may", "default", None::<String>)).unwrap();
    let sources = json!([{"name": "Quy chế.pdf", "path": "/Users/ai-do/bi-mat/Quy chế.pdf", "place": "{\"page\":3}", "text": "Nghỉ 12 ngày."}]);
    db.execute(
        "INSERT INTO messages(conversation_id,role,content,status,created_at,sources) VALUES('lan-chung','assistant','12 ngày [1]','done',1,?1)",
        [sources.to_string()],
    )
    .unwrap();
    let raw: String = db.query_row("SELECT group_concat(code_hash) FROM members", [], |r| r.get(0)).unwrap();
    assert!(!raw.contains(&lan.replace('-', "")), "chỉ được lưu bản băm");

    // Chưa có mã thì chỉ xem được trang nhập mã.
    assert_eq!(get(&at, "/", "").status, 200);
    for path in ["/api/me", "/api/chats?workspace=default", "/api/chats/lan-chung", "/api/tasks?workspace=default"] {
        assert_eq!(get(&at, path, "").status, 401, "{path}");
        assert_eq!(get(&at, path, "0000-0000-0000-0000-0000-0000").status, 401, "{path}");
    }
    let page = get(&at, "/", "");
    assert!(page.head.contains("default-src 'none'") && page.head.contains("x-frame-options: deny"));
    assert_eq!(get(&at, "/../gearo.sqlite", "").status, 404);

    // Vào bằng mã.
    let enter = |code: &str| call(&at, "POST", "/api/enter", "", "", &json!({"code": code}));
    assert_eq!(enter("sai").status, 403);
    let ok = enter(&lan.to_uppercase());
    assert_eq!((ok.status, ok.json()["name"].as_str()), (200, Some("Lan")));
    assert!(ok.head.contains("httponly") && ok.head.contains("samesite=strict"));

    // Lan thấy phần của mình trong không gian được chia sẻ, không hơn.
    let me = get(&at, "/api/me", &lan).json();
    assert_eq!(me["workspaces"].as_array().unwrap().len(), 1);
    assert_eq!(me["workspaces"][0]["id"], "default");
    let chats = get(&at, "/api/chats?workspace=default", &lan).json();
    assert_eq!(chats["chats"], json!([{"id": "lan-chung", "title": "lan-chung"}]));
    let chat = get(&at, "/api/chats/lan-chung", &lan);
    assert_eq!(chat.json()["messages"][0]["sources"][0]["place"], "trang 3");
    assert!(!chat.body.contains("bi-mat"), "đường dẫn trên máy chủ không được lộ: {}", chat.body);
    for (path, code) in [
        ("/api/chats/lan-chung", &minh),
        ("/api/chats/chu-may", &lan),
        ("/api/chats/lan-rieng", &lan),
        ("/api/chats/khong-co", &lan),
        (&format!("/api/chats?workspace={private}"), &lan),
        (&format!("/api/tasks?workspace={private}"), &lan),
    ] {
        assert_eq!(get(&at, path, code).status, 404, "{path}");
    }
    assert_eq!(call(&at, "DELETE", "/api/chats/lan-chung", &minh, "", &json!({})).status, 404);
    assert_eq!(call(&at, "DELETE", "/api/chats/chu-may", &lan, "", &json!({})).status, 404);
    let ask = |workspace: &str, conversation: Value| {
        call(
            &at,
            "POST",
            "/api/ask",
            &lan,
            "",
            &json!({"workspace": workspace, "conversation": conversation, "text": "chào"}),
        )
        .status
    };
    assert_eq!(ask(&private, Value::Null), 404);
    assert_eq!(ask("default", json!("chu-may")), 404);
    assert_eq!(ask("default", Value::Null), 503, "chưa có model thì nói là chưa sẵn sàng");

    // Trang lạ không gọi được, kể cả khi trỏ tên miền về 127.0.0.1.
    let evil =
        |extra: &str| call(&at, "POST", "/api/ask", &lan, extra, &json!({"workspace": "default", "text": "x"})).status;
    assert_eq!(evil("Origin: https://evil.example\r\n"), 403);
    assert_eq!(evil("Host: evil.example\r\n"), 421);
    assert_eq!(call(&at, "GET", "/api/me", &lan, "Host: evil.example\r\n", &Value::Null).status, 421);
    let big = json!({"workspace": "default", "text": "x".repeat(300_000)});
    assert_eq!(call(&at, "POST", "/api/ask", &lan, "", &big).status, 413);

    // Việc chung: Minh thêm, Lan đánh dấu, chủ máy thấy.
    let new = json!({"workspace": "default", "title": "Gửi báo giá", "assignee": "Lan", "due": "thứ Sáu"});
    let made = call(&at, "POST", "/api/tasks", &minh, "", &new).json();
    assert_eq!(made["tasks"][0]["author"], "Minh");
    let tick = format!("/api/tasks/{}", made["tasks"][0]["id"]);
    let ticked = call(&at, "POST", &tick, &lan, "", &json!({"workspace": "default", "done": true})).json();
    assert_eq!(ticked["tasks"][0]["done"], true);

    // Cấp mã mới, xóa thành viên và thôi chia sẻ đều có tác dụng ngay.
    core.send(&json!({"cmd": "renewCode", "arg": id("Lan")}));
    let newer = core.until(|v| v["type"] == "invite")["code"].as_str().unwrap().to_string();
    assert_eq!((get(&at, "/api/me", &lan).status, get(&at, "/api/me", &newer).status), (401, 200));
    core.send(&json!({"cmd": "deleteMember", "arg": id("Minh")}));
    core.until(|v| v["type"] == "library" && v["members"].as_array().unwrap().len() == 1);
    assert_eq!(get(&at, "/api/me", &minh).status, 401);
    core.send(&json!({"cmd": "shareWorkspace", "arg": {"id": "default", "on": false}}));
    core.until(|v| v["type"] == "library" && v["workspaces"][0]["shared"] == false);
    assert_eq!(get(&at, "/api/chats/lan-chung", &newer).status, 404);

    // Đóng nhóm là đóng cổng.
    core.send(&json!({"cmd": "openTeam", "arg": null}));
    core.until(|v| v["status"]["team"]["state"] == "off");
    std::thread::sleep(Duration::from_millis(200));
    assert!(TcpStream::connect(&at).is_err());
}

#[test]
fn the_offline_lock_closes_the_team() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::start(dir.path());
    let status = core.until(|v| v["type"] == "status");
    assert_eq!(status["status"]["team"]["state"], "off", "mặc định phải tắt");
    let at = core.open();
    core.send(&json!({"cmd": "change", "arg": {"key": "offlineLock", "value": true}}));
    core.until(|v| v["status"]["team"]["state"] == "off");
    std::thread::sleep(Duration::from_millis(200));
    assert!(TcpStream::connect(&at).is_err());
    for route in ["tailscale", "cloudflare"] {
        core.send(&json!({"cmd": "openTeam", "arg": route}));
        let e = core.until(|v| v["type"] == "failed");
        assert!(e["error"].as_str().unwrap().contains("Khóa ngoại tuyến"));
    }
}

#[test]
fn wrong_codes_are_slowed_down() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::start(dir.path());
    let at = core.open();
    let tries: Vec<_> =
        (0..35).map(|_| call(&at, "POST", "/api/enter", "", "", &json!({"code": "sai"})).status).collect();
    assert_eq!((tries[0], tries[34]), (403, 429));
}

/// Công cụ, việc cần làm và so sánh văn bản không cần model.
#[test]
fn office_work_without_a_model() {
    let (data, files) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let mut core = Core::start(data.path());
    let settings = core.until(|v| v["type"] == "settings");
    assert!(settings["tools"].as_array().unwrap().len() >= 14);
    core.send(&json!({"cmd": "runTool", "arg": {"id": "email", "values": {}}}));
    let refused = core.until(|v| v["type"] == "failed")["error"].as_str().unwrap().to_string();
    assert!(refused.contains("Ý cần nói"), "{refused}");
    core.send(&json!({"cmd": "saveTemplate", "arg": {"id": null, "name": "Chào khách", "body": "Chào {tên khách}"}}));
    let l = core.until(|v| v["type"] == "library" && !v["templates"].as_array().unwrap().is_empty());
    assert_eq!(l["templates"][0]["blanks"], json!(["tên khách"]));

    core.send(&json!({"cmd": "addTask", "arg": {"title": "=1+1", "assignee": "", "due": "mai"}}));
    core.until(|v| v["type"] == "library" && v["tasks"][0]["title"] == "=1+1");
    let sheet = files.path().join("việc.xlsx");
    core.send(&json!({"cmd": "saveTasks", "arg": sheet}));

    let old = files.path().join("bản cũ.txt");
    let new = files.path().join("bản mới.txt");
    std::fs::write(&old, "Điều 1. Giá là 10 triệu đồng.\nĐiều 2. Giao trong 5 ngày.").unwrap();
    std::fs::write(&new, "Điều 1. Giá là 12 triệu đồng.\nĐiều 2. Giao trong 5 ngày.").unwrap();
    core.send(&json!({"cmd": "addDocuments", "arg": [old, new]}));
    let l = core.until(|v| v["type"] == "library" && v["documents"].as_array().unwrap().len() == 2);
    let id = |n: &str| l["documents"].as_array().unwrap().iter().find(|d| d["name"] == n).unwrap()["id"].clone();
    let pair = json!({"old": id("bản cũ.txt"), "new": id("bản mới.txt")});
    core.send(&json!({"cmd": "compare", "arg": pair}));
    let c = core.until(|v| v["type"] == "comparison");
    assert_eq!((c["same"].as_u64(), c["differences"].as_array().unwrap().len()), (Some(1), 1));
    assert_eq!(c["differences"][0]["new"][1], json!(["12", true]));
    let report = files.path().join("so sánh.docx");
    core.send(&json!({"cmd": "saveComparison", "arg": {"old": pair["old"], "new": pair["new"], "path": report}}));
    core.send(&json!({"cmd": "loadAudit"}));
    core.until(|v| v["type"] == "audit");
    assert!(sheet.metadata().unwrap().len() > 500 && report.metadata().unwrap().len() > 500);
}
