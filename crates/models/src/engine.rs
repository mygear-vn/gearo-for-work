//! Cài engine từ gói phát hành chính thức đã khớp SHA-256.

use crate::EngineEntry;
use gfw_core::{Error, Result};
use std::path::{Component, Path, PathBuf};

const MAX_UNPACKED: u64 = 1_000_000_000;
const MAX_ENTRIES: usize = 2_000;
const SERVER: &str = "llama-server";

/// Đường dẫn tới `llama-server` nếu engine đã cài xong.
pub fn installed(engines_dir: &Path, entry: &EngineEntry) -> Option<PathBuf> {
    let exe = engines_dir.join(&entry.id).join(SERVER);
    exe.is_file().then_some(exe)
}

/// Giải nén vào thư mục tạm rồi đổi tên, nên không bao giờ có bản cài dở dang.
pub fn install(archive: &Path, engines_dir: &Path, entry: &EngineEntry) -> Result<PathBuf> {
    let staging = engines_dir.join(format!("{}.staging", entry.id));
    let target = engines_dir.join(&entry.id);
    for d in [&staging, &target] {
        if d.exists() {
            std::fs::remove_dir_all(d)?;
        }
    }
    gfw_core::private_dir(&staging)?;
    let result = unpack(archive, &staging).and_then(|()| {
        if !staging.join(SERVER).is_file() {
            return Err(Error::InvalidFile(format!("{SERVER} not found in package")));
        }
        Ok(std::fs::rename(&staging, &target)?)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result.map(|()| target.join(SERVER))
}

/// Gói của llama.cpp phẳng: một thư mục gốc, bên trong là file và symlink cùng cấp.
/// Mọi thứ khác bị từ chối thay vì cố xử lý.
fn unpack(archive: &Path, out: &Path) -> Result<()> {
    let bad = |what: &str, p: &Path| Error::UnsafeArchive(format!("{what}: {}", p.display()));
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(std::fs::File::open(archive)?));
    let mut total = 0u64;
    for (i, entry) in tar.entries()?.enumerate() {
        let mut entry = entry?;
        let path = entry.path()?.into_owned();
        if i >= MAX_ENTRIES {
            return Err(bad("too many entries", &path));
        }
        let kind = entry.header().entry_type();
        let parts: Vec<_> = path.components().collect();
        if kind.is_dir() && matches!(parts[..], [Component::Normal(_)]) {
            continue;
        }
        let [Component::Normal(_), Component::Normal(name)] = parts[..] else {
            return Err(bad("unexpected path", &path));
        };
        let dest = out.join(name);
        if dest.symlink_metadata().is_ok() {
            return Err(bad("duplicate entry", &path));
        }
        if kind.is_file() {
            total = total.saturating_add(entry.size());
            if total > MAX_UNPACKED {
                return Err(bad("too large", &path));
            }
            let mode = entry.header().mode()?;
            let mut file = std::fs::File::create_new(&dest)?;
            std::io::copy(&mut entry, &mut file)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let exec = if mode & 0o100 != 0 { 0o700 } else { 0o600 };
                file.set_permissions(std::fs::Permissions::from_mode(exec))?;
            }
            #[cfg(not(unix))]
            let _ = mode;
        } else if kind.is_symlink() {
            let link = entry.link_name()?.ok_or_else(|| bad("empty link", &path))?;
            let link_parts: Vec<_> = link.components().collect();
            if !matches!(link_parts[..], [Component::Normal(_)]) {
                return Err(bad("link leaves the folder", &path));
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &dest)?;
        } else {
            return Err(bad("unsupported entry", &path));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog;
    use flate2::{Compression, write::GzEncoder};
    use tar::{Builder, EntryType, Header};

    fn archive(dir: &Path, entries: &[(&str, EntryType, &str)]) -> PathBuf {
        let path = dir.join("a.tgz");
        let mut b = Builder::new(GzEncoder::new(std::fs::File::create(&path).unwrap(), Compression::fast()));
        for (name, kind, data) in entries {
            let mut h = Header::new_gnu();
            h.set_entry_type(*kind);
            h.set_mode(0o755);
            // Ghi thẳng tên vào header để tạo được cả đường dẫn độc hại.
            h.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
            if *kind == EntryType::Symlink {
                h.set_link_name(data).unwrap();
                h.set_size(0);
                h.set_cksum();
                b.append(&h, std::io::empty()).unwrap();
            } else {
                h.set_size(data.len() as u64);
                h.set_cksum();
                b.append(&h, data.as_bytes()).unwrap();
            }
        }
        b.into_inner().unwrap().finish().unwrap();
        path
    }

    #[test]
    fn installs_a_flat_package() {
        let dir = tempfile::tempdir().unwrap();
        let a = archive(
            dir.path(),
            &[
                ("p/llama-server", EntryType::Regular, "bin"),
                ("p/lib.1", EntryType::Regular, "lib"),
                ("p/lib", EntryType::Symlink, "lib.1"),
            ],
        );
        let entry = &catalog().engines[0];
        let exe = install(&a, dir.path(), entry).unwrap();
        assert_eq!(installed(dir.path(), entry), Some(exe.clone()));
        assert_eq!(std::fs::read(exe.with_file_name("lib")).unwrap(), b"lib");
    }

    #[test]
    fn hostile_packages_are_rejected_and_leave_nothing() {
        let cases: [(&str, EntryType, &str); 6] = [
            ("../evil", EntryType::Regular, "x"),
            ("p/../../evil", EntryType::Regular, "x"),
            ("/tmp/gfw-evil", EntryType::Regular, "x"),
            ("p/link", EntryType::Symlink, "/etc/passwd"),
            ("p/link", EntryType::Symlink, "../../x"),
            ("p/dev", EntryType::Fifo, ""),
        ];
        for case in cases {
            let dir = tempfile::tempdir().unwrap();
            let a = archive(dir.path(), &[("p/llama-server", EntryType::Regular, "bin"), case]);
            let engines = dir.path().join("engines");
            std::fs::create_dir(&engines).unwrap();
            let r = install(&a, &engines, &catalog().engines[0]);
            assert!(matches!(r, Err(Error::UnsafeArchive(_))), "{case:?}: {r:?}");
            assert_eq!(std::fs::read_dir(&engines).unwrap().count(), 0, "{case:?}");
            assert!(!dir.path().join("evil").exists());
        }
    }
}
