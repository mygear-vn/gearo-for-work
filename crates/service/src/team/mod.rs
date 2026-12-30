//! Mở Gearo cho đồng nghiệp: một trang web nhỏ do chính lõi phục vụ.
//!
//! - Tắt theo mặc định, và luôn tắt khi mở lại ứng dụng. Chủ máy phải tự bật.
//! - Máy chủ chỉ nghe ở 127.0.0.1. Người ở máy khác vào được là nhờ Tailscale hoặc Cloudflare chuyển tiếp.
//! - Mỗi thành viên có mã riêng, chỉ lưu bản băm. Thành viên chỉ thấy trò chuyện của mình và các không gian được chia sẻ.

mod http;
mod link;

use crate::{Inner, Service, lock};
use gfw_core::{Error, Result};
use gfw_storage::{Member, ModelRecord};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub use link::Route;

#[derive(Clone, Debug, Default)]
pub enum TeamPhase {
    #[default]
    Off,
    Starting,
    /// Địa chỉ gửi cho đồng nghiệp.
    Ready(String),
    Failed(Arc<Error>),
}

impl PartialEq for TeamPhase {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Ready(a), Self::Ready(b)) => a == b,
            (Self::Failed(a), Self::Failed(b)) => Arc::ptr_eq(a, b),
            (a, b) => std::mem::discriminant(a) == std::mem::discriminant(b),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Team {
    pub route: Option<Route>,
    pub phase: TeamPhase,
    /// Các đường nối có ứng dụng cần thiết trên máy này.
    pub available: Vec<Route>,
}

/// Bỏ các chữ dễ đọc nhầm: không có i, l, o, u.
const ALPHABET: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
const CODE_LEN: usize = 24;

/// Mã 24 ký tự, 120 bit lấy từ hai UUID v4 băm lại.
fn new_code() -> String {
    let seed = [*uuid::Uuid::new_v4().as_bytes(), *uuid::Uuid::new_v4().as_bytes()].concat();
    let hash = Sha256::digest(seed);
    let letters: Vec<u8> = hash.iter().take(CODE_LEN).map(|b| ALPHABET[usize::from(b % 32)]).collect();
    letters.chunks(4).map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("-")
}

/// Người gõ tay hay thêm khoảng trắng, viết hoa hoặc nhầm O với 0.
fn hash_code(code: &str) -> Option<String> {
    let clean: String = code
        .trim()
        .chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| match c.to_ascii_lowercase() {
            'o' => '0',
            'i' | 'l' => '1',
            c => c,
        })
        .collect();
    let known = clean.len() == CODE_LEN && clean.bytes().all(|b| ALPHABET.contains(&b));
    known.then(|| crate::files::digest(clean.as_bytes()))
}

/// Lời mời vừa tạo. Mã chỉ có ở đây một lần, sau đó không lấy lại được.
#[derive(Clone, Debug, PartialEq)]
pub struct Invite {
    pub name: String,
    pub code: String,
}

impl Service {
    /// Bật với một đường nối, hoặc `None` để tắt.
    pub fn open_team(&self, route: Option<Route>) -> Result<()> {
        self.close_team();
        let Some(route) = route else { return Ok(()) };
        // Chỉ dùng trên máy này thì không có gì đi ra ngoài.
        if route != Route::Local && self.inner.gate.is_offline() {
            return Err(Error::TeamOffline);
        }
        let cancel = CancellationToken::new();
        *lock(&self.inner.team) = Some(cancel.clone());
        self.inner.live(|l| (l.team.route, l.team.phase) = (Some(route), TeamPhase::Starting));
        self.inner.audit("team.opened", route.name());
        self.spawn(|s| async move {
            let result = tokio::select! {
                r = s.host_team(route, &cancel) => r,
                () = cancel.cancelled() => return,
            };
            if let Err(e) = result {
                cancel.cancel();
                s.audit("team.failed", &e.to_string());
                s.live(|l| l.team.phase = TeamPhase::Failed(Arc::new(e)));
            }
        });
        Ok(())
    }

    pub fn close_team(&self) {
        let open = lock(&self.inner.team).take();
        let Some(cancel) = open else { return };
        cancel.cancel();
        self.inner.stop_where(|_, member| member.is_some());
        self.inner.audit("team.closed", "");
        self.inner.live(|l| (l.team.route, l.team.phase) = (None, TeamPhase::Off));
    }

    /// Xem lại ứng dụng nối mạng nào đã cài.
    pub fn find_links(&self) {
        self.inner.live(|l| l.team.available = link::available());
    }

    pub fn members(&self) -> Result<Vec<Member>> {
        self.inner.storage.members()
    }

    pub fn add_member(&self, name: &str) -> Result<Invite> {
        let name = crate::office::short(name, 60);
        if name.is_empty() {
            return Err(Error::FieldMissing(self.settings().lang.pick("Tên", "Name").into()));
        }
        let code = new_code();
        self.inner.storage.add_member(&name, &hash_code(&code).unwrap_or_default())?;
        self.inner.audit("member.added", &name);
        self.changed()?;
        Ok(Invite { name, code })
    }

    /// Cấp mã mới khi mã cũ bị lộ hoặc thất lạc. Mã cũ và mọi máy đang vào bằng mã đó mất quyền ngay.
    pub fn renew_code(&self, id: &str) -> Result<Invite> {
        let member = self.members()?.into_iter().find(|m| m.id == id);
        let name = member.map(|m| m.name).ok_or_else(|| Error::Unsupported(id.into()))?;
        let code = new_code();
        self.inner.storage.set_member_code(id, &hash_code(&code).unwrap_or_default())?;
        self.inner.audit("member.code_renewed", &name);
        Ok(Invite { name, code })
    }

    pub fn delete_member(&self, id: &str) -> Result<()> {
        let Some(m) = self.members()?.into_iter().find(|m| m.id == id) else { return Ok(()) };
        self.inner.stop_where(|_, member| member.is_some_and(|m| m.id == id));
        self.inner.storage.delete_member(id)?;
        self.inner.audit("member.removed", &m.name);
        self.changed()
    }

    pub fn share_workspace(&self, id: &str, on: bool) -> Result<()> {
        let all = self.inner.storage.workspaces()?;
        let Some(w) = all.iter().find(|w| w.id == id) else { return Ok(()) };
        self.inner.storage.share_workspace(id, on)?;
        if !on {
            let in_it = |c: &str| self.inner.storage.workspace_of(c).is_ok_and(|w| w == id);
            self.inner.stop_where(|c, member| member.is_some() && in_it(c));
        }
        self.inner.audit(if on { "workspace.shared" } else { "workspace.unshared" }, &w.name);
        self.changed()
    }
}

impl Inner {
    fn model_for_team(&self) -> Result<ModelRecord> {
        let id = lock(&self.settings).active_model.clone();
        let model = self.storage.models()?.into_iter().find(|m| Some(&m.id) == id.as_ref());
        model.filter(|_| self.engine_exe().is_some()).ok_or(Error::HostNotReady)
    }

    /// Gọi thử chính địa chỉ sắp đưa cho mọi người. cloudflared báo đã nối không có nghĩa là tên miền đã chạy.
    async fn reachable(&self, url: &str) -> Result<()> {
        let host = url.trim_start_matches("https://").to_string();
        // Hỏi tên miền quá sớm thì máy nhớ câu trả lời "không có" thêm một phút.
        let mut pause = Duration::from_secs(6);
        for _ in 0..8 {
            tokio::time::sleep(pause).await;
            pause = Duration::from_secs(15);
            let (client, at) = self.gate.client(&format!("{url}/api/me"), std::slice::from_ref(&host))?;
            if client.get(at).send().await.is_ok_and(|r| r.status() == 401) {
                return Ok(());
            }
        }
        Err(Error::TunnelUnreachable)
    }

    /// Chạy tới khi đường nối hỏng. Bị hủy thì máy chủ và tiến trình nối đều dừng theo.
    async fn host_team(self: &Arc<Self>, route: Route, cancel: &CancellationToken) -> Result<()> {
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).await?;
        let port = listener.local_addr()?.port();
        let gate = Arc::new(http::Gate::new(port));
        self.handle.spawn(http::serve(self.clone(), listener, gate.clone(), cancel.clone()));
        if route == Route::Local {
            self.live(|l| l.team.phase = TeamPhase::Ready(format!("http://127.0.0.1:{port}")));
            return std::future::pending().await;
        }
        let mut link = tokio::time::timeout(link::PATIENCE, link::start(route, port))
            .await
            .map_err(|_| Error::Link("timeout".into()))??;
        gate.allow(&link.url);
        if route == Route::Cloudflare {
            let url = link.url.clone();
            tokio::select! {
                r = self.reachable(&url) => r?,
                e = link.ended() => return Err(e),
            }
        }
        self.audit("team.connected", &link.url);
        self.live(|l| l.team.phase = TeamPhase::Ready(link.url.clone()));
        Err(link.ended().await)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_unique_and_forgiving_to_type() {
        let code = new_code();
        assert_eq!((code.len(), code.matches('-').count()), (29, 5));
        assert_ne!(code, new_code());
        let hash = hash_code(&code).unwrap();
        assert_eq!(hash_code(&format!(" {} ", code.to_uppercase().replace('-', " "))).unwrap(), hash);
        assert_eq!(hash_code(&code.replace('0', "O").replace('1', "l")).unwrap(), hash);
        for bad in ["", "abc", &code[1..], &format!("{code}a"), &code.replace(&code[..1], "%")] {
            assert!(hash_code(bad).is_none(), "{bad}");
        }
    }
}
