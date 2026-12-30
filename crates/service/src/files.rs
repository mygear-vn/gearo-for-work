//! Thư mục người dùng giao cho trợ lý. Mọi đường dẫn model đưa ra đều đi qua đây.
//!
//! - Chỉ nhận đường dẫn tương đối, không có "..", không theo liên kết ra ngoài thư mục.
//! - Không ghi đè, không xóa file của người dùng, không đổi đuôi file.
//! - File và thư mục ẩn coi như không có.

use gfw_core::{Error, Result};
use gfw_storage::Problem;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use unicode_normalization::UnicodeNormalization;

const MAX_DEPTH: usize = 5;
/// Đủ để thấy có quá nhiều file mà không phải duyệt cả ổ đĩa.
const MAX_SEEN: usize = 5000;

type Outcome<T> = std::result::Result<T, Problem>;

pub struct Folder(pub PathBuf);

fn io(e: &std::io::Error) -> Problem {
    match e.kind() {
        std::io::ErrorKind::NotFound => Problem::Missing,
        std::io::ErrorKind::AlreadyExists => Problem::Exists,
        std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem => Problem::Denied,
        _ => Problem::Disk,
    }
}

fn hidden(name: &str) -> bool {
    name.starts_with(['.', '~']) || name.chars().any(char::is_control)
}

/// Các phần của một đường dẫn tương đối hợp lệ.
fn parts(rel: &str) -> Outcome<Vec<String>> {
    let rel: String = rel.trim().nfc().collect();
    let mut out = vec![];
    for c in Path::new(&rel).components() {
        match c {
            Component::CurDir => {}
            Component::Normal(name) => {
                let name = name.to_str().ok_or(Problem::BadName)?;
                let odd = |c: char| c == ':' || c == '\\' || (cfg!(windows) && "<>\"|?*".contains(c));
                if hidden(name) || name.len() > 240 || name.contains(odd) || name.ends_with(['.', ' ']) {
                    return Err(Problem::BadName);
                }
                out.push(name.to_string());
            }
            _ => return Err(Problem::Outside),
        }
    }
    if out.is_empty() { Err(Problem::BadName) } else { Ok(out) }
}

fn extension(path: &str) -> String {
    Path::new(path).extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Thư mục được phép giao. Cả ổ đĩa, thư mục người dùng hay nơi Gearo để dữ liệu thì không.
pub fn choose(path: &Path, data: &Path) -> Result<PathBuf> {
    let real = crate::documents::real(path).map_err(|_| Error::FolderGone)?;
    if !real.is_dir() {
        return Err(Error::FolderGone);
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from);
    let home = home.map(|h| h.canonicalize().unwrap_or(h));
    let data = data.canonicalize().unwrap_or_else(|_| data.into());
    let whole = home.as_ref().is_some_and(|h| h.starts_with(&real) || real.starts_with(h.join("Library")));
    // Trên macOS, kho iCloud Drive nằm trong Library nhưng là nơi người dùng để tài liệu.
    let cloud = home.is_some_and(|h| {
        ["Library/Mobile Documents", "Library/CloudStorage"].iter().any(|d| {
            let d = h.join(d);
            real.starts_with(&d) && real != d
        })
    });
    if real.parent().is_none() || (whole && !cloud) || data.starts_with(&real) || real.starts_with(&data) {
        return Err(Error::FolderTooWide);
    }
    Ok(real)
}

impl Folder {
    pub fn open(root: &Path) -> Result<Self> {
        root.canonicalize().ok().filter(|r| r.is_dir()).map(Self).ok_or(Error::FolderGone)
    }

    /// Đường dẫn mọi file nhìn thấy được, file ở ngoài trước rồi tới thư mục con.
    pub fn list(&self) -> Vec<String> {
        fn walk(dir: &Path, prefix: &str, depth: usize, out: &mut Vec<String>) {
            let Ok(entries) = std::fs::read_dir(dir) else { return };
            let mut entries: Vec<_> = entries.flatten().collect();
            entries.sort_by_key(std::fs::DirEntry::file_name);
            let mut folders = vec![];
            for e in entries {
                let (Ok(kind), Ok(name)) = (e.file_type(), e.file_name().into_string()) else { continue };
                if hidden(&name) || out.len() >= MAX_SEEN {
                    continue;
                }
                let rel: String = format!("{prefix}{name}").nfc().collect();
                if kind.is_file() {
                    out.push(rel);
                } else if kind.is_dir()
                    && depth < MAX_DEPTH
                    && !["app", "bundle", "photoslibrary"].contains(&&*extension(&name))
                {
                    folders.push((e.path(), rel + "/"));
                }
            }
            for (path, prefix) in folders {
                walk(&path, &prefix, depth + 1, out);
            }
        }
        let mut out = vec![];
        walk(&self.0, "", 0, &mut out);
        out
    }

    /// Nơi một đường dẫn trỏ tới, sau khi chắc chắn không phần nào là liên kết đi ra ngoài.
    fn place(&self, rel: &str) -> Outcome<(String, PathBuf)> {
        let parts = parts(rel)?;
        let mut path = self.0.clone();
        for (i, name) in parts.iter().enumerate() {
            path.push(name);
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_symlink() => return Err(Problem::Outside),
                // Một file không thể là thư mục cha.
                Ok(m) if i + 1 < parts.len() && !m.is_dir() => return Err(Problem::BadName),
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io(&e)),
            }
        }
        Ok((parts.join("/"), path))
    }

    /// Một file đang có.
    pub fn existing(&self, rel: &str) -> Outcome<(String, PathBuf)> {
        let (rel, path) = self.place(rel)?;
        match std::fs::symlink_metadata(&path) {
            Ok(m) if m.is_file() => Ok((rel, path)),
            Ok(_) => Err(Problem::NotFile),
            Err(e) => Err(io(&e)),
        }
    }

    /// Kiểm tra trước khi hỏi người dùng, để không hỏi về việc chắc chắn không làm được.
    pub fn check_move(&self, from: &str, to: &str) -> Outcome<(String, String)> {
        let (from, source) = self.existing(from)?;
        let (to, target) = self.place(to)?;
        if extension(&from) != extension(&to) {
            return Err(Problem::Extension);
        }
        if from == to {
            return Err(Problem::Exists);
        }
        if std::fs::symlink_metadata(&target).is_ok() && !same_file(&source, &target) {
            return Err(Problem::Exists);
        }
        Ok((from, to))
    }

    /// Đường dẫn cho file mới: đúng đuôi, và đánh số nếu tên đã có.
    pub fn check_create(&self, rel: &str, extensions: &[&str]) -> Outcome<String> {
        let mut rel = rel.trim().to_string();
        if !extensions.contains(&&*extension(&rel)) {
            rel = format!("{rel}.{}", extensions[0]);
        }
        let (rel, path) = self.place(&rel)?;
        if std::fs::symlink_metadata(&path).is_err() {
            return Ok(rel);
        }
        let ext = extension(&rel);
        let stem = &rel[..rel.len() - ext.len() - 1];
        let free = |r: &String| self.place(r).is_ok_and(|(_, p)| std::fs::symlink_metadata(p).is_err());
        (2..100).map(|n| format!("{stem} ({n}).{ext}")).find(free).ok_or(Problem::Exists)
    }

    /// Tạo các thư mục cha còn thiếu; trả về những thư mục vừa tạo để hoàn tác được.
    fn parents(&self, rel: &str) -> Outcome<Vec<String>> {
        let mut made = vec![];
        let Some((dirs, _)) = rel.rsplit_once('/') else { return Ok(made) };
        let mut so_far = String::new();
        for name in dirs.split('/') {
            if !so_far.is_empty() {
                so_far.push('/');
            }
            so_far += name;
            match std::fs::create_dir(self.0.join(&so_far)) {
                Ok(()) => made.push(so_far.clone()),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    self.drop_empty(&made);
                    return Err(io(&e));
                }
            }
        }
        Ok(made)
    }

    fn drop_empty(&self, made: &[String]) {
        for dir in made.iter().rev() {
            // Chỉ xóa được thư mục rỗng.
            let _ = std::fs::remove_dir(self.0.join(dir));
        }
    }

    pub fn rename(&self, from: &str, to: &str) -> Outcome<Vec<String>> {
        let (from, to) = self.check_move(from, to)?;
        let made = self.parents(&to)?;
        std::fs::rename(self.0.join(from), self.0.join(to)).map_err(|e| {
            self.drop_empty(&made);
            io(&e)
        })?;
        Ok(made)
    }

    pub fn create(&self, rel: &str, bytes: &[u8]) -> Outcome<Vec<String>> {
        let (rel, path) = self.place(rel)?;
        let made = self.parents(&rel)?;
        let written = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut f| {
            f.write_all(bytes).and_then(|()| f.sync_all()).inspect_err(|_| {
                let _ = std::fs::remove_file(&path);
            })
        });
        written.map_err(|e| {
            self.drop_empty(&made);
            io(&e)
        })?;
        Ok(made)
    }

    pub fn undo_rename(&self, from: &str, to: &str, made: &[String]) -> Outcome<()> {
        self.rename(to, from)?;
        self.drop_empty(made);
        Ok(())
    }

    /// Bỏ một file trợ lý đã tạo, chỉ khi nó còn y nguyên.
    pub fn undo_create(&self, rel: &str, hash: &str, made: &[String]) -> Outcome<()> {
        let (_, path) = self.existing(rel)?;
        if digest(&std::fs::read(&path).map_err(|e| io(&e))?) != hash {
            return Err(Problem::Changed);
        }
        std::fs::remove_file(&path).map_err(|e| io(&e))?;
        self.drop_empty(made);
        Ok(())
    }
}

/// Đổi chữ hoa thành thường trên ổ không phân biệt hoa thường: đích "đã có" chính là file nguồn.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> (tempfile::TempDir, Folder) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("Công việc");
        std::fs::create_dir_all(root.join("Cũ")).unwrap();
        for f in ["Hợp đồng.docx", "Cũ/a.txt", ".bí mật.txt", "../ngoài.txt"] {
            std::fs::write(root.join(f), f).unwrap();
        }
        let f = Folder::open(&root).unwrap();
        (dir, f)
    }

    #[test]
    fn nothing_outside_the_folder_can_be_named() {
        let (_dir, f) = folder();
        assert_eq!(f.list(), ["Hợp đồng.docx", "Cũ/a.txt"]);
        for bad in
            ["../ngoài.txt", "/etc/hosts", "Cũ/../../ngoài.txt", ".bí mật.txt", "Cũ/.x/b.txt", "", ".", "a\0b.txt"]
        {
            assert!(f.existing(bad).is_err(), "{bad}");
            assert!(f.check_create(bad, &["txt"]).is_err(), "{bad}");
            assert!(f.check_move("Cũ/a.txt", bad).is_err(), "{bad}");
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(f.0.parent().unwrap(), f.0.join("lối ra")).unwrap();
            std::os::unix::fs::symlink(f.0.join("../ngoài.txt"), f.0.join("tắt.txt")).unwrap();
            assert_eq!(f.existing("lối ra/ngoài.txt"), Err(Problem::Outside));
            assert_eq!(f.existing("tắt.txt"), Err(Problem::Outside));
            assert_eq!(f.create("lối ra/mới.txt", b"x"), Err(Problem::Outside));
            assert_eq!(f.rename("Cũ/a.txt", "lối ra/a.txt"), Err(Problem::Outside));
            assert_eq!(f.list().len(), 2);
        }
    }

    #[test]
    fn changes_never_overwrite_and_can_be_undone() {
        let (_dir, f) = folder();
        std::fs::write(f.0.join("b.txt"), "b").unwrap();
        assert_eq!(f.rename("b.txt", "Cũ/a.txt"), Err(Problem::Exists));
        assert_eq!(f.check_move("b.txt", "b.command"), Err(Problem::Extension));
        assert_eq!(f.check_create("b.txt", &["md", "txt"]).unwrap(), "b (2).txt");
        assert_eq!(f.check_create("báo cáo", &["docx"]).unwrap(), "báo cáo.docx");
        assert_eq!(f.create("b.txt", b"x"), Err(Problem::Exists));

        let made = f.rename("b.txt", "2026/Quý 1/b.txt").unwrap();
        assert_eq!(made, ["2026", "2026/Quý 1"]);
        f.undo_rename("b.txt", "2026/Quý 1/b.txt", &made).unwrap();
        assert!(f.0.join("b.txt").is_file() && !f.0.join("2026").exists());

        let made = f.create("Mới/c.txt", b"c").unwrap();
        assert_eq!(f.undo_create("Mới/c.txt", &digest(b"other"), &made), Err(Problem::Changed));
        f.undo_create("Mới/c.txt", &digest(b"c"), &made).unwrap();
        assert!(!f.0.join("Mới").exists());
        // Đổi riêng hoa thường vẫn được, kể cả trên ổ không phân biệt.
        f.rename("b.txt", "B.txt").unwrap();
        assert!(f.list().contains(&"B.txt".to_string()));
    }

    #[test]
    fn whole_disks_and_app_data_are_refused() {
        let (dir, f) = folder();
        let data = dir.path().join("dữ liệu");
        std::fs::create_dir(&data).unwrap();
        assert!(choose(&f.0, &data).is_ok());
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        for bad in [Path::new("/"), &home, home.parent().unwrap(), dir.path(), &data] {
            assert!(matches!(choose(bad, &data), Err(Error::FolderTooWide)), "{}", bad.display());
        }
        assert!(matches!(choose(&f.0.join("không có"), &data), Err(Error::FolderGone)));
    }
}
