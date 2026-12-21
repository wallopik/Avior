use serde_json::{Value, json};
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_FILE: u64 = 128 * 1024 * 1024;
const MAX_TOTAL: u64 = 2 * 1024 * 1024 * 1024;

pub fn fingerprint(data: &[u8]) -> u32 {
    let data: Vec<u8> = data
        .iter()
        .copied()
        .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
        .collect();
    let m = 0x5bd1e995u32;
    let mut h = 1u32 ^ data.len() as u32;
    let (chunks, tail) = data.as_chunks::<4>();
    for chunk in chunks {
        let mut k = u32::from_le_bytes(*chunk);
        k = k.wrapping_mul(m);
        k ^= k >> 24;
        k = k.wrapping_mul(m);
        h = h.wrapping_mul(m) ^ k;
    }
    if !tail.is_empty() {
        for (i, b) in tail.iter().enumerate() {
            h ^= u32::from(*b) << (8 * i);
        }
        h = h.wrapping_mul(m);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(m);
    h ^ (h >> 15)
}

pub fn scan(root: &Path) -> Result<Value, String> {
    let mut collectors = Vec::new();
    let mut total = 0u64;
    for (folder, extension) in [("mods", "jar"), ("resourcepacks", "zip")] {
        let dir = root.join(folder);
        let metadata = match fs::symlink_metadata(&dir) {
            Ok(value) => value,
            Err(error)
                if error.kind() == std::io::ErrorKind::NotFound && folder == "resourcepacks" =>
            {
                collectors.push(json!({"id":"minecraft.resourcepacks", "status":"skipped", "reason":"directory_missing", "files":[], "skipped_links":0}));
                continue;
            }
            Err(_) => return Err(format!("Не удалось открыть папку {folder}")),
        };
        if is_link(&metadata) || !metadata.is_dir() {
            return Err(format!("Недопустимая папка {folder}"));
        }
        let mut files = Vec::new();
        let mut skipped = 0;
        for (index, entry) in fs::read_dir(dir)
            .map_err(|_| "Ошибка чтения папки")?
            .enumerate()
        {
            if index >= 10_000 {
                return Err("Слишком много файлов".into());
            }
            let entry = entry.map_err(|_| "Ошибка чтения файла")?;
            let path = entry.path();
            if !path
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
            {
                continue;
            }
            let meta = fs::symlink_metadata(&path).map_err(|_| "Ошибка чтения файла")?;
            if is_link(&meta) {
                skipped += 1;
                continue;
            }
            if !meta.is_file() {
                continue;
            }
            if meta.len() > MAX_FILE {
                return Err("Файл превышает лимит 128 МиБ".into());
            }
            let mut options = fs::OpenOptions::new();
            options.read(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.custom_flags(libc::O_NOFOLLOW);
            }
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                options.custom_flags(0x00200000);
            }
            let file = options.open(&path).map_err(|_| "Ошибка открытия файла")?;
            let opened = file.metadata().map_err(|_| "Ошибка чтения файла")?;
            if is_link(&opened) || !opened.is_file() || !same_file(&meta, &opened) {
                return Err("Файл изменился во время проверки".into());
            }
            let mut data = Vec::new();
            (&file)
                .take(MAX_FILE + 1)
                .read_to_end(&mut data)
                .map_err(|_| "Ошибка чтения файла")?;
            let after = file.metadata().map_err(|_| "Ошибка чтения файла")?;
            if opened.len() != after.len() || opened.modified().ok() != after.modified().ok() {
                return Err("Файл изменился во время проверки".into());
            }
            total += data.len() as u64;
            if data.len() as u64 > MAX_FILE || total > MAX_TOTAL {
                return Err("Превышен лимит сбора".into());
            }
            let name = entry
                .file_name()
                .into_string()
                .map_err(|_| "Недопустимое имя файла")?;
            files.push(json!({"name":name, "sha512":format!("{:x}", Sha512::digest(&data)), "fingerprint":fingerprint(&data)}));
        }
        files.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        collectors.push(json!({"id":format!("minecraft.{folder}"), "status":"ok", "files":files, "skipped_links":skipped}));
    }
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Ошибка часов")?
        .as_secs();
    Ok(
        json!({"schema_version":2, "client_version":"0.1.0", "created_at":created_at, "collectors":collectors}),
    )
}

fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.file_type().is_symlink()
    }
}

fn same_file(before: &fs::Metadata, after: &fs::Metadata) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        before.dev() == after.dev() && before.ino() == after.ino()
    }
    #[cfg(not(unix))]
    {
        before.len() == after.len() && before.modified().ok() == after.modified().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fingerprint_ignores_whitespace() {
        assert_eq!(fingerprint(b"a b\nc\td\r"), fingerprint(b"abcd"));
        assert_ne!(fingerprint(b"abcd"), fingerprint(b"abce"));
        assert_eq!(fingerprint(b""), 1540447798);
        assert_eq!(fingerprint(b"abcd"), 3376380438);
        assert_eq!(fingerprint(b"a b\nc"), 1621425345);
    }
}
