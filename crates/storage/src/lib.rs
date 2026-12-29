//! SQLite: cuộc trò chuyện, tin nhắn, model, cấu hình và nhật ký hành động.
//! Nhật ký không bao giờ chứa nội dung prompt hay câu trả lời.

use gfw_core::{Error, Result, Settings};
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const MIGRATIONS: &[&str] = &[r"
CREATE TABLE workspaces(id TEXT PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL);
INSERT INTO workspaces VALUES('default', 'Cá nhân', 0);
CREATE TABLE conversations(
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  title TEXT NOT NULL,
  updated_at INTEGER NOT NULL);
CREATE TABLE messages(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  conversation_id TEXT NOT NULL REFERENCES conversations(id) ON DELETE CASCADE,
  role TEXT NOT NULL CHECK(role IN ('user','assistant')),
  content TEXT NOT NULL,
  status TEXT NOT NULL,
  model TEXT,
  tokens INTEGER, tokens_per_sec REAL, first_token_ms INTEGER,
  created_at INTEGER NOT NULL,
  superseded INTEGER NOT NULL DEFAULT 0);
CREATE INDEX messages_by_conversation ON messages(conversation_id, superseded, seq);
CREATE TABLE models(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, path TEXT NOT NULL UNIQUE,
  size INTEGER NOT NULL, sha256 TEXT NOT NULL, license TEXT NOT NULL,
  imported INTEGER NOT NULL, context_max INTEGER NOT NULL, created_at INTEGER NOT NULL);
CREATE TABLE settings(id INTEGER PRIMARY KEY CHECK(id = 1), json TEXT NOT NULL);
CREATE TABLE audit(id INTEGER PRIMARY KEY AUTOINCREMENT, at INTEGER NOT NULL, action TEXT NOT NULL, detail TEXT NOT NULL);
"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Done,
    Streaming,
    /// Người dùng bấm Dừng.
    Stopped,
    /// Hết ngữ cảnh giữa chừng.
    Truncated,
    /// Ứng dụng hoặc engine tắt khi đang trả lời.
    Interrupted,
}

impl Status {
    fn as_str(self) -> &'static str {
        match self {
            Status::Done => "done",
            Status::Streaming => "streaming",
            Status::Stopped => "stopped",
            Status::Truncated => "truncated",
            Status::Interrupted => "interrupted",
        }
    }
    fn parse(s: &str) -> Self {
        match s {
            "done" => Status::Done,
            "streaming" => Status::Streaming,
            "stopped" => Status::Stopped,
            "truncated" => Status::Truncated,
            _ => Status::Interrupted,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Conversation {
    pub id: String,
    pub title: String,
    pub updated_at: i64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Metrics {
    pub tokens: u32,
    pub tokens_per_sec: f32,
    pub first_token_ms: u32,
}

#[derive(Clone, Debug)]
pub struct Message {
    pub id: i64,
    pub role: Role,
    pub content: String,
    pub status: Status,
    pub model: Option<String>,
    pub metrics: Option<Metrics>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ModelRecord {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
    pub license: String,
    /// File do người dùng tự chọn; ứng dụng không sở hữu nên không bao giờ xóa file.
    pub imported: bool,
    pub context_max: u32,
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub at: i64,
    pub action: String,
    pub detail: String,
}

pub struct Storage(Mutex<Connection>);

fn sql(e: rusqlite::Error) -> Error {
    Error::Storage(e.to_string())
}

pub fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self> {
        // Tạo trước với quyền 0600 để SQLite (và file -wal) kế thừa.
        let mut opts = std::fs::OpenOptions::new();
        opts.create(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut opts, 0o600);
        opts.open(path)?;

        let mut db = Connection::open(path).map_err(sql)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA secure_delete=ON; PRAGMA busy_timeout=3000;",
        )
        .map_err(sql)?;
        let version: usize = db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0)).map_err(sql)? as usize;
        if version > MIGRATIONS.len() {
            return Err(Error::Storage("created by a newer version of the app".into()));
        }
        for (i, m) in MIGRATIONS.iter().enumerate().skip(version) {
            let tx = db.transaction().map_err(sql)?;
            tx.execute_batch(m).map_err(sql)?;
            tx.pragma_update(None, "user_version", i as i64 + 1).map_err(sql)?;
            tx.commit().map_err(sql)?;
        }
        db.execute("UPDATE messages SET status='interrupted' WHERE status='streaming'", []).map_err(sql)?;
        Ok(Self(Mutex::new(db)))
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn exec(&self, q: &str, p: impl rusqlite::Params) -> Result<usize> {
        self.db().execute(q, p).map_err(sql)
    }

    fn list<T>(&self, q: &str, p: impl rusqlite::Params, f: impl FnMut(&Row) -> rusqlite::Result<T>) -> Result<Vec<T>> {
        let db = self.db();
        let mut stmt = db.prepare(q).map_err(sql)?;
        stmt.query_map(p, f).and_then(Iterator::collect).map_err(sql)
    }

    pub fn settings(&self) -> Result<Settings> {
        let json: Option<String> =
            self.db().query_row("SELECT json FROM settings WHERE id=1", [], |r| r.get(0)).optional().map_err(sql)?;
        json.map_or_else(
            || Ok(Settings::default()),
            |j| serde_json::from_str(&j).map_err(|e| Error::Storage(e.to_string())),
        )
    }

    pub fn save_settings(&self, s: &Settings) -> Result<()> {
        let json = serde_json::to_string(s).map_err(|e| Error::Storage(e.to_string()))?;
        self.exec("INSERT INTO settings VALUES(1,?1) ON CONFLICT(id) DO UPDATE SET json=?1", [json]).map(drop)
    }

    pub fn create_conversation(&self, title: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.exec("INSERT INTO conversations VALUES(?1,'default',?2,?3)", params![id, title, now()])?;
        Ok(id)
    }

    pub fn conversations(&self) -> Result<Vec<Conversation>> {
        self.list("SELECT id,title,updated_at FROM conversations ORDER BY updated_at DESC, rowid DESC", [], |r| {
            Ok(Conversation { id: r.get(0)?, title: r.get(1)?, updated_at: r.get(2)? })
        })
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM conversations WHERE id=?1", [id]).map(drop)
    }

    pub fn messages(&self, conversation: &str) -> Result<Vec<Message>> {
        self.list(
            "SELECT seq,role,content,status,model,tokens,tokens_per_sec,first_token_ms FROM messages
             WHERE conversation_id=?1 AND superseded=0 ORDER BY seq",
            [conversation],
            |r| {
                let metrics = match (r.get(5)?, r.get(6)?, r.get(7)?) {
                    (Some(tokens), Some(tokens_per_sec), Some(first_token_ms)) => {
                        Some(Metrics { tokens, tokens_per_sec, first_token_ms })
                    }
                    _ => None,
                };
                Ok(Message {
                    id: r.get(0)?,
                    role: if r.get::<_, String>(1)? == "user" { Role::User } else { Role::Assistant },
                    content: r.get(2)?,
                    status: Status::parse(&r.get::<_, String>(3)?),
                    model: r.get(4)?,
                    metrics,
                })
            },
        )
    }

    pub fn add_message(
        &self,
        conversation: &str,
        role: Role,
        content: &str,
        status: Status,
        model: Option<&str>,
    ) -> Result<i64> {
        let role = if role == Role::User { "user" } else { "assistant" };
        let db = self.db();
        db.execute(
            "INSERT INTO messages(conversation_id,role,content,status,model,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![conversation, role, content, status.as_str(), model, now()],
        )
        .map_err(sql)?;
        let id = db.last_insert_rowid();
        db.execute("UPDATE conversations SET updated_at=?2 WHERE id=?1", params![conversation, now()]).map_err(sql)?;
        Ok(id)
    }

    pub fn update_message(&self, id: i64, content: &str, status: Status, m: Option<Metrics>) -> Result<()> {
        self.exec(
            "UPDATE messages SET content=?2,status=?3,tokens=?4,tokens_per_sec=?5,first_token_ms=?6 WHERE seq=?1",
            params![
                id,
                content,
                status.as_str(),
                m.map(|m| m.tokens),
                m.map(|m| m.tokens_per_sec),
                m.map(|m| m.first_token_ms)
            ],
        )
        .map(drop)
    }

    /// Ẩn một tin nhắn và mọi tin sau nó. Dữ liệu cũ vẫn còn trong cơ sở dữ liệu.
    pub fn supersede_from(&self, conversation: &str, id: i64) -> Result<()> {
        self.exec("UPDATE messages SET superseded=1 WHERE conversation_id=?1 AND seq>=?2", params![conversation, id])
            .map(drop)
    }

    pub fn models(&self) -> Result<Vec<ModelRecord>> {
        self.list(
            "SELECT id,name,path,size,sha256,license,imported,context_max FROM models ORDER BY created_at, rowid",
            [],
            |r| {
                Ok(ModelRecord {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    path: PathBuf::from(r.get::<_, String>(2)?),
                    size: r.get::<_, i64>(3)? as u64,
                    sha256: r.get(4)?,
                    license: r.get(5)?,
                    imported: r.get(6)?,
                    context_max: r.get(7)?,
                })
            },
        )
    }

    pub fn save_model(&self, m: &ModelRecord) -> Result<()> {
        let path = m.path.to_str().ok_or_else(|| Error::InvalidFile("path is not valid UTF-8".into()))?;
        self.exec(
            "INSERT OR REPLACE INTO models VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![m.id, m.name, path, m.size as i64, m.sha256, m.license, m.imported, m.context_max, now()],
        )
        .map(drop)
    }

    pub fn delete_model(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM models WHERE id=?1", [id]).map(drop)
    }

    pub fn audit(&self, action: &str, detail: &str) -> Result<()> {
        self.exec("INSERT INTO audit(at,action,detail) VALUES(?1,?2,?3)", params![now(), action, detail]).map(drop)
    }

    pub fn audit_log(&self, limit: u32) -> Result<Vec<AuditEntry>> {
        self.list("SELECT at,action,detail FROM audit ORDER BY id DESC LIMIT ?1", [limit], |r| {
            Ok(AuditEntry { at: r.get(0)?, action: r.get(1)?, detail: r.get(2)? })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn history_survives_reopen_and_marks_interrupted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite");
        let conv = {
            let s = Storage::open(&path).unwrap();
            let conv = s.create_conversation("Báo cáo quý").unwrap();
            s.add_message(&conv, Role::User, "Xin chào", Status::Done, None).unwrap();
            let id = s.add_message(&conv, Role::Assistant, "", Status::Streaming, Some("m")).unwrap();
            s.update_message(id, "Đang viết dở", Status::Streaming, None).unwrap();
            conv
        };
        let msgs = Storage::open(&path).unwrap().messages(&conv).unwrap();
        assert_eq!(msgs[0].content, "Xin chào");
        assert_eq!((msgs[1].content.as_str(), msgs[1].status), ("Đang viết dở", Status::Interrupted));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn supersede_and_delete() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::open(&dir.path().join("t.sqlite")).unwrap();
        let conv = s.create_conversation("a").unwrap();
        let other = s.create_conversation("b").unwrap();
        s.add_message(&conv, Role::User, "1", Status::Done, None).unwrap();
        let second = s.add_message(&conv, Role::Assistant, "2", Status::Done, None).unwrap();
        s.add_message(&other, Role::User, "khác", Status::Done, None).unwrap();
        s.supersede_from(&conv, second).unwrap();
        assert_eq!(s.messages(&conv).unwrap().len(), 1);
        assert_eq!(s.messages(&other).unwrap().len(), 1, "cuộc trò chuyện khác không bị ảnh hưởng");
        s.delete_conversation(&conv).unwrap();
        assert!(s.messages(&conv).unwrap().is_empty());
        assert_eq!(s.conversations().unwrap().len(), 1);
    }

    #[test]
    fn newer_database_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite");
        drop(Storage::open(&path).unwrap());
        Connection::open(&path).unwrap().pragma_update(None, "user_version", 99).unwrap();
        assert!(Storage::open(&path).is_err());
    }
}
