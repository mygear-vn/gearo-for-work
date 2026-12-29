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
    fn start(data: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_gearo-core"))
            .env("GEARO_WORK_DATA", data)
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
    assert_eq!(core.until(|_| true)["protocol"], 1, "hello phải tới đầu tiên");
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
