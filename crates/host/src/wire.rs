//! Đổi sự kiện của service thành JSON cho giao diện native. Viết tay để dạng dữ liệu gửi đi
//! không đổi theo khi kiểu bên trong thay đổi. Dữ liệu gửi kèm câu chữ đã theo ngôn ngữ đang chọn.

use gfw_core::{Lang, Settings, bytes, ram};
use gfw_service::bus::{Event, Status};
use gfw_service::compare::Difference;
use gfw_service::documents::{cites, is_recording, place_text};
use gfw_service::models::hardware::Hardware;
use gfw_service::models::select::{Fit, fit, fit_file};
use gfw_service::models::{Source, catalog};
use gfw_service::tables;
use gfw_service::text::{backend_note, engine_text, fit_note, machine, problem_text};
use gfw_service::tools;
use gfw_service::{Engine, Message, ModelRecord, Passage, Phase, Role, Status as Saved, StepState, Transfer};
use gfw_service::{Route, Team, TeamPhase};
use serde_json::{Value, json};

/// Nhớ những gì cần để diễn đạt sự kiện sau.
#[derive(Default)]
pub struct View {
    settings: Settings,
    status: Option<Box<Status>>,
}

impl View {
    pub fn encode(&mut self, event: Event) -> Value {
        let lang = self.settings.lang;
        match event {
            Event::Settings(s) => {
                self.settings = s;
                let s = &self.settings;
                // Đổi ngôn ngữ hay ngữ cảnh làm câu chữ và mức hợp máy đổi theo.
                let status = self.status.as_deref().map(|st| status(st, s));
                json!({
                    "type": "settings",
                    "tools": tools::TOOLS.iter().map(|t| t.describe(s.lang)).collect::<Vec<_>>(),
                    "lang": s.lang, "theme": s.theme, "uiScale": s.ui_scale,
                    "offlineLock": s.offline_lock, "contextTokens": s.context_tokens, "thinking": s.thinking,
                    "activeModel": s.active_model, "workspace": s.workspace, "useDocuments": s.use_documents,
                    "status": status,
                })
            }
            Event::Status(st) => {
                let v = json!({"type": "status", "status": status(&st, &self.settings)});
                self.status = Some(st);
                v
            }
            Event::Library { workspaces, documents, conversations, models, tasks, templates, members } => json!({
                "type": "library",
                "workspaces": workspaces.iter().map(|w| json!({
                    "id": w.id, "name": w.name, "folder": w.folder, "shared": w.shared,
                })).collect::<Vec<_>>(),
                "documents": documents.iter().map(|d| json!({
                    "id": d.id, "name": d.name, "path": d.path, "chunks": d.chunks, "size": bytes(d.size),
                    "recording": is_recording(&d.path),
                })).collect::<Vec<_>>(),
                "conversations": conversations.iter().map(|c| json!({"id": c.id, "title": c.title})).collect::<Vec<_>>(),
                "models": models.iter().map(|m| installed(m, lang)).collect::<Vec<_>>(),
                "tasks": tasks.iter().map(|t| json!({
                    "id": t.id, "title": t.title, "assignee": t.assignee, "due": t.due, "done": t.done, "author": t.author,
                })).collect::<Vec<_>>(),
                "templates": templates.iter().map(|t| json!({
                    "id": t.id, "name": t.name, "body": t.body, "blanks": tools::blanks(&t.body),
                })).collect::<Vec<_>>(),
                "members": members.iter().map(|m| json!({"id": m.id, "name": m.name, "seen": m.seen})).collect::<Vec<_>>(),
            }),
            Event::Comparison { pair, old_name, new_name, found } => json!({
                "type": "comparison", "old": pair.old, "new": pair.new, "oldName": old_name, "newName": new_name,
                "same": found.same, "differences": found.differences.iter().map(difference).collect::<Vec<_>>(),
            }),
            Event::Invite(i) => json!({"type": "invite", "name": i.name, "code": i.code}),
            Event::Conversation { id, messages } => json!({
                "type": "conversation", "id": id, "messages": messages.iter().map(|m| message(m, lang)).collect::<Vec<_>>(),
            }),
            Event::Text { message, append, thinking, dropped } => json!({
                "type": "text", "message": message, "append": append, "thinking": thinking, "dropped": dropped,
            }),
            Event::SendRejected { text, error } => {
                json!({"type": "sendRejected", "text": text, "error": error.message(lang)})
            }
            Event::Document { id, name, parts } => json!({
                "type": "document", "id": id, "name": name,
                "parts": parts.iter().map(|p| json!({"place": place_text(&p.place, lang), "text": p.text})).collect::<Vec<_>>(),
            }),
            Event::Failed(e) => json!({"type": "failed", "error": e.message(lang)}),
            Event::Fatal(e) => json!({"type": "fatal", "error": e.message(lang)}),
            Event::Audit(log) => json!({
                "type": "audit",
                "entries": log.iter().map(|e| json!({"at": e.at, "action": e.action, "detail": e.detail})).collect::<Vec<_>>(),
            }),
        }
    }
}

/// `old` và `new` là các mẩu `[chữ, có đổi không]`; thiếu một bên nghĩa là câu chỉ có ở bên kia.
fn difference(d: &Difference) -> Value {
    match d {
        Difference::Removed(t) => json!({"old": [[t, true]], "new": null}),
        Difference::Added(t) => json!({"old": null, "new": [[t, true]]}),
        Difference::Changed { old, new } => json!({"old": old, "new": new}),
    }
}

fn installed(m: &ModelRecord, lang: Lang) -> Value {
    let license = if m.license.is_empty() {
        lang.pick("giấy phép: chưa rõ", "licence: unknown")
    } else {
        m.license.as_str()
    };
    json!({"id": m.id, "name": m.name, "info": format!("{}, {license}", bytes(m.size)), "size": bytes(m.size), "imported": m.imported})
}

fn message(m: &Message, lang: Lang) -> Value {
    let sources = m.sources.as_ref().map(|all| {
        let source = |(p, n): (&Passage, usize)| {
            json!({
                "number": n, "name": p.name, "path": p.path, "place": place_text(&p.place, lang),
                "text": p.text, "cited": cites(&m.content, n),
            })
        };
        all.iter().zip(1..).map(source).collect::<Vec<_>>()
    });
    let steps = m.steps.as_ref().map(|all| {
        let step = |(i, s): (usize, &gfw_service::Step)| {
            // Câu trả lời đã dừng thì không còn ai chờ duyệt.
            let stale = m.status != Saved::Streaming && matches!(s.state, StepState::Running | StepState::Waiting);
            let state = if stale { json!("cancelled") } else { json!(s.state) };
            json!({
                "number": i, "kind": s.kind, "state": state, "path": s.path, "to": s.to, "content": s.content,
                "partial": s.partial, "problem": s.problem.map(|p| problem_text(p, lang)),
                "file": all.root.join(s.to.as_ref().filter(|_| s.state == StepState::Done).unwrap_or(&s.path)),
            })
        };
        all.list.iter().enumerate().map(step).collect::<Vec<_>>()
    });
    json!({
        "id": m.id,
        "role": match m.role { Role::User => "user", Role::Assistant => "assistant" },
        "content": m.content,
        "state": match m.status {
            Saved::Done => "done",
            Saved::Streaming => "streaming",
            Saved::Stopped => "stopped",
            Saved::Truncated => "truncated",
            Saved::Interrupted => "interrupted",
        },
        "model": m.model,
        "sources": sources,
        "steps": steps,
        "tool": m.rule.is_some(),
        "hasTable": m.role == Role::Assistant && !tables(&m.content).is_empty(),
        "hasTasks": m.role == Role::Assistant && !tools::tasks_in(&m.content).is_empty(),
        "tokens": m.metrics.map(|x| x.tokens),
        "tokensPerSec": m.metrics.map(|x| x.tokens_per_sec),
    })
}

fn host(s: &Source) -> &str {
    s.hosts.first().map_or("", |h| h.trim_start_matches('.'))
}

fn transfer(t: &Transfer, lang: Lang) -> Value {
    let amount = format!("{} / {}", bytes(t.done), bytes(t.total));
    let (state, text) = match &t.phase {
        Phase::Running if t.bytes_per_sec > 0.0 => {
            ("running", format!("{amount}, {}/s", bytes(t.bytes_per_sec as u64)))
        }
        Phase::Running => ("running", amount),
        Phase::Verifying => ("verifying", lang.pick("Đang kiểm tra mã SHA-256…", "Checking the SHA-256…").to_string()),
        Phase::Paused => ("paused", lang.pick(format!("Tạm dừng, {amount}"), format!("Paused, {amount}"))),
        Phase::Failed(e) => ("failed", e.message(lang)),
    };
    let fraction = if t.total == 0 { 0.0 } else { t.done as f64 / t.total as f64 };
    json!({"state": state, "text": text, "fraction": fraction})
}

fn team(t: &Team, lang: Lang) -> Value {
    let (state, url, error) = match &t.phase {
        TeamPhase::Off => ("off", None, None),
        TeamPhase::Starting => ("starting", None, None),
        TeamPhase::Ready(url) => ("ready", Some(url), None),
        TeamPhase::Failed(e) => ("failed", None, Some(e.message(lang))),
    };
    json!({
        "state": state, "url": url, "error": error, "route": t.route.map(Route::name),
        "available": t.available.iter().map(|r| r.name()).collect::<Vec<_>>(),
    })
}

fn status(s: &Status, settings: &Settings) -> Value {
    let lang = settings.lang;
    let hw: &Hardware = &s.hardware;
    let moving = |id: &str| s.transfers.get(id).map(|t| transfer(t, lang));
    let engines: Vec<Value> = catalog()
        .engines_for(hw)
        .iter()
        .enumerate()
        .map(|(i, e)| {
            json!({
                "id": e.id, "name": e.backend.name(), "note": backend_note(e.backend, lang),
                "version": e.version, "license": e.license, "size": bytes(e.size()), "bytes": e.size(),
                "host": e.files.first().map_or("", host),
                "installed": s.installed_engines.contains(&e.id),
                "current": s.engine_id.as_ref() == Some(&e.id),
                "best": i == 0, "tested": e.tested, "failed": settings.failed_engines.contains(&e.id),
                "transfer": moving(&e.id),
            })
        })
        .collect();
    let mut models: Vec<_> =
        catalog().models.iter().map(|m| (fit(m, hw, settings.context_tokens), m.rank, m)).collect();
    models.sort_by_key(|(fit, rank, _)| std::cmp::Reverse((*fit, *rank)));
    let models: Vec<Value> = models
        .into_iter()
        .map(|(fit, _, m)| {
            json!({
                "id": m.id, "name": m.name, "quantization": m.quantization, "license": m.license,
                "note": lang.pick(&m.note_vi, &m.note_en), "size": bytes(m.size()), "bytes": m.size(),
                "memory": ram(m.estimated_memory(settings.context_tokens)), "host": host(&m.source),
                "fit": match fit { Fit::Good => "good", Fit::Slow => "slow", Fit::TooBig => "tooBig" },
                "fitNote": fit_note(fit, lang),
                "boost": m.draft.as_ref().filter(|_| s.unboosted.contains(&m.id)).map(|d| bytes(d.source.size)),
                "boostBytes": m.draft.as_ref().map_or(0, |d| d.source.size),
                "suggested": s.recommended.as_ref() == Some(&m.id),
                "transfer": moving(&m.id),
            })
        })
        .collect();
    // Vừa máy trước, rồi tới model lớn hơn; danh sách đã xếp theo cỡ.
    let mut found: Vec<_> = s.found.iter().map(|f| (fit_file(f.size, hw), f)).collect();
    found.sort_by_key(|(fit, _)| *fit == Fit::TooBig);
    let found: Vec<Value> = found
        .into_iter()
        .map(|(fit, f)| {
            // Model MoE chạy nhanh hơn cỡ file, nên chỉ cảnh báo khi chắc chắn không vừa.
            let note = if fit == Fit::TooBig { fit_note(fit, lang) } else { "" };
            json!({"path": f.path, "name": f.name, "app": f.app, "size": bytes(f.size), "fits": fit != Fit::TooBig, "note": note})
        })
        .collect();
    json!({
        "machine": machine(hw, lang),
        "freeDisk": bytes(s.free_disk),
        "memoryUsed": ram(s.memory_used), "memoryTotal": ram(s.memory_total),
        "engineState": match s.engine {
            Engine::Stopped => "stopped", Engine::Loading => "loading", Engine::Ready { .. } => "ready",
        },
        "engineText": engine_text(&s.engine, s.engine_memory, lang),
        "engineInstalled": s.engine_installed,
        "engines": engines, "models": models, "found": found,
        "importing": s.importing, "reading": s.reading, "readingPage": s.reading_page.map(|(done, total)| json!([done, total])),
        "readingTime": s.reading_time.map(|(done, total)| json!([done, total])),
        "writingPart": s.writing_part.map(|(n, total)| json!([n, total])),
        "generating": s.generating, "serving": s.serving, "queued": s.queued, "team": team(&s.team, lang), "modelsDir": s.models_dir,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gfw_core::Error;
    use std::sync::Arc;

    #[test]
    fn text_follows_the_chosen_language() {
        let mut v = View::default();
        let vi = v.encode(Event::Failed(Arc::new(Error::Offline)));
        assert!(vi["error"].as_str().unwrap().starts_with("Khóa ngoại tuyến"));
        v.encode(Event::Status(Box::default()));
        let s = v.encode(Event::Settings(Settings { lang: Lang::En, ..Settings::default() }));
        assert!(s["status"]["engineText"].as_str().unwrap().starts_with("Not running"));
        assert_eq!(
            (s["lang"].as_str(), s["theme"].as_str()),
            (Some("en"), Some(if cfg!(target_os = "linux") { "dark" } else { "system" }))
        );
    }
}
