//! Read Electron metadata without executing a launcher or unpacking the app.
use serde::Deserialize;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Deserialize)]
struct Package {
    version: String,
}

const MAX_PACKAGE: u64 = 1024 * 1024;

fn package(reader: impl Read) -> Option<String> {
    let pkg: Package = serde_json::from_reader(reader.take(MAX_PACKAGE)).ok()?;
    (!pkg.version.is_empty() && pkg.version.len() <= 128).then_some(pkg.version)
}

fn packed(mut file: File) -> Option<String> {
    // ASAR stores two little-endian Pickles. The offset in the JSON index
    // starts after the padded second Pickle, not at the end of the JSON.
    let mut prefix = [0; 16];
    file.read_exact(&mut prefix).ok()?;
    let word = |i| u32::from_le_bytes(prefix[i..i + 4].try_into().unwrap()) as u64;
    let header = word(4);
    let len = word(12);
    if word(0) != 4
        || header != word(8) + 4
        || header != 8 + len.next_multiple_of(4)
        || len > 8 * 1024 * 1024
    {
        return None;
    }
    let mut bytes = vec![0; len as usize];
    file.read_exact(&mut bytes).ok()?;
    let index: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let entry = index.pointer("/files/package.json")?;
    let offset = entry.get("offset")?.as_str()?.parse::<u64>().ok()?;
    let size = entry.get("size")?.as_u64()?;
    let start = (8 + header).checked_add(offset)?;
    if size > MAX_PACKAGE || start.checked_add(size)? > file.metadata().ok()?.len() {
        return None;
    }
    file.seek(SeekFrom::Start(start)).ok()?;
    package(file.take(size))
}

pub(super) fn read(root: &Path) -> Option<String> {
    let loose = |path| File::open(root.join(path)).ok().and_then(package);
    loose("resources/app/package.json")
        .or_else(|| {
            File::open(root.join("resources/app.asar"))
                .ok()
                .and_then(packed)
        })
        .or_else(|| loose("package.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncated_or_oversized_asar_allows_loose_fallback() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir(root.join("resources")).unwrap();
        let archive = root.join("resources/app.asar");
        std::fs::write(&archive, [4, 0, 0, 0]).unwrap();
        assert_eq!(read(root), None);
        let size = 16 * 1024 * 1024;
        let prefix: Vec<_> = [4, size + 8, size + 4, size]
            .into_iter()
            .flat_map(u32::to_le_bytes)
            .collect();
        std::fs::write(&archive, prefix).unwrap();
        std::fs::write(root.join("package.json"), br#"{"version":"2.0.11"}"#).unwrap();
        assert_eq!(read(root).as_deref(), Some("2.0.11"));
    }
}
