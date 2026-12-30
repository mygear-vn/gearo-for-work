//! Nối máy chủ ở 127.0.0.1 ra ngoài qua ứng dụng mà người dùng đã tự cài: `tailscale` hoặc `cloudflared`.
//! Gearo không tải hay cài chúng, không đụng tới cấu hình có sẵn, và tắt phần của mình khi đóng nhóm.

use crate::documents::Scratch;
use crate::guard::Guard;
use gfw_core::{Error, Result};
use gfw_inference::llama::RUN_DIR_PREFIX;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;

pub(super) const PATIENCE: Duration = Duration::from_secs(45);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Route {
    /// Chỉ mở trên máy này, để xem trước.
    Local,
    /// Trong mạng riêng Tailscale. Không dùng Funnel, nên không ra Internet.
    Tailscale,
    /// Địa chỉ công khai tạm thời của Cloudflare.
    Cloudflare,
}

impl Route {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Tailscale => "tailscale",
            Self::Cloudflare => "cloudflare",
        }
    }

    /// Chỉ tìm ở những chỗ cài chuẩn, không theo PATH.
    fn program(self) -> Option<PathBuf> {
        let places: &[&str] = match self {
            Self::Local => &[],
            // Bản trong gói ứng dụng đứng trước: /usr/local/bin/tailscale trên macOS chỉ là một đoạn lệnh gọi lại nó.
            Self::Tailscale => &[
                "/Applications/Tailscale.app/Contents/MacOS/Tailscale",
                "/opt/homebrew/bin/tailscale",
                "/usr/local/bin/tailscale",
                "/usr/bin/tailscale",
                "C:\\Program Files\\Tailscale\\tailscale.exe",
            ],
            Self::Cloudflare => &[
                "/opt/homebrew/bin/cloudflared",
                "/usr/local/bin/cloudflared",
                "/usr/bin/cloudflared",
                "C:\\Program Files (x86)\\cloudflared\\cloudflared.exe",
                "C:\\Program Files\\cloudflared\\cloudflared.exe",
            ],
        };
        places.iter().map(PathBuf::from).find(|p| p.is_file())
    }
}

pub(super) fn available() -> Vec<Route> {
    [Route::Tailscale, Route::Cloudflare].into_iter().filter(|r| r.program().is_some()).collect()
}

/// Đường nối đang chạy. Bỏ nó đi là tắt tiến trình.
pub(super) struct Link {
    pub url: String,
    child: Child,
    lines: mpsc::Receiver<String>,
    _guard: Option<Guard>,
    _dir: Option<Scratch>,
}

impl Link {
    /// Đợi tới khi tiến trình nối tự thoát, tức là đường nối đã mất.
    pub async fn ended(&mut self) -> Error {
        let mut last = String::new();
        while let Some(line) = self.lines.recv().await {
            last = line;
        }
        let _ = self.child.wait().await;
        Error::Link(reason(&last))
    }
}

/// Dòng cuối của công cụ, cắt ngắn để hiện được trong thông báo.
fn reason(line: &str) -> String {
    let line = line.trim();
    if line.is_empty() { "disconnected".into() } else { line.chars().take(160).collect() }
}

pub(super) async fn start(route: Route, port: u16) -> Result<Link> {
    match route {
        Route::Tailscale => tailscale(port).await,
        Route::Cloudflare => cloudflare(port).await,
        Route::Local => Err(Error::Unsupported("local".into())),
    }
}

fn quiet(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    cmd
}

async fn read(from: impl AsyncRead + Unpin, to: mpsc::Sender<String>) {
    let mut lines = BufReader::new(from).lines();
    while let Ok(Some(line)) = lines.next_line().await {
        // Hàng đợi đầy vì không ai đọc thì bỏ bớt, không chặn tiến trình kia.
        let _ = to.try_send(line);
    }
}

fn follow(child: &mut Child) -> mpsc::Receiver<String> {
    let (tx, rx) = mpsc::channel(64);
    if let Some(out) = child.stdout.take() {
        tokio::spawn(read(out, tx.clone()));
    }
    if let Some(err) = child.stderr.take() {
        tokio::spawn(read(err, tx));
    }
    rx
}

fn watch(child: &Child, marker: &str) -> Option<Guard> {
    Guard::watch(&format!("{}\n{marker}", child.id()?))
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Tailnet {
    backend_state: String,
    cert_domains: Option<Vec<String>>,
    #[serde(rename = "Self")]
    this: Device,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Device {
    #[serde(rename = "DNSName")]
    dns_name: String,
}

/// Các cổng người dùng đã tự mở bằng `tailscale serve`, ở bất kỳ mức nào trong cấu hình.
fn taken(config: &serde_json::Value) -> Vec<u16> {
    match config {
        serde_json::Value::Object(map) => map
            .iter()
            .flat_map(|(k, v)| {
                let port = k.rsplit(':').next().and_then(|p| p.parse().ok());
                port.into_iter().chain(taken(v)).collect::<Vec<_>>()
            })
            .collect(),
        _ => vec![],
    }
}

async fn tailscale(port: u16) -> Result<Link> {
    let exe = Route::Tailscale.program().ok_or(Error::LinkMissing("Tailscale"))?;
    let status = quiet(&exe).args(["status", "--json", "--peers=false"]).output().await?;
    let net: Tailnet = serde_json::from_slice(&status.stdout).unwrap_or_default();
    let host = net.this.dns_name.trim_end_matches('.').to_string();
    if net.backend_state != "Running" || host.is_empty() {
        return Err(Error::TailscaleOff);
    }
    let serving = quiet(&exe).args(["serve", "status", "--json"]).output().await?;
    let used = taken(&serde_json::from_slice(&serving.stdout).unwrap_or_default());
    let out = [8765, 8766, 8767, 18765].into_iter().find(|p| !used.contains(p)).unwrap_or(18766);
    // Mạng chưa bật chứng chỉ HTTPS thì dùng HTTP: đường truyền vẫn được WireGuard mã hóa giữa hai máy.
    let https = net.cert_domains.is_some_and(|d| !d.is_empty());
    let (flag, scheme) = if https { ("--https", "https") } else { ("--http", "http") };
    let target = format!("http://127.0.0.1:{port}");
    // Không có --bg: cấu hình chỉ sống cùng tiến trình này, Tailscale tự bỏ khi nó thoát.
    let mut child = quiet(&exe).arg("serve").arg(format!("{flag}={out}")).arg(&target).spawn()?;
    let guard = watch(&child, &target);
    let mut lines = follow(&mut child);
    let mut last = String::new();
    while let Some(line) = lines.recv().await {
        // Tailscale in trang bật Serve khi quản trị viên chưa cho phép, rồi đứng đợi.
        if line.contains("login.tailscale.com") {
            return Err(Error::Link(reason(&line)));
        }
        if line.contains("://") && line.contains(&host) {
            let url = format!("{scheme}://{host}:{out}");
            return Ok(Link { url, child, lines, _guard: guard, _dir: None });
        }
        if !line.trim().is_empty() {
            last = line;
        }
    }
    Err(Error::Link(reason(&last)))
}

/// Địa chỉ `https://….trycloudflare.com` trong một dòng nhật ký của cloudflared.
fn quick_url(line: &str) -> Option<String> {
    let rest = &line[line.find("https://")? + 8..];
    let end = rest.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '.')).unwrap_or(rest.len());
    let host = &rest[..end];
    let name = host.strip_suffix(".trycloudflare.com")?;
    (!name.is_empty() && name != "api" && !name.contains('.')).then(|| format!("https://{host}"))
}

async fn cloudflare(port: u16) -> Result<Link> {
    let exe = Route::Cloudflare.program().ok_or(Error::LinkMissing("cloudflared"))?;
    // Thư mục riêng làm HOME, để không đọc tài khoản hay đường hầm có sẵn của người dùng.
    let dir = Scratch::new(&format!("{RUN_DIR_PREFIX}link"))?;
    let config = dir.0.join("config.yml");
    std::fs::write(&config, "no-autoupdate: true\n")?;
    let mut cmd = quiet(&exe);
    cmd.arg("tunnel").arg("--config").arg(&config).arg("--no-autoupdate");
    cmd.args(["--url", &format!("http://127.0.0.1:{port}")]);
    cmd.env_clear().env("HOME", &dir.0).env("TMPDIR", &dir.0).env("PATH", "/usr/bin:/bin").current_dir(&dir.0);
    #[cfg(windows)]
    if let Some(root) = std::env::var_os("SystemRoot") {
        cmd.env("SystemRoot", root).env("USERPROFILE", &dir.0);
    }
    let mut child = cmd.spawn()?;
    let guard = watch(&child, &dir.0.display().to_string());
    let mut lines = follow(&mut child);
    let (mut url, mut last) = (None, String::new());
    while let Some(line) = lines.recv().await {
        url = url.or_else(|| quick_url(&line));
        // Có địa chỉ rồi vẫn phải đợi đường hầm đăng ký xong, nếu không người đầu tiên vào sẽ gặp lỗi.
        if line.contains("Registered tunnel connection")
            && let Some(url) = url.take()
        {
            return Ok(Link { url, child, lines, _guard: guard, _dir: Some(dir) });
        }
        if line.contains("ERR") || last.is_empty() {
            last = line;
        }
    }
    Err(Error::Link(reason(&last)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_quick_tunnel_addresses_are_taken() {
        let line = "2026-03-06T12:00:00Z INF |  https://four-random-words-here.trycloudflare.com                |";
        assert_eq!(quick_url(line).as_deref(), Some("https://four-random-words-here.trycloudflare.com"));
        for bad in [
            "https://developers.cloudflare.com/x",
            "https://api.trycloudflare.com/tunnel",
            "https://a.b.trycloudflare.com",
            "trycloudflare.com",
        ] {
            assert!(quick_url(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn ports_already_served_are_left_alone() {
        let config = serde_json::json!({
            "TCP": {"443": {"HTTPS": true}},
            "Web": {"may.example.ts.net:8765": {"Handlers": {"/": {"Proxy": "http://127.0.0.1:3000"}}}},
            "Foreground": {"abc": {"TCP": {"8766": {"HTTP": true}}}}
        });
        let mut ports = taken(&config);
        ports.sort_unstable();
        assert_eq!(ports, [443, 8765, 8766]);
    }
}
