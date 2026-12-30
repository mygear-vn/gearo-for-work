//! Thành viên, việc cần làm và mẫu yêu cầu tự tạo.
//! Mã vào của thành viên chỉ được lưu dưới dạng băm; đọc được cơ sở dữ liệu cũng không vào thay được.

use super::{Conversation, Storage, now, sql};
use gfw_core::Result;
use rusqlite::{OptionalExtension, params};

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub id: String,
    pub name: String,
    /// Lần cuối dùng, tính theo giờ Unix. `None` khi chưa vào lần nào.
    pub seen: Option<i64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub assignee: String,
    pub due: String,
    pub done: bool,
    /// Tên thành viên đã thêm; rỗng khi do chủ máy thêm.
    pub author: String,
}

/// Mẫu yêu cầu người dùng tự viết.
#[derive(Clone, Debug, PartialEq)]
pub struct Template {
    pub id: String,
    pub name: String,
    pub body: String,
}

fn member(r: &rusqlite::Row) -> rusqlite::Result<Member> {
    Ok(Member { id: r.get(0)?, name: r.get(1)?, seen: r.get(2)? })
}

impl Storage {
    pub fn members(&self) -> Result<Vec<Member>> {
        self.list("SELECT id,name,seen_at FROM members ORDER BY created_at, rowid", [], member)
    }

    pub fn add_member(&self, name: &str, code_hash: &str) -> Result<Member> {
        let id = uuid::Uuid::new_v4().to_string();
        self.exec(
            "INSERT INTO members(id,name,code_hash,created_at) VALUES(?1,?2,?3,?4)",
            params![id, name, code_hash, now()],
        )?;
        Ok(Member { id, name: name.into(), seen: None })
    }

    /// Mã cũ hết dùng ngay khi mã mới được lưu.
    pub fn set_member_code(&self, id: &str, code_hash: &str) -> Result<()> {
        self.exec("UPDATE members SET code_hash=?2 WHERE id=?1", [id, code_hash]).map(drop)
    }

    /// Xóa thành viên cùng mọi cuộc trò chuyện của họ.
    pub fn delete_member(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM members WHERE id=?1", [id]).map(drop)
    }

    pub fn member_by_code(&self, code_hash: &str) -> Result<Option<Member>> {
        self.db()
            .query_row("SELECT id,name,seen_at FROM members WHERE code_hash=?1", [code_hash], member)
            .optional()
            .map_err(sql)
    }

    pub fn member_seen(&self, id: &str) -> Result<()> {
        self.exec("UPDATE members SET seen_at=?2 WHERE id=?1", params![id, now()]).map(drop)
    }

    pub fn share_workspace(&self, id: &str, on: bool) -> Result<()> {
        self.exec("UPDATE workspaces SET shared=?2 WHERE id=?1", params![id, on]).map(drop)
    }

    pub fn create_member_conversation(&self, workspace: &str, member: &str, title: &str) -> Result<String> {
        let id = uuid::Uuid::new_v4().to_string();
        self.exec(
            "INSERT INTO conversations(id,workspace_id,title,updated_at,member_id) VALUES(?1,?2,?3,?4,?5)",
            params![id, workspace, title, now(), member],
        )?;
        Ok(id)
    }

    pub fn member_conversations(&self, member: &str, workspace: &str) -> Result<Vec<Conversation>> {
        self.list(
            "SELECT id,title,updated_at FROM conversations WHERE member_id=?1 AND workspace_id=?2
             ORDER BY updated_at DESC, rowid DESC",
            [member, workspace],
            |r| Ok(Conversation { id: r.get(0)?, title: r.get(1)?, updated_at: r.get(2)? }),
        )
    }

    /// Thành viên sở hữu cuộc trò chuyện. `None` là của chủ máy.
    pub fn member_of(&self, conversation: &str) -> Result<Option<String>> {
        self.db()
            .query_row("SELECT member_id FROM conversations WHERE id=?1", [conversation], |r| r.get(0))
            .map_err(sql)
    }

    pub fn tasks(&self, workspace: &str) -> Result<Vec<Task>> {
        self.list(
            "SELECT id,title,assignee,due,done,author FROM tasks WHERE workspace_id=?1 ORDER BY done, id",
            [workspace],
            |r| {
                Ok(Task {
                    id: r.get(0)?,
                    title: r.get(1)?,
                    assignee: r.get(2)?,
                    due: r.get(3)?,
                    done: r.get(4)?,
                    author: r.get(5)?,
                })
            },
        )
    }

    pub fn add_task(&self, workspace: &str, title: &str, assignee: &str, due: &str, author: &str) -> Result<()> {
        self.exec(
            "INSERT INTO tasks(workspace_id,title,assignee,due,author,created_at) VALUES(?1,?2,?3,?4,?5,?6)",
            params![workspace, title, assignee, due, author, now()],
        )
        .map(drop)
    }

    /// `false` khi việc không nằm trong không gian đó.
    pub fn set_task_done(&self, workspace: &str, id: i64, done: bool) -> Result<bool> {
        self.exec("UPDATE tasks SET done=?3 WHERE id=?2 AND workspace_id=?1", params![workspace, id, done])
            .map(|n| n > 0)
    }

    pub fn delete_task(&self, workspace: &str, id: i64) -> Result<()> {
        self.exec("DELETE FROM tasks WHERE id=?2 AND workspace_id=?1", params![workspace, id]).map(drop)
    }

    pub fn templates(&self) -> Result<Vec<Template>> {
        self.list("SELECT id,name,body FROM templates ORDER BY name COLLATE NOCASE", [], |r| {
            Ok(Template { id: r.get(0)?, name: r.get(1)?, body: r.get(2)? })
        })
    }

    /// `id` rỗng là thêm mẫu mới.
    pub fn save_template(&self, id: Option<&str>, name: &str, body: &str) -> Result<()> {
        let id = id.map_or_else(|| uuid::Uuid::new_v4().to_string(), Into::into);
        self.exec(
            "INSERT INTO templates(id,name,body) VALUES(?1,?2,?3) ON CONFLICT(id) DO UPDATE SET name=?2, body=?3",
            [id.as_str(), name, body],
        )
        .map(drop)
    }

    pub fn delete_template(&self, id: &str) -> Result<()> {
        self.exec("DELETE FROM templates WHERE id=?1", [id]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Role, Status};

    #[test]
    fn members_see_only_their_own_chats() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::open(&dir.path().join("t.sqlite")).unwrap();
        let (lan, minh) = (s.add_member("Lan", "h1").unwrap(), s.add_member("Minh", "h2").unwrap());
        let own = s.create_conversation("default", "của chủ máy").unwrap();
        let chat = s.create_member_conversation("default", &lan.id, "của Lan").unwrap();
        s.add_message(&chat, Role::User, "chào", Status::Done, None).unwrap();

        let titles = |l: Vec<Conversation>| l.into_iter().map(|c| c.title).collect::<Vec<_>>();
        assert_eq!(titles(s.conversations("default").unwrap()), ["của chủ máy"], "chủ máy không thấy chat của Lan");
        assert_eq!(titles(s.member_conversations(&lan.id, "default").unwrap()), ["của Lan"]);
        assert!(s.member_conversations(&minh.id, "default").unwrap().is_empty());
        assert_eq!((s.member_of(&own).unwrap(), s.member_of(&chat).unwrap()), (None, Some(lan.id.clone())));

        s.set_member_code(&lan.id, "h3").unwrap();
        assert!(s.member_by_code("h1").unwrap().is_none(), "mã cũ phải hết dùng");
        assert_eq!(s.member_by_code("h3").unwrap().unwrap().name, "Lan");
        s.delete_member(&lan.id).unwrap();
        assert!(s.messages(&chat).unwrap().is_empty(), "xóa thành viên là xóa cả trò chuyện");
        assert_eq!(s.conversations("default").unwrap().len(), 1);
    }

    #[test]
    fn tasks_cannot_be_changed_from_another_workspace() {
        let dir = tempfile::tempdir().unwrap();
        let s = Storage::open(&dir.path().join("t.sqlite")).unwrap();
        let hr = s.create_workspace("Nhân sự").unwrap();
        s.add_task("default", "Gửi báo giá", "Lan", "thứ Sáu", "").unwrap();
        let id = s.tasks("default").unwrap()[0].id;
        assert!(!s.set_task_done(&hr, id, true).unwrap());
        s.delete_task(&hr, id).unwrap();
        assert!(!s.tasks("default").unwrap()[0].done);
        assert!(s.set_task_done("default", id, true).unwrap());
        assert!(s.tasks("default").unwrap()[0].done && s.tasks(&hr).unwrap().is_empty());
    }
}
