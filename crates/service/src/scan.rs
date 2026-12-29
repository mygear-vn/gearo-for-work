//! Nhận dạng chữ trong bản quét và ảnh, và tiếng nói trong file ghi âm, trên macOS.
//!
//! `gearo-ocr` và `gearo-asr` (Swift, dùng Vision và Speech của macOS) nằm cạnh lõi trong app và chạy trong sandbox cho từng file:
//! không có mạng, chỉ đọc file đó. Mỗi trang hay đoạn xong là một dòng JSON trong file kết quả.

use crate::documents::{Scratch, real};
use crate::{Inner, lock};
use gfw_core::{Error, Result, private_dir};
use gfw_security::sandbox::{self, Spec};
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::{Duration, Instant};

const RESULT: &str = "pages.jsonl";
/// Lần đầu trên mỗi máy, macOS mất 1–2 phút chuẩn bị bộ nhận dạng rồi mới xong trang đầu.
const STALL: Duration = Duration::from_secs(300);
const POLL: Duration = Duration::from_millis(200);
/// Khi ổ đĩa gần đầy, bước chuẩn bị của macOS có lúc hỏng; chỉ mở tiến trình mới mới thử lại được.
const ATTEMPTS: usize = 3;
const OCR: &str = "gearo-ocr";
const ASR: &str = "gearo-asr";
/// Mã thoát chung của hai chương trình.
const UNREADABLE: i32 = 3;
const NO_VIETNAMESE: i32 = 4;

/// Với bản quét, tính theo trang; với ghi âm, tính theo giây.
#[derive(Deserialize)]
struct Line {
    page: u32,
    total: u32,
    #[serde(default)]
    end: u32,
    text: String,
}

/// Chữ của từng trang, và lỗi nếu chưa đọc hết.
pub(crate) type Scans = (Vec<(u32, String)>, Option<Error>);

fn helper(name: &str) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    // Bản release không nhận đường dẫn từ bên ngoài.
    #[cfg(debug_assertions)]
    if let Some(p) = std::env::var_os("GEARO_HELPERS") {
        return Some(Path::new(&p).join(name));
    }
    let p = std::env::current_exe().ok()?.with_file_name(name);
    p.is_file().then_some(p)
}

fn parse(raw: &[u8]) -> Vec<Line> {
    // Dòng cuối có thể đang ghi dở.
    raw.split_inclusive(|b| *b == b'\n')
        .filter(|l| l.ends_with(b"\n"))
        .filter_map(|l| serde_json::from_slice(l).ok())
        .collect()
}

impl Inner {
    /// Đọc `pages`, hoặc mọi trang nếu rỗng. Trang đã đọc được không mất khi các trang sau hỏng.
    pub(crate) async fn scan(&self, path: &Path, pages: &[u32]) -> Scans {
        // Hai tiến trình cùng chuẩn bị bộ nhận dạng thì cả hai đều chậm.
        let _turn = self.scanning.lock().await;
        let mut done: Vec<(u32, String)> = vec![];
        let mut left = pages.to_vec();
        let mut error = None;
        for _ in 0..ATTEMPTS {
            let (lines, result) = match self.recognize(OCR, path, &left, done.len()).await {
                Ok(r) => r,
                Err(e) => (vec![], Err(e)),
            };
            if left.is_empty()
                && let Some(first) = lines.first()
            {
                left = (1..=first.total).collect();
            }
            left.retain(|n| !lines.iter().any(|l| l.page == *n));
            done.extend(lines.into_iter().map(|l| (l.page, l.text)));
            error = result.err();
            if !matches!(error, Some(Error::ScanFailed)) {
                break;
            }
        }
        lock(&self.live).reading_page = None;
        (self.wake)();
        if done.is_empty() {
            return (done, error);
        }
        (done, error.map(|_| Error::ScanIncomplete(left.len())))
    }

    /// Chữ của từng đoạn ghi âm theo giây bắt đầu, và lỗi nếu chưa nghe hết.
    pub(crate) async fn listen(&self, path: &Path) -> Scans {
        let _turn = self.scanning.lock().await;
        let (lines, result) = match self.recognize(ASR, path, &[], 0).await {
            Ok(r) => r,
            Err(e) => (vec![], Err(e)),
        };
        lock(&self.live).reading_time = None;
        (self.wake)();
        let error = result.err().map(|e| match (e, lines.last()) {
            (Error::ScanFailed, Some(l)) => Error::SpeechIncomplete(l.end),
            (Error::ScanFailed, None) => Error::SpeechFailed,
            (Error::ScanUnavailable, _) => Error::SpeechUnavailable,
            (e, _) => e,
        });
        (lines.into_iter().map(|l| (l.page, l.text)).collect(), error)
    }

    async fn recognize(
        &self,
        name: &str,
        path: &Path,
        pages: &[u32],
        before: usize,
    ) -> Result<(Vec<Line>, Result<()>)> {
        let exe = real(&helper(name).ok_or(Error::ScanUnavailable)?)?;
        let cache = self.paths.scan_cache();
        private_dir(&cache)?;
        let cache = real(&cache)?;
        let dir = Scratch::new("gfw-scan")?;
        let out = dir.0.join(RESULT);
        std::fs::write(&out, "")?;
        let (mut cmd, _) = sandbox::command(&Spec {
            exe: &exe,
            engine_dir: exe.parent().unwrap_or(&exe),
            files: &[path],
            run_dir: &dir.0,
            cache: Some(&cache),
            socket: Some(&dir.0),
        });
        cmd.arg(path).arg(&out);
        if !pages.is_empty() {
            cmd.arg(pages.iter().map(u32::to_string).collect::<Vec<_>>().join(","));
        }
        // Vision để bộ đệm trong thư mục người dùng; trỏ nó về thư mục riêng để khỏi mở quyền đọc thư mục thật.
        cmd.env_clear().env("TMPDIR", &dir.0).env("CFFIXED_USER_HOME", &cache).current_dir(&dir.0);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).kill_on_drop(true);
        let mut child = cmd.spawn()?;
        let (mut seen, mut since) = (usize::MAX, Instant::now());
        let status = loop {
            if let Ok(status) = tokio::time::timeout(POLL, child.wait()).await {
                break status?;
            }
            let size = std::fs::metadata(&out)?.len();
            if size > gfw_documents::MAX_TEXT as u64 * 2 {
                return Err(Error::DocumentTooLarge);
            }
            let raw = std::fs::read(&out)?;
            let n = raw.iter().filter(|b| **b == b'\n').count();
            if n != seen {
                (seen, since) = (n, Instant::now());
                let lines = parse(&raw);
                self.live(|l| {
                    if name == ASR {
                        l.reading_time = Some(lines.last().map_or((0, 0), |l| (l.end, l.total)));
                    } else {
                        let total = lines.first().map_or(pages.len(), |l| l.total as usize);
                        l.reading_page = Some((before + n, before + total));
                    }
                });
            } else if since.elapsed() > STALL {
                return Ok((parse(&raw), Err(Error::ScanFailed)));
            }
        };
        let result = match status.code() {
            Some(0) => Ok(()),
            Some(UNREADABLE) => Err(Error::InvalidFile("the file could not be read".into())),
            Some(NO_VIETNAMESE) => Err(Error::ScanUnavailable),
            _ => Err(Error::ScanFailed),
        };
        Ok((parse(&std::fs::read(&out)?), result))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_written_and_broken_lines_are_skipped() {
        let raw = "{\"page\":2,\"total\":3,\"text\":\"Đơn giá\"}\nhỏng\n{\"page\":3,\"total\":3,\"te";
        let lines = parse(raw.as_bytes());
        assert_eq!(lines.len(), 1);
        assert_eq!((lines[0].page, lines[0].total, lines[0].text.as_str()), (2, 3, "Đơn giá"));
    }
}
