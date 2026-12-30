//! SQLite: cuộc trò chuyện, tin nhắn, model, cấu hình và nhật ký hành động.
//! Nhật ký không bao giờ chứa nội dung prompt hay câu trả lời.

pub mod search;
mod team;

pub use team::{Member, Task, Template};

use gfw_core::{Error, Result, Settings};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

const MIGRATIONS: &[&str] = &[
    r"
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
",
    r"
CREATE TABLE documents(
  id TEXT PRIMARY KEY,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  name TEXT NOT NULL, path TEXT NOT NULL, size INTEGER NOT NULL, created_at INTEGER NOT NULL,
  UNIQUE(workspace_id, path));
CREATE TABLE chunks(
  id INTEGER PRIMARY KEY,
  document_id TEXT NOT NULL REFERENCES documents(id) ON DELETE CASCADE,
  place TEXT NOT NULL, text TEXT NOT NULL);
CREATE INDEX chunks_by_document ON chunks(document_id);
CREATE VIRTUAL TABLE chunk_index USING fts5(
  body, plain, content='', contentless_delete=1, tokenize='unicode61 remove_diacritics 0');
CREATE TRIGGER chunk_removed AFTER DELETE ON chunks BEGIN DELETE FROM chunk_index WHERE rowid=old.id; END;
ALTER TABLE messages ADD COLUMN sources TEXT;
",
    "ALTER TABLE messages ADD COLUMN recording TEXT;",
    "ALTER TABLE messages ADD COLUMN steps TEXT; ALTER TABLE workspaces ADD COLUMN folder TEXT;",
    r"
CREATE TABLE members(
  id TEXT PRIMARY KEY, name TEXT NOT NULL, code_hash TEXT NOT NULL UNIQUE,
  created_at INTEGER NOT NULL, seen_at INTEGER);
ALTER TABLE conversations ADD COLUMN member_id TEXT REFERENCES members(id) ON DELETE CASCADE;
CREATE INDEX conversations_by_member ON conversations(member_id, workspace_id);
ALTER TABLE workspaces ADD COLUMN shared INTEGER NOT NULL DEFAULT 0;
ALTER TABLE messages ADD COLUMN rule TEXT;
CREATE TABLE tasks(
  id INTEGER PRIMARY KEY AUTOINCREMENT,
  workspace_id TEXT NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE,
  title TEXT NOT NULL, assignee TEXT NOT NULL, due TEXT NOT NULL,
  done INTEGER NOT NULL DEFAULT 0, author TEXT NOT NULL, created_at INTEGER NOT NULL);
CREATE INDEX tasks_by_workspace ON tasks(workspace_id);
CREATE TABLE templates(id TEXT PRIMARY KEY, name TEXT NOT NULL, body TEXT NOT NULL);
",
];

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
    /// Đoạn tài liệu đã đưa cho model, theo số [1], [2]… `None` khi không hỏi tài liệu,
    /// rỗng khi đã tìm mà không thấy gì.
    pub sources: Option<Vec<Passage>>,
    /// Tin này yêu cầu viết biên bản từ bản ghi âm ở đường dẫn này.
    pub recording: Option<PathBuf>,
    /// Việc đã làm với file khi trả lời tin này.
    pub steps: Option<Steps>,
    /// Cách làm đi kèm một công cụ văn phòng, đưa vào lời dặn của model khi trả lời tin này.
    pub rule: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepKind {
    #[default]
    Read,
    Move,
    Word,
    Excel,
    Note,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StepState {
    #[default]
    Running,
    /// Chờ người dùng cho phép.
    Waiting,
    Done,
    Refused,
    Failed,
    Undone,
}

/// Lý do một việc với file không thành.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Problem {
    Missing,
    Exists,
    Outside,
    BadName,
    NotFile,
    Extension,
    Denied,
    Disk,
    Unreadable,
    Empty,
    /// File đã bị sửa sau khi tạo.
    Changed,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Step {
    pub kind: StepKind,
    pub state: StepState,
    /// Đường dẫn trong thư mục được giao.
    pub path: String,
    pub to: Option<String>,
    /// Nội dung file mới, đúng như người dùng thấy lúc duyệt.
    pub content: Option<String>,
    pub problem: Option<Problem>,
    /// Chỉ đọc được một phần file.
    pub partial: bool,
    /// Thư mục con đã tạo cho việc này.
    pub made: Vec<String>,
    /// SHA-256 của file đã tạo, để biết nó còn nguyên trước khi hoàn tác.
    pub hash: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Steps {
    pub root: PathBuf,
    pub list: Vec<Step>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Workspace {
    pub id: String,
    pub name: String,
    /// Thư mục đã giao cho trợ lý.
    pub folder: Option<PathBuf>,
    /// Thành viên trong nhóm hỏi được tài liệu và xem việc của không gian này.
    pub shared: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    pub size: u64,
    pub chunks: u32,
}

/// Một đoạn trích. Nội dung được lưu kèm câu trả lời nên vẫn đối chiếu được sau khi xóa tài liệu.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Passage {
    pub name: String,
    pub path: PathBuf,
    /// Chỗ trong tài liệu, ở dạng JSON của `gfw_documents::Place`.
    pub place: String,
    pub text: String,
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

    pub fn workspaces(&self) -> Result<Vec<Workspace>> {
        self.list("SELECT id,name,folder,shared FROM workspaces ORDER BY created_at, rowid", [], |r| {
            let folder = r.get::<_, Option<String>>(2)?.map(PathBuf::from);
            Ok(Workspace { id: r.get(0)?, name: r.get(1)?, folder, shared: r.get(3)? })
        })
    }

    pub fn create_workspace(&self, name: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.exec("INSERT INTO workspaces(id,name,created_at) VALUES(?1,?2,?3)", params![id, name, now()])?;
        Ok(id)
    }

    pub fn set_folder(&self, workspace: &str, folder: Option<&Path>) -> Result<()> {
        let folder = folder.map(|f| f.to_str().ok_or_else(|| Error::InvalidFile("path is not valid UTF-8".into())));
        self.exec("UPDATE workspaces SET folder=?2 WHERE id=?1", params![workspace, folder.transpose()?]).map(drop)
    }

    pub fn rename_workspace(&self, id: &str, name: &str) -> Result<()> {
        self.exec("UPDATE workspaces SET name=?2 WHERE id=?1", [id, name]).map(drop)
    }

    /// Xóa cả cuộc trò chuyện và tài liệu bên trong.
    pub fn delete_workspace(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM workspaces WHERE id=?1", [id])?;
        self.compact_index()
    }

    pub fn documents(&self, workspace: &str) -> Result<Vec<Document>> {
        self.list(
            "SELECT id,name,path,size,(SELECT count(*) FROM chunks WHERE document_id=d.id) FROM documents d
             WHERE workspace_id=?1 ORDER BY name COLLATE NOCASE",
            [workspace],
            |r| {
                Ok(Document {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    path: PathBuf::from(r.get::<_, String>(2)?),
                    size: r.get::<_, i64>(3)? as u64,
                    chunks: r.get(4)?,
                })
            },
        )
    }

    /// Thêm tài liệu cùng các đoạn `(chỗ, chữ)`. Cùng đường dẫn thì thay bản cũ.
    pub fn save_document(&self, workspace: &str, path: &Path, size: u64, chunks: &[(String, String)]) -> Result<()> {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        let full = path.to_str().ok_or_else(|| Error::InvalidFile("path is not valid UTF-8".into()))?;
        let id = uuid::Uuid::new_v4().to_string();
        let mut db = self.db();
        let tx = db.transaction().map_err(sql)?;
        tx.execute("DELETE FROM documents WHERE workspace_id=?1 AND path=?2", [workspace, full]).map_err(sql)?;
        tx.execute(
            "INSERT INTO documents VALUES(?1,?2,?3,?4,?5,?6)",
            params![id, workspace, name, full, size as i64, now()],
        )
        .map_err(sql)?;
        for (place, text) in chunks {
            tx.execute("INSERT INTO chunks(document_id,place,text) VALUES(?1,?2,?3)", [&id, place, text])
                .map_err(sql)?;
            // Tên file cũng tìm được: "trong hợp đồng Minh An, …".
            let body = search::normal(&format!("{name}\n{text}"));
            tx.execute(
                "INSERT INTO chunk_index(rowid,body,plain) VALUES(last_insert_rowid(),?1,?2)",
                [&body, &search::plain(&body)],
            )
            .map_err(sql)?;
        }
        tx.commit().map_err(sql)
    }

    pub fn delete_document(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM documents WHERE id=?1", [id])?;
        self.compact_index()
    }

    /// Chỉ mục FTS giữ từ của đoạn đã xóa cho tới lần gộp kế tiếp; gộp ngay để không còn dấu vết.
    fn compact_index(&self) -> Result<()> {
        self.exec("INSERT INTO chunk_index(chunk_index) VALUES('optimize')", [])?;
        // WAL cũng còn bản cũ của các trang vừa xóa.
        let _ = self.db().query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
        Ok(())
    }

    /// Mọi đoạn của một tài liệu, theo thứ tự trong file.
    pub fn passages(&self, workspace: &str, path: &Path) -> Result<Vec<Passage>> {
        self.list(
            "SELECT d.name,d.path,c.place,c.text FROM chunks c JOIN documents d ON d.id=c.document_id
             WHERE d.workspace_id=?1 AND d.path=?2 ORDER BY c.id",
            params![workspace, path.to_str()],
            |r| {
                let path = PathBuf::from(r.get::<_, String>(1)?);
                Ok(Passage { name: r.get(0)?, path, place: r.get(2)?, text: r.get(3)? })
            },
        )
    }

    /// Các đoạn hợp với câu hỏi nhất trong một không gian làm việc, tốt nhất đứng đầu.
    pub fn search(&self, workspace: &str, question: &str, limit: u32) -> Result<Vec<Passage>> {
        let Some((column, terms)) = search::query(question) else { return Ok(vec![]) };
        let find = |column: &str| {
            self.list(
                "SELECT d.name,d.path,c.place,c.text,bm25(chunk_index) AS score FROM chunk_index
                 JOIN chunks c ON c.id=chunk_index.rowid JOIN documents d ON d.id=c.document_id
                 WHERE chunk_index MATCH ?1 AND d.workspace_id=?2 ORDER BY score LIMIT ?3",
                params![format!("{column} : ({terms})"), workspace, limit],
                |r| {
                    let path = PathBuf::from(r.get::<_, String>(1)?);
                    let passage = Passage { name: r.get(0)?, path, place: r.get(2)?, text: r.get(3)? };
                    Ok((passage, r.get::<_, f64>(4)?))
                },
            )
        };
        let mut hits = find(column)?;
        // Điểm bm25 càng âm càng tốt. Bỏ các đoạn kém xa đoạn tốt nhất.
        let best = hits.first().map_or(0.0, |h| h.1);
        hits.retain(|h| h.1 <= best * 0.35);
        Ok(hits.into_iter().map(|h| h.0).collect())
    }

    pub fn create_conversation(&self, workspace: &str, title: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.exec(
            "INSERT INTO conversations(id,workspace_id,title,updated_at) VALUES(?1,?2,?3,?4)",
            params![id, workspace, title, now()],
        )?;
        Ok(id)
    }

    pub fn rename_conversation(&self, id: &str, title: &str) -> Result<()> {
        self.exec("UPDATE conversations SET title=?2 WHERE id=?1", [id, title]).map(drop)
    }

    /// Của chủ máy. Trò chuyện của thành viên không nằm trong danh sách này.
    pub fn conversations(&self, workspace: &str) -> Result<Vec<Conversation>> {
        self.list(
            "SELECT id,title,updated_at FROM conversations WHERE workspace_id=?1 AND member_id IS NULL
             ORDER BY updated_at DESC, rowid DESC",
            [workspace],
            |r| Ok(Conversation { id: r.get(0)?, title: r.get(1)?, updated_at: r.get(2)? }),
        )
    }

    pub fn workspace_of(&self, conversation: &str) -> Result<String> {
        self.db()
            .query_row("SELECT workspace_id FROM conversations WHERE id=?1", [conversation], |r| r.get(0))
            .map_err(sql)
    }

    pub fn delete_conversation(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM conversations WHERE id=?1", [id]).map(drop)
    }

    pub fn messages(&self, conversation: &str) -> Result<Vec<Message>> {
        self.list(
            "SELECT seq,role,content,status,model,tokens,tokens_per_sec,first_token_ms,sources,recording,steps,rule FROM messages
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
                    sources: r.get::<_, Option<String>>(8)?.and_then(|s| serde_json::from_str(&s).ok()),
                    recording: r.get::<_, Option<String>>(9)?.map(PathBuf::from),
                    steps: r.get::<_, Option<String>>(10)?.and_then(|s| serde_json::from_str(&s).ok()),
                    rule: r.get(11)?,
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

    pub fn set_sources(&self, message: i64, sources: &[Passage]) -> Result<()> {
        let json = serde_json::to_string(sources).map_err(|e| Error::Storage(e.to_string()))?;
        self.exec("UPDATE messages SET sources=?2 WHERE seq=?1", params![message, json]).map(drop)
    }

    pub fn set_steps(&self, message: i64, steps: &Steps) -> Result<()> {
        let json = serde_json::to_string(steps).map_err(|e| Error::Storage(e.to_string()))?;
        self.exec("UPDATE messages SET steps=?2 WHERE seq=?1", params![message, json]).map(drop)
    }

    pub fn steps(&self, message: i64) -> Result<Option<Steps>> {
        let json: Option<Option<String>> = self
            .db()
            .query_row("SELECT steps FROM messages WHERE seq=?1", [message], |r| r.get(0))
            .optional()
            .map_err(sql)?;
        json.flatten().map(|j| serde_json::from_str(&j).map_err(|e| Error::Storage(e.to_string()))).transpose()
    }

    pub fn set_recording(&self, message: i64, path: &Path) -> Result<()> {
        self.exec("UPDATE messages SET recording=?2 WHERE seq=?1", params![message, path.to_str()]).map(drop)
    }

    pub fn set_rule(&self, message: i64, rule: &str) -> Result<()> {
        self.exec("UPDATE messages SET rule=?2 WHERE seq=?1", params![message, rule]).map(drop)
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
            let conv = s.create_conversation("default", "Báo cáo quý").unwrap();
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
        let conv = s.create_conversation("default", "a").unwrap();
        let other = s.create_conversation("default", "b").unwrap();
        s.add_message(&conv, Role::User, "1", Status::Done, None).unwrap();
        let second = s.add_message(&conv, Role::Assistant, "2", Status::Done, None).unwrap();
        s.add_message(&other, Role::User, "khác", Status::Done, None).unwrap();
        s.supersede_from(&conv, second).unwrap();
        assert_eq!(s.messages(&conv).unwrap().len(), 1);
        assert_eq!(s.messages(&other).unwrap().len(), 1, "cuộc trò chuyện khác không bị ảnh hưởng");
        s.delete_conversation(&conv).unwrap();
        assert!(s.messages(&conv).unwrap().is_empty());
        assert_eq!(s.conversations("default").unwrap().len(), 1);
    }

    #[test]
    fn documents_stay_inside_their_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.sqlite");
        let s = Storage::open(&path).unwrap();
        let hr = s.create_workspace("Nhân sự").unwrap();
        let chunk = |t: &str| ("\"x\"".to_string(), t.to_string());
        let contract = [
            chunk("Phạt vi phạm: chậm giao hàng chịu phạt 0,1% mỗi ngày."),
            chunk("Bảo hành 24 tháng cho toàn bộ máy tính xách tay."),
        ];
        s.save_document("default", Path::new("/a/hợp đồng.pdf"), 10, &contract).unwrap();
        s.save_document(&hr, Path::new("/a/lương.xlsx"), 10, &[chunk("Lương thử việc bằng 85% lương chính thức.")])
            .unwrap();
        let find = |w: &str, q: &str| s.search(w, q, 5).unwrap().into_iter().map(|p| p.text).collect::<Vec<_>>();
        assert!(find("default", "Chậm giao hàng bị phạt bao nhiêu?")[0].starts_with("Phạt vi phạm"));
        assert!(find("default", "thoi han bao hanh")[0].starts_with("Bảo hành"));
        assert!(find("default", "lương thử việc").is_empty(), "không được thấy tài liệu của phòng khác");
        assert_eq!(find(&hr, "lương thử việc").len(), 1);

        // Thêm lại cùng file là thay bản cũ, không nhân đôi.
        s.save_document("default", Path::new("/a/hợp đồng.pdf"), 11, &contract[..1]).unwrap();
        assert_eq!(s.documents("default").unwrap()[0].chunks, 1);
        assert!(find("default", "bảo hành").is_empty());

        // Xóa là mất hẳn khỏi file dữ liệu, kể cả trong chỉ mục.
        s.delete_workspace(&hr).unwrap();
        assert!(find(&hr, "lương").is_empty());
        // Kiểm tra khi dữ liệu còn đang mở, như lúc ứng dụng đang chạy.
        let wal = std::fs::read(dir.path().join("t.sqlite-wal")).unwrap_or_default();
        let raw = [std::fs::read(&path).unwrap(), wal].concat();
        for word in ["Lương thử việc", "thử", "85%"] {
            assert!(!raw.windows(word.len()).any(|w| w == word.as_bytes()), "còn sót: {word}");
        }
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
