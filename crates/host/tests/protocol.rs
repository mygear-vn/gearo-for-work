//! Chạy `gearo-core` thật như một giao diện native, không có engine.

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

struct Core {
    child: Child,
    input: Option<ChildStdin>,
    lines: Receiver<Value>,
}

impl Core {
    /// Thư mục người dùng là một chỗ trống, để kết quả không phụ thuộc máy chạy test.
    fn start(data: &std::path::Path) -> Self {
        Self::start_at(data, data)
    }

    fn start_at(data: &std::path::Path, home: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gearo-core"))
            .env("GEARO_WORK_DATA", data)
            .env("HOME", home)
            .env("USERPROFILE", home)
            .env_remove("HF_HOME")
            .env_remove("HF_HUB_CACHE")
            .env_remove("LLAMA_CACHE")
            .env_remove("OLLAMA_MODELS")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let (tx, lines) = channel();
        let out = BufReader::new(child.stdout.take().unwrap());
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&line).expect("mỗi dòng là một JSON"));
            }
        });
        Self { input: child.stdin.take(), child, lines }
    }

    fn send(&mut self, line: &str) {
        writeln!(self.input.as_mut().unwrap(), "{line}").unwrap();
    }

    fn until(&self, what: impl Fn(&Value) -> bool) -> Value {
        loop {
            let v = self.lines.recv_timeout(Duration::from_secs(10)).expect("lõi không trả lời");
            if what(&v) {
                return v;
            }
        }
    }

    fn close(mut self) {
        self.input = None;
        for _ in 0..500 {
            if let Some(s) = self.child.try_wait().unwrap() {
                assert!(s.success());
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.kill();
        panic!("lõi không tắt khi giao diện đóng");
    }
}

fn kind(k: &'static str) -> impl Fn(&Value) -> bool {
    move |v| v["type"] == k
}

#[test]
fn a_session_from_hello_to_close() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::start(dir.path());
    assert_eq!(core.until(|_| true)["protocol"], 2, "hello phải tới đầu tiên");
    core.until(kind("library"));

    core.send(r#"{"cmd":"change","arg":{"key":"theme","value":"light"}}"#);
    core.until(|v| v["type"] == "settings" && v["theme"] == "light");
    core.send(r#"{"cmd":"change","arg":{"key":"offlineLock","value":true}}"#);
    core.until(|v| v["type"] == "settings" && v["offlineLock"] == true);

    // Dòng hỏng bị bỏ qua, phiên vẫn chạy tiếp.
    core.send("không phải json");
    core.send(r#"{"cmd":"khongCo"}"#);
    core.send(r#"{"cmd":"stop"}"#);
    core.send(r#"{"cmd":"send","arg":{"conversation":null,"text":"chào \"bạn\"\nxuống dòng"}}"#);
    let r = core.until(kind("sendRejected"));
    assert_eq!(r["text"], "chào \"bạn\"\nxuống dòng");
    core.send(r#"{"cmd":"loadAudit"}"#);
    assert!(!core.until(kind("audit"))["entries"].as_array().unwrap().is_empty());

    // Cùng dữ liệu, tiến trình thứ hai bị từ chối.
    let second = Core::start(dir.path());
    second.until(kind("fatal"));
    second.close();
    core.close();

    // Mở lại còn cài đặt.
    let again = Core::start(dir.path());
    again.until(|v| v["type"] == "settings" && v["theme"] == "light" && v["offlineLock"] == true);
    again.close();
}

/// Bản canh tắt engine khi lõi chết, và chỉ tắt đúng tiến trình được giao.
#[cfg(unix)]
#[test]
fn the_guard_stops_only_its_own_engine() {
    let dir = tempfile::tempdir().unwrap();
    let run = dir.path().join("gfw-run-abc");
    let other = dir.path().join("gfw-run-khac");
    // Tiến trình giả làm engine: có thư mục tạm trong dòng lệnh như engine thật.
    let mut fake = Command::new("sh").args(["-c", "sleep 60; :"]).arg(&run).spawn().unwrap();
    let pid = fake.id();
    let guard = |dir: &std::path::Path| {
        let mut g = Command::new(env!("CARGO_BIN_EXE_gearo-core"))
            .arg("--engine-guard")
            .arg(format!("{}\n{}", pid, dir.display()))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert!(g.try_wait().unwrap().is_none(), "phải chờ tới khi lõi mất");
        drop(g.stdin.take());
        assert!(g.wait().unwrap().success());
    };
    guard(&other);
    std::thread::sleep(Duration::from_millis(100));
    let survived = fake.try_wait().unwrap().is_none();
    guard(&run);
    let status = fake.wait().unwrap();
    assert!(survived, "tắt nhầm tiến trình khác");
    assert!(!status.success());
}

/// Không gian làm việc và tài liệu, đọc qua tiến trình con thật có sandbox.
#[test]
fn documents_belong_to_the_open_workspace() {
    let data = tempfile::tempdir().unwrap();
    let files = tempfile::tempdir().unwrap();
    let pdf =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../documents/tests/fixtures/hop-dong-du-lieu-test.pdf");
    std::fs::copy(pdf, files.path().join("Hợp đồng.pdf")).unwrap();
    std::fs::write(files.path().join("Nội quy.txt"), "Giờ làm việc từ 8:00 đến 17:30.").unwrap();
    std::fs::write(files.path().join("hỏng.docx"), "không phải Word").unwrap();

    let mut core = Core::start(data.path());
    let first = core.until(kind("library"));
    assert_eq!(first["workspaces"].as_array().unwrap().len(), 1);
    core.send(r#"{"cmd":"createWorkspace","arg":"Pháp chế"}"#);
    let made = core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 2);
    let legal = made["workspaces"][1]["id"].as_str().unwrap().to_string();

    let folder = serde_json::json!({"cmd": "addDocuments", "arg": [files.path()]});
    core.send(&folder.to_string());
    // File hỏng được báo tên, hai file kia vẫn vào kho.
    let failed = core.until(kind("failed"));
    assert!(failed["error"].as_str().unwrap().starts_with("hỏng.docx: "), "{failed}");
    core.send(&format!(r#"{{"cmd":"selectWorkspace","arg":"{legal}"}}"#));
    let docs = core.until(|v| v["type"] == "library" && v["documents"].as_array().unwrap().len() == 2);
    let names: Vec<_> = docs["documents"].as_array().unwrap().iter().map(|d| d["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Hợp đồng.pdf", "Nội quy.txt"]);

    core.send(r#"{"cmd":"selectWorkspace","arg":"default"}"#);
    core.until(|v| v["type"] == "library" && v["documents"].as_array().unwrap().is_empty());

    // Bản ghi về không gian lúc bắt đầu ghi, không phải không gian đang mở. Dùng file chữ vì chỉ thử đường đi.
    let note = files.path().join("Nội quy.txt");
    let record =
        |to: &str| serde_json::json!({"cmd": "addRecording", "arg": {"path": note, "workspace": to}}).to_string();
    core.send(r#"{"cmd":"createWorkspace","arg":"Họp"}"#);
    let made = core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 3);
    let meeting = made["workspaces"].as_array().unwrap().iter().find(|w| w["name"] == "Họp").unwrap()["id"].clone();
    let meeting = meeting.as_str().unwrap();
    core.send(r#"{"cmd":"selectWorkspace","arg":"default"}"#);
    core.send(&record(meeting));
    core.send(&format!(r#"{{"cmd":"selectWorkspace","arg":"{meeting}"}}"#));
    core.until(|v| v["type"] == "library" && v["documents"].as_array().unwrap().len() == 1);
    // Không gian đã xóa: bản ghi vào không gian đang mở.
    core.send(&format!(r#"{{"cmd":"deleteWorkspace","arg":"{meeting}"}}"#));
    core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 2);
    core.send(r#"{"cmd":"selectWorkspace","arg":"default"}"#);
    core.send(&record(meeting));
    core.until(|v| v["type"] == "library" && v["documents"].as_array().unwrap().len() == 1);

    let csv = files.path().join("nhat-ky.csv");
    core.send(&serde_json::json!({"cmd": "exportAudit", "arg": csv}).to_string());
    core.send(&format!(r#"{{"cmd":"deleteWorkspace","arg":"{legal}"}}"#));
    core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 1);
    assert!(std::fs::read_to_string(csv).unwrap().contains("document.added"));
    core.close();
}

/// Đổi cài đặt hoặc xóa rồi thoát ngay: thay đổi phải được giữ.
#[test]
fn changes_sent_just_before_closing_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut core = Core::start(dir.path());
    core.send(r#"{"cmd":"createWorkspace","arg":"Tạm"}"#);
    let made = core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 2);
    let id = made["workspaces"][1]["id"].as_str().unwrap().to_string();
    core.send(&format!(r#"{{"cmd":"deleteWorkspace","arg":"{id}"}}"#));
    for i in 0..20 {
        core.send(&format!(r#"{{"cmd":"change","arg":{{"key":"uiScale","value":{}}}}}"#, 100 + i));
    }
    core.send(r#"{"cmd":"change","arg":{"key":"theme","value":"light"}}"#);
    core.close();

    let again = Core::start(dir.path());
    let s = again.until(kind("settings"));
    assert!(s["theme"] == "light" && s["uiScale"] == 119, "{s}");
    assert_eq!(again.until(kind("library"))["workspaces"].as_array().unwrap().len(), 1);
    again.close();
}

/// Model LM Studio đã tải: thấy ngay khi mở, bấm một lần là thành model đang dùng, gỡ ra thì file còn nguyên.
#[test]
fn models_from_other_apps_are_used_in_place() {
    let (data, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let dir = home.path().join(".lmstudio/models/dữ-liệu-test/kho");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("Model-test-Q4.gguf");
    let text = |s: &str| [&(s.len() as u64).to_le_bytes()[..], s.as_bytes()].concat();
    let mut head = [&b"GGUF"[..], &3u32.to_le_bytes(), &0u64.to_le_bytes(), &2u64.to_le_bytes()].concat();
    head.extend([text("general.architecture"), 8u32.to_le_bytes().into(), text("llama")].concat());
    head.extend([text("llama.context_length"), 4u32.to_le_bytes().into(), 4096u32.to_le_bytes().into()].concat());
    std::fs::write(&file, head).unwrap();
    std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_len(60_000_000).unwrap();

    let mut core = Core::start_at(data.path(), home.path());
    let found = core.until(|v| v["type"] == "status" && v["status"]["found"][0].is_object());
    let found = &found["status"]["found"][0];
    assert_eq!((&found["name"], &found["app"]), (&"Model-test-Q4".into(), &"LM Studio".into()));
    assert_eq!(found["fits"], true);

    // Chỉ nhận đường dẫn lõi đã tự tìm thấy.
    core.send(r#"{"cmd":"useFound","arg":"/etc/hosts"}"#);
    core.until(kind("failed"));
    core.send(&serde_json::json!({"cmd": "useFound", "arg": found["path"]}).to_string());
    let used = core.until(|v| v["type"] == "settings" && v["activeModel"].is_string());
    let library = core.until(|v| v["type"] == "library" && v["models"].as_array().unwrap().len() == 1);
    assert_eq!(library["models"][0]["id"], used["activeModel"]);
    assert_eq!(library["models"][0]["imported"], true);

    core.send(r#"{"cmd":"findModels"}"#);
    core.send(&serde_json::json!({"cmd": "deleteModel", "arg": used["activeModel"]}).to_string());
    // Đã dùng thì không còn trong danh sách tìm thấy; gỡ ra thì hiện lại.
    core.until(|v| v["type"] == "library" && v["models"].as_array().unwrap().is_empty());
    core.send(r#"{"cmd":"findModels"}"#);
    core.send(r#"{"cmd":"change","arg":{"key":"theme","value":"light"}}"#);
    core.until(|v| v["type"] == "settings" && v["theme"] == "light");
    assert!(file.is_file(), "file của ứng dụng khác phải còn nguyên");
    core.close();
}

/// Giao thư mục cho trợ lý: nhớ theo không gian, từ chối thư mục quá rộng.
#[test]
fn a_folder_is_given_to_one_workspace() {
    let (data, home) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let work = home.path().join("Hồ sơ");
    std::fs::create_dir(&work).unwrap();
    let mut core = Core::start_at(data.path(), home.path());
    core.until(kind("library"));
    core.send(&serde_json::json!({"cmd": "chooseFolder", "arg": home.path()}).to_string());
    assert!(core.until(kind("failed"))["error"].as_str().unwrap().contains("thư mục người dùng"));
    core.send(&serde_json::json!({"cmd": "chooseFolder", "arg": work}).to_string());
    let given = core.until(|v| v["type"] == "library" && v["workspaces"][0]["folder"].is_string());
    assert!(given["workspaces"][0]["folder"].as_str().unwrap().ends_with("Hồ sơ"));
    // Trả lời cho một yêu cầu không còn chờ thì không có gì xảy ra.
    core.send(r#"{"cmd":"decide","arg":{"message":99,"allow":[0]}}"#);
    core.send(r#"{"cmd":"undo","arg":99}"#);
    core.send(r#"{"cmd":"createWorkspace","arg":"Khác"}"#);
    let two = core.until(|v| v["type"] == "library" && v["workspaces"].as_array().unwrap().len() == 2);
    assert!(two["workspaces"][1]["folder"].is_null());
    core.send(r#"{"cmd":"selectWorkspace","arg":"default"}"#);
    core.send(r#"{"cmd":"chooseFolder","arg":null}"#);
    core.until(|v| v["type"] == "library" && v["workspaces"][0]["folder"].is_null());
    core.close();
}
