//! Tải qua máy chủ HTTP thật trên loopback, gồm ngắt giữa chừng và tiếp tục.

use gfw_core::Error;
use gfw_models::Source;
use gfw_models::download::{Progress, download, part_path};
use gfw_security::net::NetGate;
use sha2::{Digest, Sha256};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio_util::sync::CancellationToken;

/// Trả lời từng kết nối bằng `body`; kết nối đầu bị cắt sau `cut` byte nếu có.
async fn serve(body: Vec<u8>, mut cut: Option<usize>, ranges: bool) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/f", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    tokio::spawn(async move {
        loop {
            let (mut c, _) = listener.accept().await.unwrap();
            let mut buf = vec![0; 8192];
            let n = c.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).to_lowercase();
            let range =
                req.lines().find_map(|l| l.strip_prefix("range: bytes=")?.trim_end_matches('-').parse::<usize>().ok());
            seen.lock().unwrap().push(format!("{range:?}"));
            let from = range.filter(|_| ranges).unwrap_or(0);
            let head = if from > 0 {
                format!(
                    "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {from}-{}/{}\r\n",
                    body.len() - 1,
                    body.len()
                )
            } else {
                "HTTP/1.1 200 OK\r\n".into()
            };
            let part = &body[from..];
            c.write_all(format!("{head}Content-Length: {}\r\nConnection: close\r\n\r\n", part.len()).as_bytes())
                .await
                .unwrap();
            let end = cut.take().unwrap_or(part.len()).min(part.len());
            let _ = c.write_all(&part[..end]).await;
            let _ = c.shutdown().await;
        }
    });
    (url, log)
}

fn source(url: String, body: &[u8]) -> Source {
    let sha256 = Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
    Source { url, hosts: vec![], size: body.len() as u64, sha256 }
}

fn body() -> Vec<u8> {
    (0..300_000u32).map(|i| (i % 251) as u8).collect()
}

async fn get(gate: &NetGate, src: &Source, dest: &std::path::Path) -> gfw_core::Result<()> {
    download(gate, src, dest, u64::MAX, &CancellationToken::new(), |_| {}).await
}

#[tokio::test]
async fn interrupted_download_resumes() {
    for ranges in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("m.gguf");
        let (url, log) = serve(body(), Some(100_000), ranges).await;
        let src = source(url, &body());
        let gate = NetGate::loopback_for_tests();
        assert!(matches!(get(&gate, &src, &dest).await, Err(Error::Network(_))));
        assert!(!dest.exists(), "file dở dang không được mang tên thật");
        assert_eq!(std::fs::metadata(part_path(&dest)).unwrap().len(), 100_000);
        get(&gate, &src, &dest).await.unwrap();
        assert_eq!(std::fs::read(&dest).unwrap(), body());
        assert_eq!(*log.lock().unwrap(), ["None", "Some(100000)"]);
    }
}

#[tokio::test]
async fn wrong_content_is_deleted() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m.gguf");
    let mut tampered = body();
    tampered[1234] ^= 1;
    let (url, _) = serve(tampered, None, true).await;
    let r = get(&NetGate::loopback_for_tests(), &source(url, &body()), &dest).await;
    assert!(matches!(r, Err(Error::HashMismatch(_))));
    assert!(!dest.exists() && !part_path(&dest).exists());
}

#[tokio::test]
async fn pause_offline_and_full_disk() {
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("m.gguf");
    let (url, log) = serve(body(), None, true).await;
    let src = source(url, &body());
    let gate = NetGate::loopback_for_tests();

    let r = download(&gate, &src, &dest, 1000, &CancellationToken::new(), |_| {}).await;
    assert!(matches!(r, Err(Error::DiskFull { .. })));

    gate.set_offline(true);
    assert!(matches!(get(&gate, &src, &dest).await, Err(Error::Offline)));
    assert!(log.lock().unwrap().is_empty(), "khóa ngoại tuyến: không có kết nối nào");
    gate.set_offline(false);

    let cancel = CancellationToken::new();
    cancel.cancel();
    let r = download(&gate, &src, &dest, u64::MAX, &cancel, |_: Progress| {}).await;
    assert!(matches!(r, Err(Error::Cancelled)) || r.is_ok());
    get(&gate, &src, &dest).await.unwrap();
}
