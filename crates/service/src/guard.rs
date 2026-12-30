//! Tắt engine khi tiến trình lõi biến mất đột ngột (bị giết, sập), vì lúc đó không mã nào của lõi kịp chạy.
//!
//! Lõi mở chính nó thêm một lần với `FLAG`. Bản đó chỉ chờ stdin đóng, mà hệ điều hành luôn đóng khi lõi
//! chết, rồi tắt đúng tiến trình được giao. Đường tắt bình thường không phụ thuộc vào nó.
//! Tiến trình nối mạng cho nhóm cũng được canh như vậy, để không còn đường vào khi ứng dụng đã mất.

use gfw_inference::llama::RUN_DIR_PREFIX;
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

const FLAG: &str = "--engine-guard";
static ENABLED: AtomicBool = AtomicBool::new(false);

/// Gọi ở dòng đầu của `main`. Trả `true` nghĩa là tiến trình này là bản canh và đã làm xong việc.
/// Chương trình không gọi hàm này thì không có bản canh, vì mở lại nó sẽ chạy cả chương trình.
#[must_use]
pub fn main() -> bool {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some(FLAG) {
        ENABLED.store(true, Ordering::Relaxed);
        return false;
    }
    if let Some(engine) = args.next() {
        let _ = std::io::stdin().read_to_end(&mut Vec::new());
        reap(&engine);
    }
    true
}

pub(crate) struct Guard(Child);

impl Guard {
    /// `engine` là nội dung file pid: số tiến trình và thư mục tạm của lần chạy đó.
    pub(crate) fn watch(engine: &str) -> Option<Self> {
        if !ENABLED.load(Ordering::Relaxed) {
            return None;
        }
        let mut cmd = Command::new(std::env::current_exe().ok()?);
        cmd.arg(FLAG).arg(engine).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
        // Nhóm riêng, để Ctrl+C ở terminal không tắt bản canh cùng lúc với lõi.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
        cmd.spawn().ok().map(Self)
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

/// Chỉ tắt tiến trình có dòng lệnh chứa đúng thư mục tạm (hoặc địa chỉ 127.0.0.1) của lần chạy đó, nên số tiến trình
/// bị hệ điều hành dùng lại cũng không làm tắt nhầm chương trình khác.
pub(crate) fn reap(engine: &str) -> bool {
    let Some((pid, run_dir)) = engine.split_once('\n') else { return false };
    let Ok(pid) = pid.parse::<u32>() else { return false };
    let ours = run_dir.contains(RUN_DIR_PREFIX);
    if !ours && !run_dir.starts_with("http://127.0.0.1:") {
        return false;
    }
    let Ok(mut sys) = System::new() else { return false };
    let pid = Pid::from_u32(pid);
    let want = ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, want);
    let killed =
        sys.process(pid).is_some_and(|p| p.cmd().iter().any(|a| a.to_string_lossy().contains(run_dir)) && p.kill());
    if ours {
        let _ = std::fs::remove_dir_all(run_dir);
    }
    killed
}
