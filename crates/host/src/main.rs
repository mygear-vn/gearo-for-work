//! Lõi cho các giao diện native (SwiftUI, WinUI 3): nhận lệnh JSON từng dòng ở stdin,
//! trả sự kiện JSON từng dòng ở stdout. Không mở cổng. stdin đóng nghĩa là giao diện đã tắt,
//! kể cả khi nó sập, và lõi tự lưu rồi tắt engine.
//!
//! Hợp đồng nằm ở docs/giao-thuc-loi.md. Đổi dạng dữ liệu thì tăng `PROTOCOL`.

mod wire;

use gfw_core::Paths;
use gfw_service::bus::{self, Command};
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};

const PROTOCOL: u32 = 2;
/// Dài hơn mọi tin nhắn hợp lệ; chặn một dòng hỏng ăn hết bộ nhớ.
const MAX_LINE: u64 = 16 << 20;

fn main() {
    if gfw_service::documents::main() || gfw_service::guard::main() {
        return;
    }
    let Some(paths) = Paths::standard() else {
        eprintln!("Không xác định được thư mục người dùng.");
        std::process::exit(1);
    };
    let mut out = std::io::stdout().lock();
    let hello = serde_json::json!({"type": "hello", "protocol": PROTOCOL, "version": env!("CARGO_PKG_VERSION")});
    if writeln!(out, "{hello}").and_then(|()| out.flush()).is_err() {
        return;
    }

    let (client, mut events) = bus::start(paths);
    let client = Arc::new(Mutex::new(client));
    let input = client.clone();
    std::thread::spawn(move || {
        read_commands(&input);
        // Đóng ở đây làm vòng lặp bên dưới kết thúc sau khi service đã lưu và tắt engine.
        lock(&input).shutdown();
    });

    let mut view = wire::View::default();
    while let Some(event) = events.blocking_recv() {
        let line = view.encode(event);
        // Giao diện đọc chậm thì ghi ở đây bị chặn, hàng đợi có giới hạn của bus tự dồn chữ lại.
        if writeln!(out, "{line}").and_then(|()| out.flush()).is_err() {
            break;
        }
    }
    lock(&client).shutdown();
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn read_commands(client: &Mutex<bus::Client>) {
    use std::io::Read;
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        match input.by_ref().take(MAX_LINE).read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => return,
            Ok(n) if n as u64 == MAX_LINE => return eprintln!("dòng lệnh quá dài"),
            Ok(_) => {}
        }
        let line = line.trim_ascii();
        // Dừng không qua hàng đợi, để có tác dụng ngay.
        if line == br#"{"cmd":"stop"}"# {
            lock(client).stop();
            continue;
        }
        match serde_json::from_slice::<Command>(line) {
            // Hàng đợi đầy: đợi một nhịp rồi thử lại, không bỏ lệnh của người dùng.
            Ok(command) => {
                while !lock(client).send(command.clone()) {
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
            // Không in nội dung dòng: có thể là tin nhắn của người dùng.
            Err(e) => eprintln!("lệnh không hợp lệ: {:?} ở cột {}", e.classify(), e.column()),
        }
    }
}
