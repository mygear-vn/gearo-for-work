//! Cài engine từ gói phát hành chính thức đã khớp SHA-256.

use crate::EngineEntry;
use gfw_core::{Error, Result};
use std::io::{Read, Seek};
use std::path::{Component, Path, PathBuf};

/// Bản CUDA cùng thư viện của NVIDIA giải nén ra khoảng 1,5 GB.
const MAX_UNPACKED: u64 = 4_000_000_000;
const MAX_ENTRIES: usize = 2_000;

fn server(entry: &EngineEntry) -> &'static str {
    if entry.os == "windows" { "llama-server.exe" } else { "llama-server" }
}

/// Nơi lưu tạm gói thứ `i` khi đang tải.
pub fn package(engines_dir: &Path, entry: &EngineEntry, i: usize) -> PathBuf {
    engines_dir.join(format!("{}.{i}.package", entry.id))
}

/// Đường dẫn tới `llama-server` nếu engine đã cài xong.
pub fn installed(engines_dir: &Path, entry: &EngineEntry) -> Option<PathBuf> {
    let exe = engines_dir.join(&entry.id).join(server(entry));
    exe.is_file().then_some(exe)
}

/// Giải nén vào thư mục tạm rồi đổi tên, nên không bao giờ có bản cài dở dang.
pub fn install(archives: &[PathBuf], engines_dir: &Path, entry: &EngineEntry) -> Result<PathBuf> {
    let staging = engines_dir.join(format!("{}.staging", entry.id));
    let target = engines_dir.join(&entry.id);
    for d in [&staging, &target] {
        if d.exists() {
            std::fs::remove_dir_all(d)?;
        }
    }
    gfw_core::private_dir(&staging)?;
    let server = server(entry);
    let mut budget = MAX_UNPACKED;
    let unpacked = archives.iter().try_for_each(|a| unpack(a, &staging, &mut budget));
    let result = unpacked.and_then(|()| {
        if !staging.join(server).is_file() {
            return Err(Error::InvalidFile(format!("{server} not found in package")));
        }
        Ok(std::fs::rename(&staging, &target)?)
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result.map(|()| target.join(server))
}

fn bad(what: &str, p: &Path) -> Error {
    Error::UnsafeArchive(format!("{what}: {}", p.display()))
}

/// Gói của llama.cpp phẳng: file cùng cấp, có hoặc không có một thư mục gốc.
/// Mọi thứ khác bị từ chối thay vì cố xử lý.
fn unpack(archive: &Path, out: &Path, budget: &mut u64) -> Result<()> {
    let mut file = std::fs::File::open(archive)?;
    let mut magic = [0; 2];
    file.read_exact(&mut magic)?;
    file.rewind()?;
    if &magic == b"PK" { unzip(file, out, budget) } else { untar(file, out, budget) }
}

/// Tạo file mới, không bao giờ ghi đè hay ghi quá phần còn lại của `budget`.
fn write(from: &mut impl Read, dest: &Path, budget: &mut u64) -> Result<std::fs::File> {
    if dest.symlink_metadata().is_ok() {
        return Err(bad("duplicate entry", dest));
    }
    let mut file = std::fs::File::create_new(dest)?;
    let written = std::io::copy(&mut from.take(*budget + 1), &mut file)?;
    *budget = budget.checked_sub(written).ok_or_else(|| bad("too large", dest))?;
    Ok(file)
}

fn unzip(file: std::fs::File, out: &Path, budget: &mut u64) -> Result<()> {
    let broken = |e: zip::result::ZipError| Error::InvalidFile(e.to_string());
    let mut zip = zip::ZipArchive::new(file).map_err(broken)?;
    if zip.len() > MAX_ENTRIES {
        return Err(bad("too many entries", out));
    }
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(broken)?;
        let name = entry.name().map_err(broken)?.into_owned();
        // Dấu ":" chỉ ổ đĩa hoặc luồng phụ của NTFS.
        if !entry.is_file() || name.contains(['/', '\\', ':']) || name == ".." || name == "." {
            return Err(bad("unexpected path", Path::new(&name)));
        }
        write(&mut entry, &out.join(name), budget)?;
    }
    Ok(())
}

fn untar(file: std::fs::File, out: &Path, budget: &mut u64) -> Result<()> {
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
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
        if kind.is_file() {
            let mode = entry.header().mode()?;
            let file = write(&mut entry, &dest, budget)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let exec = if mode & 0o100 != 0 { 0o700 } else { 0o600 };
                file.set_permissions(std::fs::Permissions::from_mode(exec))?;
            }
            #[cfg(not(unix))]
            let _ = (mode, file);
        } else if kind.is_symlink() {
            let link = entry.link_name()?.ok_or_else(|| bad("empty link", &path))?;
            let link_parts: Vec<_> = link.components().collect();
            if !matches!(link_parts[..], [Component::Normal(_)]) {
                return Err(bad("link leaves the folder", &path));
            }
            if dest.symlink_metadata().is_ok() {
                return Err(bad("duplicate entry", &path));
            }
            #[cfg(unix)]
            std::os::unix::fs::symlink(&link, &dest)?;
            #[cfg(not(unix))]
            return Err(bad("links are not supported here", &path));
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
        let exe = install(&[a], dir.path(), entry).unwrap();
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
            let r = install(&[a], &engines, &catalog().engines[0]);
            assert!(matches!(r, Err(Error::UnsafeArchive(_))), "{case:?}: {r:?}");
            assert_eq!(std::fs::read_dir(&engines).unwrap().count(), 0, "{case:?}");
            assert!(!dir.path().join("evil").exists());
        }
    }

    fn zipped(dir: &Path, name: &str, entries: &[&str]) -> PathBuf {
        use std::io::Write;
        let path = dir.join(name);
        let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        for e in entries {
            z.start_file(*e, zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(e.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        path
    }

    #[test]
    fn windows_package_and_its_runtime_share_a_folder() {
        let entry = catalog().engines.iter().find(|e| e.os == "windows" && e.files.len() == 2).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let main = zipped(dir.path(), "a", &["llama-server.exe", "ggml-cuda.dll"]);
        let runtime = zipped(dir.path(), "b", &["cudart64_13.dll"]);
        let exe = install(&[main.clone(), runtime], dir.path(), entry).unwrap();
        assert!(exe.with_file_name("cudart64_13.dll").is_file() && exe.with_file_name("ggml-cuda.dll").is_file());

        for evil in ["../x.dll", "a/b.dll", "C:x.dll", "a\\b.dll", "llama-server.exe"] {
            let engines = dir.path().join("engines");
            std::fs::create_dir_all(&engines).unwrap();
            let runtime = zipped(dir.path(), "c", &[evil]);
            let r = install(&[main.clone(), runtime], &engines, entry);
            assert!(matches!(r, Err(Error::UnsafeArchive(_))), "{evil}: {r:?}");
            assert_eq!(std::fs::read_dir(&engines).unwrap().count(), 0, "{evil}");
        }
    }
}
