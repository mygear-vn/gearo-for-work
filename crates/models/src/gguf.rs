//! Đọc phần đầu file GGUF để kiểm tra file người dùng chọn. Coi file là dữ liệu không tin cậy:
//! mọi độ dài đều bị giới hạn và không cấp phát theo số liệu trong file.

use gfw_core::{Error, Result};
use std::io::{BufReader, Read};
use std::path::Path;

#[derive(Debug, PartialEq)]
pub struct Info {
    pub architecture: String,
    pub name: Option<String>,
    pub context_max: u32,
}

const MAX_STRING: u64 = 1 << 20;
const MAX_KEYS: u64 = 10_000;

fn bad(d: &str) -> Error {
    Error::InvalidFile(d.into())
}

struct Reader<R>(R);

impl<R: Read> Reader<R> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut b = [0; N];
        self.0.read_exact(&mut b).map_err(|_| bad("GGUF header is truncated"))?;
        Ok(b)
    }
    fn u32(&mut self) -> Result<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn u64(&mut self) -> Result<u64> {
        self.array().map(u64::from_le_bytes)
    }
    fn string(&mut self) -> Result<String> {
        let len = self.u64()?;
        if len > MAX_STRING {
            return Err(bad("GGUF string is too long"));
        }
        let mut b = vec![0; len as usize];
        self.0.read_exact(&mut b).map_err(|_| bad("GGUF header is truncated"))?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    }
    fn skip(&mut self, n: u64) -> Result<()> {
        match std::io::copy(&mut self.0.by_ref().take(n), &mut std::io::sink())? {
            read if read == n => Ok(()),
            _ => Err(bad("GGUF header is truncated")),
        }
    }
    fn skip_value(&mut self, kind: u32) -> Result<()> {
        match kind {
            8 => {
                let len = self.u64()?;
                self.skip(len)
            }
            9 => {
                let item = self.u32()?;
                let count = self.u64()?;
                if item == 9 {
                    return Err(bad("nested GGUF arrays are not supported"));
                }
                if item == 8 {
                    // Mỗi vòng đọc ít nhất 8 byte nên vòng lặp luôn dừng ở cuối file.
                    for _ in 0..count {
                        self.skip_value(8)?;
                    }
                    return Ok(());
                }
                self.skip(count.checked_mul(width(item)?).ok_or_else(|| bad("GGUF array is too long"))?)
            }
            k => self.skip(width(k)?),
        }
    }
}

fn width(kind: u32) -> Result<u64> {
    Ok(match kind {
        0 | 1 | 7 => 1,
        2 | 3 => 2,
        4..=6 => 4,
        10..=12 => 8,
        _ => return Err(bad("unknown GGUF value type")),
    })
}

pub fn inspect(path: &Path) -> Result<Info> {
    parse(BufReader::with_capacity(1 << 16, std::fs::File::open(path)?))
}

fn parse(r: impl Read) -> Result<Info> {
    let mut r = Reader(r);
    if r.array().ok() != Some(*b"GGUF") {
        return Err(bad("not a GGUF file"));
    }
    if !(2..=3).contains(&r.u32()?) {
        return Err(bad("unsupported GGUF version"));
    }
    let _tensors = r.u64()?;
    let keys = r.u64()?;
    if keys > MAX_KEYS {
        return Err(bad("too many GGUF keys"));
    }
    let (mut arch, mut name, mut context) = (None, None, None);
    for _ in 0..keys {
        let key = r.string()?;
        let kind = r.u32()?;
        match (key.as_str(), kind) {
            ("general.architecture", 8) => arch = Some(r.string()?),
            ("general.name", 8) => name = Some(r.string()?),
            (k, 4) if k.ends_with(".context_length") => context = Some(r.u32()?),
            (k, 10) if k.ends_with(".context_length") => context = u32::try_from(r.u64()?).ok(),
            _ => r.skip_value(kind)?,
        }
        if arch.is_some() && name.is_some() && context.is_some() {
            break;
        }
    }
    match (arch, context) {
        (Some(architecture), Some(context_max)) if context_max > 0 => Ok(Info { architecture, name, context_max }),
        _ => Err(bad("not a language model (no context length)")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &str) -> Vec<u8> {
        [&(v.len() as u64).to_le_bytes()[..], v.as_bytes()].concat()
    }

    fn sample() -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(4u64.to_le_bytes());
        b.extend([s("general.architecture"), 8u32.to_le_bytes().into(), s("qwen3")].concat());
        // Mảng chuỗi đứng trước để kiểm tra việc bỏ qua giá trị.
        b.extend(
            [s("x"), 9u32.to_le_bytes().into(), 8u32.to_le_bytes().into(), 2u64.to_le_bytes().into(), s("a"), s("bc")]
                .concat(),
        );
        b.extend([s("qwen3.context_length"), 4u32.to_le_bytes().into(), 40960u32.to_le_bytes().into()].concat());
        b.extend([s("general.name"), 8u32.to_le_bytes().into(), s("Thử")].concat());
        b
    }

    #[test]
    fn reads_metadata() {
        let i = parse(&sample()[..]).unwrap();
        assert_eq!(i, Info { architecture: "qwen3".into(), name: Some("Thử".into()), context_max: 40960 });
    }

    #[test]
    fn malformed_files_error_without_panicking() {
        let good = sample();
        for cut in 0..good.len() {
            assert!(parse(&good[..cut]).is_err(), "cắt tại {cut}");
        }
        let mut huge = good.clone();
        huge[24..32].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(parse(&huge[..]).is_err());
        assert!(parse(&b"%PDF-1.7 ..."[..]).is_err());
    }
}
