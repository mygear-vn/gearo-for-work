//! Tải file có tiếp tục, giới hạn kích thước và kiểm tra SHA-256.
//! File chỉ mang tên thật sau khi mã kiểm tra khớp.

use crate::Source;
use futures_util::StreamExt;
use gfw_core::{Error, Result};
use gfw_security::net::NetGate;
use reqwest::{StatusCode, header};
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;

pub enum Progress {
    Bytes(u64),
    Verifying,
}

pub fn part_path(dest: &Path) -> PathBuf {
    let mut name = dest.as_os_str().to_owned();
    name.push(".part");
    name.into()
}

/// Luôn chừa lại 1 GB cho hệ điều hành.
pub fn required_space(size: u64) -> u64 {
    size + 1_000_000_000
}

/// Hủy qua `cancel` giữ nguyên file `.part` để tải tiếp sau.
pub async fn download(
    gate: &NetGate,
    src: &Source,
    dest: &Path,
    free_disk: u64,
    cancel: &CancellationToken,
    mut progress: impl FnMut(Progress),
) -> Result<()> {
    if dest.is_file() {
        progress(Progress::Verifying);
        if hash_blocking(dest.to_path_buf()).await? == src.sha256 {
            return Ok(());
        }
    }
    let part = part_path(dest);
    let mut have = tokio::fs::metadata(&part).await.map_or(0, |m| m.len());
    if have > src.size {
        tokio::fs::remove_file(&part).await?;
        have = 0;
    }
    let need = required_space(src.size - have);
    if free_disk < need {
        return Err(Error::DiskFull { need, free: free_disk });
    }

    if have < src.size {
        let work = fetch(gate, src, &part, have, &mut progress);
        tokio::select! {
            r = work => r?,
            () = cancel.cancelled() => return Err(Error::Cancelled),
        }
    }

    progress(Progress::Verifying);
    if hash_blocking(part.clone()).await? != src.sha256 {
        tokio::fs::remove_file(&part).await?;
        let name = dest.file_name().unwrap_or_default().to_string_lossy().into_owned();
        return Err(Error::HashMismatch(name));
    }
    tokio::fs::rename(&part, dest).await?;
    Ok(())
}

async fn fetch(
    gate: &NetGate,
    src: &Source,
    part: &Path,
    mut have: u64,
    progress: &mut impl FnMut(Progress),
) -> Result<()> {
    let net = |e: reqwest::Error| Error::Network(e.without_url().to_string());
    let (client, url) = gate.client(&src.url, &src.hosts)?;
    let mut req = client.get(url).header(header::ACCEPT_ENCODING, "identity");
    if have > 0 {
        req = req.header(header::RANGE, format!("bytes={have}-"));
    }
    let resp = req.send().await.map_err(net)?.error_for_status().map_err(net)?;
    let resumed = resp.status() == StatusCode::PARTIAL_CONTENT
        && resp
            .headers()
            .get(header::CONTENT_RANGE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.starts_with(&format!("bytes {have}-")));
    if !resumed {
        have = 0;
    }
    let mut file =
        tokio::fs::OpenOptions::new().create(true).write(true).append(resumed).truncate(!resumed).open(part).await?;
    progress(Progress::Bytes(have));

    let mut body = resp.bytes_stream();
    while let Some(chunk) = body.next().await {
        // Khóa ngoại tuyến có hiệu lực ngay cả khi đang tải.
        if gate.is_offline() {
            file.flush().await?;
            return Err(Error::Offline);
        }
        let chunk = match chunk {
            Ok(c) => c,
            Err(e) => {
                file.flush().await?;
                return Err(net(e));
            }
        };
        have += chunk.len() as u64;
        if have > src.size {
            return Err(Error::Network("server sent more data than expected".into()));
        }
        file.write_all(&chunk).await?;
        progress(Progress::Bytes(have));
    }
    file.flush().await?;
    file.sync_all().await?;
    if have < src.size {
        return Err(Error::Network("connection closed early".into()));
    }
    Ok(())
}

async fn hash_blocking(path: PathBuf) -> Result<String> {
    tokio::task::spawn_blocking(move || sha256_file(&path)).await.map_err(|e| Error::InvalidFile(e.to_string()))?
}

pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buf)? {
            0 => break,
            n => hasher.update(&buf[..n]),
        }
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}
