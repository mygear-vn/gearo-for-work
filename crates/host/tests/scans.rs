//! Bản quét và ghi âm đi qua lõi thật, sandbox thật và bộ nhận dạng của macOS.
//! Cần `gearo-ocr` và `gearo-asr` nên chạy qua `scripts/test-macos.sh`.
#![cfg(target_os = "macos")]

use serde_json::Value;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::Duration;

/// Thêm một file mẫu, đợi lõi đọc xong. Trả về các đoạn `(chỗ, chữ)` và mọi trạng thái đã báo.
fn read_with_core(fixture: &str) -> (Vec<(String, String)>, Vec<Value>) {
    assert!(std::env::var_os("GEARO_HELPERS").is_some(), "thiếu GEARO_HELPERS");
    let data = tempfile::tempdir().unwrap();
    // Giữ bộ đệm giữa các lần chạy, để macOS không phải chuẩn bị lại từ đầu.
    let cache = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join("scan-cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::os::unix::fs::symlink(&cache, data.path().join("cache")).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_gearo-core"))
        .env("GEARO_WORK_DATA", data.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    let out = BufReader::new(child.stdout.take().unwrap());
    let (tx, lines) = channel::<Value>();
    std::thread::spawn(move || {
        for line in out.lines().map_while(Result::ok) {
            let _ = tx.send(serde_json::from_str(&line).unwrap());
        }
    });
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../documents/tests/fixtures");
    let scan = fixtures.join(fixture).canonicalize().unwrap();
    writeln!(input, "{}", serde_json::json!({"cmd": "addDocuments", "arg": [scan]})).unwrap();

    let mut states = vec![];
    loop {
        // Lần đầu trên máy, macOS chuẩn bị bộ nhận dạng mất một, hai phút.
        let v = lines.recv_timeout(Duration::from_secs(300)).expect("lõi không trả lời");
        assert_ne!(v["type"], "failed", "{v}");
        if v["type"] == "library" && v["documents"].as_array().unwrap().len() == 1 {
            break;
        }
        if v["type"] == "status" {
            states.push(v["status"].clone());
        }
    }
    drop(input);
    assert!(child.wait().unwrap().success());

    let db = rusqlite::Connection::open(data.path().join("gearo.sqlite")).unwrap();
    let mut q = db.prepare("SELECT place, text FROM chunks ORDER BY id").unwrap();
    let parts = q.query_map([], |r| Ok((r.get(0)?, r.get(1)?))).unwrap().map(Result::unwrap).collect();
    (parts, states)
}

#[test]
#[ignore = "cần gearo-ocr, chạy qua scripts/test-macos.sh"]
fn scanned_pages_become_searchable() {
    let (parts, states) = read_with_core("ban-quet-du-lieu-test.pdf");
    let progress = states.iter().any(|s| s["readingPage"][1] == 2);
    assert!(progress, "phải báo tiến độ: hai trang quét, không tính trang có lớp chữ");
    let page =
        |place: &str| parts.iter().filter(|(p, _)| p == place).map(|(_, t)| t.as_str()).collect::<Vec<_>>().join("\n");
    assert!(page(r#"{"page":1}"#).contains("90 ngày"), "{parts:?}");
    // Trang quét lệch: đơn giá và thành tiền phải cùng hàng với tên hàng.
    let table = page(r#"{"scan":2}"#);
    let row = table.lines().find(|l| l.contains("17.500.000")).unwrap_or_default();
    assert!(row.contains("420.000.000") && row.contains("tay"), "{table}");
    // Trang quét ngược: đọc từ trên xuống.
    let text = page(r#"{"scan":3}"#);
    let (first, last) = (text.find("0147/2027").unwrap(), text.find("36 tháng").unwrap());
    assert!(first < last && text.contains("486.750.000"), "{text}");
}

/// Cần tiếng Việt trong phần Đọc chính tả của macOS 26 trở lên.
#[test]
#[ignore = "cần gearo-asr, chạy qua scripts/test-macos.sh"]
fn recordings_become_searchable_with_times() {
    let (parts, states) = read_with_core("ghi-am-du-lieu-test.m4a");
    assert!(states.iter().any(|s| s["readingTime"].is_array()), "phải báo đang nghe");
    let start = |p: &str| serde_json::from_str::<Value>(p).unwrap()["time"].as_u64().unwrap();
    let find =
        |t: &str| start(&parts.iter().find(|(_, x)| x.contains(t)).unwrap_or_else(|| panic!("{t}: {parts:?}")).0);
    // Hai câu cách nhau hơn nửa phút trong file, nên phải nằm ở hai mốc khác nhau.
    assert!(find("Đà Nẵng") < 5 && (20..60).contains(&find("486.000.000")), "{parts:?}");
}
