//! Kiểm thử nghiệm thu với engine và model thật, đi qua đúng lớp service mà giao diện dùng.
//!
//!   cargo run --release -p gfw-service --example qc -- <thư-mục-dữ-liệu> setup
//!   cargo run --release -p gfw-service --example qc -- <thư-mục-dữ-liệu> run

use gfw_core::Paths;
use gfw_service::models::catalog;
use gfw_service::{Engine, Live, Phase, Role, Service, Status};
use std::process::Command;
use std::time::{Duration, Instant};

const MODEL: &str = "qwen3-0.6b-q8";

fn wait(s: &Service, what: &str, secs: u64, mut done: impl FnMut(&Live) -> bool) -> Live {
    let start = Instant::now();
    loop {
        let l = s.live();
        if done(&l) {
            return l;
        }
        assert!(start.elapsed() < Duration::from_secs(secs), "quá hạn: {what}; lỗi: {:?}", l.error);
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn idle(l: &Live) -> bool {
    l.generation.is_none()
}

/// Mọi socket IP của một tiến trình, theo lsof.
fn ip_sockets(pid: u32) -> String {
    let out = Command::new("/usr/sbin/lsof").args(["-nP", "-a", "-i", "-p", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// RAM đang chiếm (byte), theo ps. Trên Apple Silicon gồm cả bộ đệm Metal đã ánh xạ.
fn rss(pid: u32) -> u64 {
    let out = Command::new("/bin/ps").args(["-o", "rss=", "-p", &pid.to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().unwrap_or(0) * 1024
}

fn engine_pid(data: &str) -> u32 {
    let text = std::fs::read_to_string(format!("{data}/engine.pid")).expect("engine.pid");
    text.lines().next().unwrap().parse().unwrap()
}

fn setup(s: &Service) {
    let engine = s.engine_entry().expect("nền tảng được hỗ trợ");
    s.download(&engine.id);
    wait(s, "tải engine", 120, |l| !l.transfers.contains_key(&engine.id));
    assert!(s.engine_installed());
    println!("PASS engine đã tải, khớp SHA-256 và giải nén");

    if s.installed_models().unwrap().iter().all(|m| m.id != MODEL) {
        let size = catalog().model(MODEL).unwrap().source.size;
        s.download(MODEL);
        wait(s, "tải một phần", 120, |l| l.transfers[MODEL].done > size / 20);
        s.pause_download(MODEL);
        let paused =
            wait(s, "tạm dừng", 10, |l| matches!(l.transfers[MODEL].phase, Phase::Paused)).transfers[MODEL].done;
        println!("PASS tạm dừng ở {paused} byte");
        s.download(MODEL);
        let l = wait(s, "tiếp tục", 60, |l| l.transfers[MODEL].done > paused);
        println!("PASS tải tiếp từ phần đã có ({} byte)", l.transfers[MODEL].done);
        wait(s, "tải xong", 1500, |l| !l.transfers.contains_key(MODEL));
    }
    assert!(s.active_model().is_some());
    println!("PASS model khớp SHA-256 và được chọn");
}

fn run(data: &str) {
    let open = || Service::open(Paths::new(data), || {}).unwrap();
    let s = open();
    s.update_settings(|c| c.offline_lock = true).unwrap();
    println!("Khóa ngoại tuyến: bật");

    let t = Instant::now();
    let conv = s.send(None, "Viết ba câu giới thiệu về thành phố Đà Nẵng.").unwrap();
    wait(&s, "nạp model", 120, |l| matches!(l.engine, Engine::Ready { .. }));
    println!("Nạp model: {:.2} s", t.elapsed().as_secs_f32());
    let mut sockets = String::new();
    let mut peak = 0;
    wait(&s, "trả lời", 120, |l| {
        peak = peak.max(rss(engine_pid(data)));
        sockets += &ip_sockets(std::process::id());
        sockets += &ip_sockets(engine_pid(data));
        idle(l)
    });
    let msgs = s.messages(&conv).unwrap();
    let a = &msgs[1];
    assert_eq!((msgs.len(), a.role, a.status), (2, Role::Assistant, Status::Done), "{:?}", s.live().error);
    assert!(!a.content.is_empty() && !a.content.contains("<think>"));
    assert!(sockets.is_empty(), "có socket IP: {sockets}");
    let l = s.live();
    assert!(matches!(l.engine, Engine::Ready { gpu_layers: Some((n, all)), .. } if n == all), "{:?}", l.engine);
    println!("PASS chat khi khóa ngoại tuyến; không tiến trình nào có socket IP");
    println!(
        "  engine: {:?}\n  số đo: {:?}, RSS engine cao nhất {} MB",
        l.engine,
        a.metrics.unwrap(),
        peak / 1_000_000
    );
    println!("  trả lời: {}", a.content.replace('\n', " "));

    s.send(Some(&conv), "Câu hỏi trước của tôi nói về thành phố nào?").unwrap();
    wait(&s, "trả lời 2", 120, idle);
    let last = s.messages(&conv).unwrap().pop().unwrap();
    assert!(last.content.contains("Đà Nẵng"), "{}", last.content);
    println!("PASS nhớ lượt trước; số đo khi model đã nạp: {:?}", last.metrics.unwrap());

    s.send(Some(&conv), "Viết một bài thật dài về lịch sử Việt Nam.").unwrap();
    wait(&s, "có chữ", 60, |l| l.generation.as_ref().is_some_and(|g| g.text.len() > 100));
    let t = Instant::now();
    s.stop();
    wait(&s, "dừng", 5, idle);
    let last = s.messages(&conv).unwrap().pop().unwrap();
    assert!(last.status == Status::Stopped && last.content.len() > 100);
    println!("PASS dừng sau {} ms, giữ phần đã viết", t.elapsed().as_millis());

    s.send(Some(&conv), "Viết một bài thật dài về biển.").unwrap();
    wait(&s, "có chữ", 60, |l| l.generation.as_ref().is_some_and(|g| g.text.len() > 50));
    Command::new("kill").args(["-9", &engine_pid(data).to_string()]).status().unwrap();
    let l = wait(&s, "phát hiện engine chết", 10, idle);
    println!("PASS engine bị kill -9, người dùng thấy: {}", l.error.unwrap().message(Default::default()));
    s.regenerate(&conv).unwrap();
    wait(&s, "có chữ lại", 60, |l| l.generation.as_ref().is_some_and(|g| g.text.len() > 50));
    s.stop();
    wait(&s, "dừng", 5, idle);
    println!("PASS trả lời lại được sau khi engine chết");

    let long = "Dữ liệu thử nghiệm rất dài. ".repeat(3000);
    s.send(Some(&conv), &long).unwrap();
    let l = wait(&s, "vượt ngữ cảnh", 60, idle);
    println!("PASS tin quá dài: {}", l.error.expect("phải báo lỗi").message(Default::default()));

    s.download("qwen3-8b-q4");
    let l = wait(&s, "bị chặn", 10, |l| {
        matches!(l.transfers.get("qwen3-8b-q4").map(|t| &t.phase), Some(Phase::Failed(_)))
    });
    let Phase::Failed(e) = &l.transfers["qwen3-8b-q4"].phase else { unreachable!() };
    println!("PASS tải khi khóa ngoại tuyến bị từ chối: {e}");

    let pid = engine_pid(data);
    drop(s);
    let alive = Command::new("kill").args(["-0", &pid.to_string()]).output().unwrap().status.success();
    assert!(!alive, "engine còn sống sau khi đóng ứng dụng");
    let s = open();
    assert!(!s.messages(&conv).unwrap().is_empty());
    println!("PASS đóng ứng dụng tắt engine; mở lại còn lịch sử");
    s.delete_conversation(&conv).unwrap();
    s.update_settings(|c| c.offline_lock = false).unwrap();
}

/// Đi qua đúng hàng đợi Command/Event mà giao diện dùng.
fn bus_run(data: &str) {
    use gfw_service::bus::{self, Command as Cmd, Event};
    let (mut client, mut rx) = bus::start(Paths::new(data));
    let ask = "Viết năm câu giới thiệu về vịnh Hạ Long.";
    assert!(client.send(Cmd::Send { conversation: None, text: ask.into() }));
    let (mut text, mut gaps, mut last) = (String::new(), vec![], None::<Instant>);
    let id = loop {
        match rx.blocking_recv().expect("dịch vụ còn chạy") {
            Event::Text { append, .. } => {
                text += &append;
                if let Some(t) = last.replace(Instant::now()) {
                    gaps.push(t.elapsed());
                }
            }
            Event::Conversation { id: Some(c), messages } => {
                let a = &messages[1];
                if a.status == Status::Done {
                    assert!(a.content.starts_with(&text) && !text.is_empty(), "chữ stream khác chữ đã lưu");
                    break c;
                }
                text.clone_from(&a.content);
            }
            Event::Failed(e) | Event::Fatal(e) => panic!("{e}"),
            Event::SendRejected { error, .. } => panic!("{error}"),
            _ => {}
        }
    };
    gaps.sort();
    println!(
        "PASS stream qua bus khớp bản đã lưu; {} đợt chữ, khoảng cách giữa hai đợt p50 {:?}",
        gaps.len(),
        gaps[gaps.len() / 2]
    );

    assert!(client.send(Cmd::Send { conversation: Some(id), text: "Viết một bài thật dài về rừng.".into() }));
    let mut chars = 0;
    while chars < 200 {
        if let Event::Text { append, .. } = rx.blocking_recv().unwrap() {
            chars += append.len();
        }
    }
    let t = Instant::now();
    client.stop();
    let stopped = loop {
        if let Event::Conversation { messages, .. } = rx.blocking_recv().unwrap()
            && messages[3].status == Status::Stopped
        {
            break messages[3].content.len();
        }
    };
    println!("PASS dừng qua bus sau {} ms, giữ {stopped} byte", t.elapsed().as_millis());
    let pid = engine_pid(data);
    let t = Instant::now();
    client.shutdown();
    let alive = Command::new("kill").args(["-0", &pid.to_string()]).output().unwrap().status.success();
    assert!(!alive);
    println!("PASS đóng trong {} ms, engine đã tắt", t.elapsed().as_millis());
}

/// Tự kết liễu khi engine đang chạy, để lần mở sau phải dọn tiến trình mồ côi.
fn crash(s: &Service) {
    s.send(None, "Xin chào").unwrap();
    wait(s, "nạp model", 120, |l| matches!(l.engine, Engine::Ready { .. }));
    Command::new("kill").args(["-9", &std::process::id().to_string()]).status().unwrap();
}

fn main() {
    if gfw_service::guard::main() {
        return;
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [data, mode] = &args[..] else { panic!("cần: <thư-mục-dữ-liệu> setup|run|bus|crash|open") };
    match mode.as_str() {
        "run" => return run(data),
        "bus" => return bus_run(data),
        _ => {}
    }
    let s = Service::open(Paths::new(data), || {}).unwrap();
    match mode.as_str() {
        "setup" => setup(&s),
        "crash" => crash(&s),
        "open" => println!("nhật ký: {:?}", s.audit_log().unwrap().first()),
        m => panic!("chế độ lạ: {m}"),
    }
}
