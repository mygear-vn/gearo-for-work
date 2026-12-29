//! Chạy engine với quyền tối thiểu. Trên macOS, kernel chặn mọi kết nối IP của tiến trình con,
//! chặn đọc thư mục người dùng ngoài model và engine, và chặn ghi ngoài thư mục tạm riêng.

use std::path::Path;
use tokio::process::Command;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Isolation {
    /// Kernel chặn mạng và giới hạn file.
    Enforced,
    /// Chưa có sandbox trên nền tảng này; engine chỉ nghe Unix socket riêng tư,
    /// hoặc cổng loopback có khóa trên Windows.
    SocketOnly,
}

pub struct Spec<'a> {
    pub exe: &'a Path,
    pub engine_dir: &'a Path,
    /// Các file dữ liệu tiến trình con được đọc.
    pub files: &'a [&'a Path],
    pub run_dir: &'a Path,
    /// Thư mục đệm riêng, được đọc và ghi, giữ lại giữa các lần chạy.
    pub cache: Option<&'a Path>,
    /// `None` khi engine nghe trên một cổng loopback thay cho Unix socket.
    pub socket: Option<&'a Path>,
}

#[cfg(target_os = "macos")]
const PROFILE: &str = r#"(version 1)
(allow default)
(deny network*)
(deny process-exec*)
(allow process-exec* (literal (param "EXE")))
(deny file-write*)
(allow file-write* (subpath (param "RUN")) (literal "/dev/null") (subpath (param "SHADERS")))
(deny file-read-data (subpath "/Users") (subpath "/Volumes"))
(allow file-read-data (subpath (param "ENGINE")))
"#;

#[cfg(target_os = "macos")]
const SOCKET_RULE: &str = "(allow network* (local unix-socket (path-literal (param \"SOCKET\"))))\n";
/// Chỉ nhận kết nối tới; engine vẫn không gọi đi đâu được.
#[cfg(target_os = "macos")]
const PORT_RULE: &str = "(allow network-bind network-inbound (local ip \"localhost:*\"))\n";

/// Cache shader Metal của người dùng. Không ghi được vào đây thì mỗi lần mở engine
/// phải biên dịch lại shader, mất hơn 10 giây trên M1.
#[cfg(target_os = "macos")]
fn shader_cache() -> std::path::PathBuf {
    // TMPDIR là <gốc>/T/, cache là <gốc>/C/.
    let tmp = std::env::temp_dir();
    let tmp = tmp.canonicalize().unwrap_or(tmp);
    tmp.parent().unwrap_or(&tmp).join("C/com.apple.metal")
}

/// Mọi đường dẫn trong `spec` phải là đường dẫn thật (đã canonicalize), nếu không luật sẽ không khớp.
pub fn command(spec: &Spec) -> (Command, Isolation) {
    #[cfg(target_os = "macos")]
    {
        let mut cmd = Command::new("/usr/bin/sandbox-exec");
        let mut rules = String::from(PROFILE);
        rules += if spec.socket.is_some() { SOCKET_RULE } else { PORT_RULE };
        let mut define = |key: &str, path: &Path| {
            let mut arg = std::ffi::OsString::from(format!("{key}="));
            arg.push(path);
            cmd.arg("-D").arg(arg);
        };
        for (key, path) in [
            ("SOCKET", spec.socket.unwrap_or(spec.run_dir)),
            ("EXE", spec.exe),
            ("RUN", spec.run_dir),
            ("ENGINE", spec.engine_dir),
            ("SHADERS", &shader_cache()),
        ] {
            define(key, path);
        }
        for (i, path) in spec.files.iter().enumerate() {
            define(&format!("FILE{i}"), path);
            rules += &format!("(allow file-read-data (literal (param \"FILE{i}\")))\n");
        }
        if let Some(cache) = spec.cache {
            define("CACHE", cache);
            rules += "(allow file-read-data file-write* (subpath (param \"CACHE\")))\n";
        }
        cmd.arg("-p").arg(rules).arg(spec.exe);
        (cmd, Isolation::Enforced)
    }
    #[cfg(not(target_os = "macos"))]
    {
        (Command::new(spec.exe), Isolation::SocketOnly)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    async fn run(exe: &str, args: &[&str], run_dir: &Path) -> std::process::Output {
        let socket = run_dir.join("e.sock");
        let spec = Spec {
            exe: Path::new(exe),
            engine_dir: Path::new("/usr/lib"),
            files: &[],
            run_dir,
            cache: None,
            socket: Some(&socket),
        };
        command(&spec).0.args(args).output().await.unwrap()
    }

    fn run_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("gfw-sb-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d.canonicalize().unwrap()
    }

    #[tokio::test]
    async fn network_is_blocked_even_on_loopback() {
        let dir = run_dir("net");
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port().to_string();
        let args = ["-z", "-w", "2", "127.0.0.1", port.as_str()];
        let free = Command::new("/usr/bin/nc").args(args).output().await.unwrap();
        assert!(free.status.success(), "đối chứng: ngoài sandbox phải kết nối được");
        assert!(!run("/usr/bin/nc", &args, &dir).await.status.success());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn files_outside_the_grant_are_blocked() {
        let dir = run_dir("fs");
        let home = std::env::var("HOME").unwrap();
        assert!(!run("/bin/ls", &[&home], &dir).await.status.success());
        let outside = std::env::temp_dir().join(format!("gfw-escape-{}", std::process::id()));
        assert!(!run("/usr/bin/touch", &[outside.to_str().unwrap()], &dir).await.status.success());
        assert!(!outside.exists());
        let inside = dir.join("ok");
        assert!(run("/usr/bin/touch", &[inside.to_str().unwrap()], &dir).await.status.success());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test]
    async fn other_programs_cannot_be_started() {
        let dir = run_dir("exec");
        assert!(!run("/usr/bin/env", &["/bin/echo", "x"], &dir).await.status.success());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
