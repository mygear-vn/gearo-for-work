//! Một lượt trả lời: bật engine nếu cần, cắt lịch sử cho vừa ngữ cảnh, stream và lưu.

use crate::documents::{RULES, with_passages};
use crate::{Engine, Inner, guard, lock};
use gfw_core::{Error, Result};
use gfw_inference::chat::{Ask, Delta, Outcome, Turn};
use gfw_inference::llama::{LlamaServer, Load};
use gfw_models::catalog;
use gfw_storage::{Metrics, ModelRecord, Passage, Role, Status};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

pub(crate) const SYSTEM_HEAD: &str = "Bạn là Gearo, trợ lý công việc chạy ngay trên máy của người dùng.";
const SYSTEM: &str = "Bạn là Gearo, trợ lý công việc chạy ngay trên máy của người dùng. \
Trả lời bằng ngôn ngữ người dùng đang viết, rõ ràng và đi thẳng vào việc. \
Bạn không truy cập được Internet, file hay ứng dụng nào trên máy; nếu cần dữ liệu, hãy đề nghị người dùng dán vào. \
Khi không chắc hoặc không biết, hãy nói rõ, không tự đặt ra số liệu hay nguồn.";

/// Token định dạng quanh mỗi lượt (vai trò, dấu mở và đóng).
pub(crate) const TURN_OVERHEAD: usize = 12;

impl Inner {
    pub(crate) async fn run_generation(
        &self,
        conversation: &str,
        message_id: i64,
        model: &ModelRecord,
        cancel: CancellationToken,
    ) {
        let result = tokio::select! {
            r = self.answer(conversation, message_id, model) => r,
            () = cancel.cancelled() => Err(Error::Cancelled),
        };
        let text = lock(&self.live).generation.as_ref().map(|g| g.text.clone()).unwrap_or_default();
        let (status, metrics, error) = match result {
            Ok((truncated, m)) => (if truncated { Status::Truncated } else { Status::Done }, Some(m), None),
            Err(Error::Cancelled) => (Status::Stopped, None, None),
            Err(e) => (Status::Interrupted, None, Some(e)),
        };
        let saved = self.storage.update_message(message_id, &text, status, metrics);
        let mut error = error.or(saved.err());
        if let Some(e) = &error {
            self.audit("generation.failed", &e.to_string());
        }
        // Lỗi của thành viên chỉ thành viên đó thấy, không hiện lên màn hình của chủ máy.
        if lock(&self.live).generation.as_ref().is_some_and(|g| g.member.is_some())
            && let Some(e) = error.take()
        {
            lock(&self.failures).insert(conversation.into(), Arc::new(e));
        }
        // Hủy khi đang nạp model: future bị bỏ nên engine đã tắt, trạng thái phải theo kịp.
        let loaded = self.engine.try_lock().is_ok_and(|g| g.is_some());
        self.live(|l| {
            l.generation = None;
            l.revision += 1;
            if !loaded {
                l.engine = Engine::Stopped;
            }
            if let Some(e) = error {
                l.error = Some(Arc::new(e));
            }
        });
    }

    async fn answer(&self, conversation: &str, message_id: i64, model: &ModelRecord) -> Result<(bool, Metrics)> {
        let settings = lock(&self.settings).clone();
        let mut guard = self.engine.lock().await;
        let context = settings.context_tokens.min(model.context_max);
        let reusable = match guard.as_mut() {
            Some(s) => s.model == model.path && s.requested_context == context && s.exit_error().await.is_none(),
            None => false,
        };
        if !reusable {
            // Tắt engine cũ trước khi nạp cái mới để không giữ hai model trong RAM.
            *guard = None;
            *guard = Some(self.load(model, context).await?);
        }
        let Some(server) = guard.as_mut() else { return Err(Error::EngineMissing) };
        self.live(|l| {
            l.engine = Engine::Ready {
                model: server.model.clone(),
                context: server.context,
                isolation: server.isolation,
                gpu_layers: server.gpu_layers,
            }
        });

        let result = self.respond(server, conversation, message_id, settings.thinking).await;
        if matches!(result, Err(Error::EngineExited(_) | Error::OutOfMemory(_))) {
            *guard = None;
        }
        let outcome = result?;
        let first_token = lock(&self.live).generation.as_ref().and_then(|g| g.first_token).unwrap_or_default();
        let metrics = Metrics {
            tokens: outcome.tokens,
            tokens_per_sec: outcome.tokens_per_sec,
            first_token_ms: first_token.as_millis() as u32,
        };
        Ok((outcome.truncated, metrics))
    }

    async fn respond(
        &self,
        server: &mut LlamaServer,
        conversation: &str,
        message_id: i64,
        thinking: bool,
    ) -> Result<Outcome> {
        let mut history = self.storage.messages(conversation)?;
        history.retain(|m| m.id < message_id);
        // Câu nói thêm sau một công cụ ("ngắn hơn nữa") vẫn là việc đó, không phải câu hỏi về tài liệu.
        let rule = history.iter().rev().find_map(|m| m.rule.clone());
        let asked = history.pop();
        let request = asked.as_ref().map(|m| m.content.clone()).unwrap_or_default();
        // Chỉ lượt đầu của công cụ mới có văn bản gốc để đối chiếu.
        let first = asked.as_ref().is_some_and(|m| m.rule.is_some());
        let member = self.storage.member_of(conversation)?;
        let minutes = asked.and_then(|m| Some((m.recording?, m.content)));
        let workspace = self.storage.workspace_of(conversation)?;
        let folder = self.storage.workspaces()?.into_iter().find(|w| w.id == workspace).and_then(|w| w.folder);
        // Thành viên trong nhóm không bao giờ chạm được vào thư mục trên máy chủ.
        let folder = folder.filter(|_| member.is_none() && rule.is_none());
        let (turns, used, dropped) = if let Some((recording, request)) = minutes {
            let (turns, used) = self.minutes(server, conversation, message_id, &recording, &request).await?;
            (turns, used, 0)
        } else if let Some(folder) = folder {
            return self.work_in_folder(server, conversation, message_id, &folder, thinking).await;
        } else {
            let passages = match &rule {
                Some(_) => None,
                None => self.passages(server, conversation, message_id, member.is_some()).await?,
            };
            if let Some(p) = &passages {
                self.storage.set_sources(message_id, p)?;
                self.live(|l| l.revision += 1);
            }
            self.fit_context(server, conversation, message_id, passages.as_deref(), rule.as_deref()).await?
        };
        self.live(|l| {
            if let Some(g) = &mut l.generation {
                g.dropped = dropped;
            }
        });
        let max_tokens = server.context.saturating_sub(used).max(1);
        let outcome = self.speak(server, message_id, Ask { turns: &turns, max_tokens, thinking, tools: None }).await?;
        if let Some(rule) = rule.filter(|_| first && !outcome.truncated) {
            self.live(|l| {
                if let Some(g) = &mut l.generation
                    && let Some(more) = crate::tools::afterword(&rule, &request, &g.text)
                {
                    g.text += "\n\n";
                    g.text += &more;
                }
            });
        }
        Ok(outcome)
    }

    /// Hỏi model và đưa chữ ra màn hình dần. Chữ của lượt sau nối tiếp lượt trước thành đoạn mới.
    pub(crate) async fn speak(&self, server: &mut LlamaServer, message_id: i64, ask: Ask<'_>) -> Result<Outcome> {
        let started = Instant::now();
        let mut saved = Instant::now();
        let mut fresh = true;
        server
            .ask(ask, |d| {
                let mut snapshot = None;
                self.live(|l| {
                    let Some(g) = &mut l.generation else { return };
                    g.first_token.get_or_insert_with(|| started.elapsed());
                    match d {
                        Delta::Thinking => g.thinking = true,
                        Delta::Text(t) => {
                            g.thinking = false;
                            // Chỉ được nối thêm: `bus` nhớ đã gửi tới byte nào.
                            let t = if fresh { t.trim_start() } else { &t };
                            if t.is_empty() {
                                return;
                            }
                            if std::mem::take(&mut fresh) && !g.text.is_empty() {
                                g.text += "\n\n";
                            }
                            g.text += t;
                            // Lưu dần để mất điện hay crash không làm mất câu trả lời.
                            if saved.elapsed() >= Duration::from_secs(1) {
                                snapshot = Some(g.text.clone());
                            }
                        }
                    }
                });
                if let Some(text) = snapshot {
                    saved = Instant::now();
                    let _ = self.storage.update_message(message_id, &text, Status::Streaming, None);
                }
            })
            .await
    }

    async fn load(&self, model: &ModelRecord, context: u32) -> Result<LlamaServer> {
        self.live(|l| l.engine = Engine::Loading);
        let exe = self.engine_exe().ok_or(Error::EngineMissing)?;
        let entry = catalog().model(&model.id);
        let beside = |file: &str| model.path.with_file_name(file);
        let mut load = Load {
            model: &model.path,
            parts: entry.into_iter().flat_map(|e| &e.parts).map(|p| beside(&p.file)).collect(),
            draft: entry.and_then(|e| e.draft.as_ref()).map(|p| beside(&p.file)).filter(|p| p.is_file()),
            context,
        };
        let watch = |pid: u32, run_dir: &std::path::Path| {
            let engine = format!("{pid}\n{}", run_dir.display());
            *lock(&self.guard) = guard::Guard::watch(&engine);
            let _ = std::fs::write(self.pid_file(), engine);
        };
        let mut started = LlamaServer::start(&exe, &load, watch).await;
        // Phần tăng tốc hỏng hay không đủ chỗ thì vẫn trả lời được, chỉ chậm hơn.
        if let (Err(e), Some(_)) = (&started, load.draft.take()) {
            self.audit("engine.draft_skipped", &format!("{}: {e}", model.name));
            started = LlamaServer::start(&exe, &load, watch).await;
        }
        let server = started?;
        self.audit("engine.started", &format!("{} isolation={:?}", model.name, server.isolation));
        Ok(server)
    }

    /// Giữ các tin mới nhất vừa ngữ cảnh, chừa chỗ cho câu trả lời.
    async fn fit_context(
        &self,
        server: &LlamaServer,
        conversation: &str,
        upto: i64,
        passages: Option<&[Passage]>,
        rule: Option<&str>,
    ) -> Result<(Vec<Turn>, usize, usize)> {
        let history: Vec<_> =
            self.storage.messages(conversation)?.into_iter().filter(|m| m.id < upto && !m.content.is_empty()).collect();
        let limit = server.context - (server.context / 4).min(1024);
        let extra = rule.or(passages.map(|_| RULES));
        let system = extra.map_or_else(|| SYSTEM.to_string(), |e| format!("{SYSTEM}\n\n{e}"));
        let mut used = server.count_tokens(&system).await? + TURN_OVERHEAD;
        let mut turns = Vec::new();
        for (i, m) in history.iter().rev().enumerate() {
            let content = match passages {
                // Chỉ câu hỏi đang trả lời mới mang theo đoạn trích.
                Some(p) if i == 0 => with_passages(&m.content, p),
                _ => m.content.clone(),
            };
            let need = server.count_tokens(&content).await? + TURN_OVERHEAD;
            if used + need > limit {
                if i == 0 {
                    return Err(Error::ContextFull { need, limit: limit - used });
                }
                break;
            }
            used += need;
            let role = if m.role == Role::User { "user" } else { "assistant" };
            turns.push(Turn::new(role, content));
        }
        // Lịch sử gửi đi phải bắt đầu bằng lượt của người dùng.
        while turns.last().is_some_and(|t| t.role == "assistant") {
            turns.pop();
        }
        let dropped = history.len() - turns.len();
        turns.push(Turn::new("system", system));
        turns.reverse();
        Ok((turns, used, dropped))
    }
}
