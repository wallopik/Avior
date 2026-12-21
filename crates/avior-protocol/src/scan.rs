use serde_json::{Value, json};
use sha2::{Digest, Sha512};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

const MAX_TOTAL: u64 = 16 * 1024 * 1024 * 1024;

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

// MurmurHash2 includes the filtered length in its initial state, so it needs a
// second pass over the file. Keep only a partial word between reads.
fn fingerprint_reader(
    mut reader: impl Read,
    filtered_len: u32,
    expected_hash: &[u8],
) -> Result<u32, String> {
    let m = 0x5bd1e995u32;
    let mut h = 1u32 ^ filtered_len;
    let mut word = [0u8; 4];
    let mut used = 0;
    let mut buffer = [0u8; 65536];
    let mut hash = Sha512::new();
    loop {
        let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        for &byte in &buffer[..n] {
            if matches!(byte, 9 | 10 | 13 | 32) {
                continue;
            }
            word[used] = byte;
            used += 1;
            if used == 4 {
                let mut k = u32::from_le_bytes(word);
                k = k.wrapping_mul(m);
                k ^= k >> 24;
                k = k.wrapping_mul(m);
                h = h.wrapping_mul(m) ^ k;
                used = 0;
            }
        }
    }
    if hash.finalize().as_slice() != expected_hash {
        return Err("Файл изменился во время проверки".into());
    }
    if used != 0 {
        for (i, byte) in word[..used].iter().enumerate() {
            h ^= u32::from(*byte) << (8 * i);
        }
        h = h.wrapping_mul(m);
    }
    h ^= h >> 13;
    h = h.wrapping_mul(m);
    Ok(h ^ (h >> 15))
}

pub fn scan(root: &Path) -> Result<Value, String> {
    scan_many(&[root.to_owned()])
}

pub fn scan_many(roots: &[std::path::PathBuf]) -> Result<Value, String> {
    let pattern=regex::Regex::new(r"(?i)(?:^|[^a-z0-9])(?:wurst|meteor(?:[ _-]?client)?|liquidbounce(?:nextgen)?|impact|aristois|bleachhack|inertia|future|rusherhack|vape(?:lite|v4)?|sigma|baritone|thunderhack|celestial|expensive|matix|killaura|x[ _-]?ray|zeroday|raven(?:bplus|b3)?|prestige|doomsday|nursultan|wildclient|catlean|excellent|akrien|wexside|ares)(?:client)?(?:$|[^a-z]|[0-9])").unwrap();
    let (mut mods, mut packs, mut jars, mut hits) = (vec![], vec![], vec![], vec![]);
    let mut skipped = 0;
    let mut total = 0;
    let mut entries = 0;
    let mut roots = roots.to_vec();
    roots.sort();
    roots.dedup();
    if roots.is_empty() {
        return Err("Выберите инстанс".into());
    }
    for root in &roots {
        if !root.is_absolute() || !crate::discovery::instance(root) {
            return Err(format!("Не найден инстанс Minecraft в {}", root.display()));
        }
        let mut stack = vec![root.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir).map_err(|e| format!("{} — {e}", dir.display()))? {
                entries += 1;
                if entries > 500_000 {
                    return Err("Слишком много записей".into());
                }
                let entry = entry.map_err(|e| e.to_string())?;
                let path = entry.path();
                let kind = entry.file_type().map_err(|e| e.to_string())?;
                if kind.is_symlink()
                    || (cfg!(windows)
                        && is_link(&fs::symlink_metadata(&path).map_err(|e| e.to_string())?))
                {
                    skipped += 1;
                    continue;
                }
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| "Недопустимое имя файла")?;
                let rel = path.strip_prefix(root).unwrap();
                if kind.is_dir() && roots.binary_search(&path).is_ok() {
                    continue;
                }
                if let Some(m) = pattern.find(&name) {
                    if hits.len() >= 5000 {
                        return Err("Слишком много совпадений".into());
                    }
                    hits.push(json!({"path":path,"match":m.as_str().trim_matches(|c:char|!c.is_alphanumeric()),"directory":kind.is_dir()}));
                }
                if kind.is_dir() {
                    stack.push(path);
                    continue;
                }
                let under = |folder: &str| {
                    rel.components()
                        .next()
                        .is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(folder))
                };
                let jar = path
                    .extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case("jar"));
                let pack = under("resourcepacks")
                    && path
                        .extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("zip"));
                if !kind.is_file() || !(jar || pack) {
                    continue;
                }
                let is_mod = jar
                    && rel
                        .components()
                        .any(|c| c.as_os_str().eq_ignore_ascii_case("mods"))
                    && !rel.components().any(|c| {
                        ["libs", "lib", "libraries"]
                            .iter()
                            .any(|f| c.as_os_str().eq_ignore_ascii_case(f))
                    });
                let meta = fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
                if is_link(&meta) || !meta.is_file() {
                    return Err("Файл изменился".into());
                }
                if total + meta.len() > MAX_TOTAL || mods.len() + packs.len() + jars.len() >= 20000
                {
                    return Err(format!("Превышен лимит сбора — {}", path.display()));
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
                let mut file = options.open(&path).map_err(|_| "Ошибка открытия файла")?;
                let opened = file.metadata().map_err(|_| "Ошибка чтения файла")?;
                if is_link(&opened) || !opened.is_file() || !same_file(&meta, &opened) {
                    return Err("Файл изменился во время проверки".into());
                }
                let mut hash = Sha512::new();
                let mut reader = (&file).take(opened.len().min(MAX_TOTAL - total) + 1);
                let mut filtered_len = 0u32;
                let mut buffer = [0; 65536];
                let mut size = 0;
                loop {
                    let n = reader.read(&mut buffer).map_err(|e| e.to_string())?;
                    if n == 0 {
                        break;
                    }
                    hash.update(&buffer[..n]);
                    size += n as u64;
                    if is_mod {
                        filtered_len = filtered_len.wrapping_add(
                            buffer[..n]
                                .iter()
                                .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
                                .count() as u32,
                        );
                    }
                }
                let digest = hash.finalize();
                let fingerprint = if is_mod {
                    file.seek(SeekFrom::Start(0)).map_err(|e| e.to_string())?;
                    Some(fingerprint_reader(
                        (&file).take(opened.len() + 1),
                        filtered_len,
                        &digest,
                    )?)
                } else {
                    None
                };
                let after = file.metadata().map_err(|_| "Ошибка чтения файла")?;
                if opened.len() != after.len() || opened.modified().ok() != after.modified().ok() {
                    return Err("Файл изменился во время проверки".into());
                }

                total += size;
                if size != opened.len() || total > MAX_TOTAL {
                    return Err("Размер файла изменился или превышен лимит".into());
                }
                let mut record = json!({"name":name,"path":path,"sha512":format!("{:x}",digest)});
                if let Some(fingerprint) = fingerprint {
                    record["fingerprint"] = fingerprint.into();
                }
                if is_mod {
                    mods.push(record)
                } else if pack {
                    packs.push(record)
                } else {
                    jars.push(record)
                }
            }
        }
    }
    for list in [&mut mods, &mut packs, &mut jars, &mut hits] {
        list.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()))
    }
    let created_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Ошибка часов")?
        .as_secs();
    let report = json!({"schema_version":2,"client_version":env!("CARGO_PKG_VERSION"),"created_at":created_at,"instances":roots,"other_jars":jars,"name_matches":hits,"skipped_links":skipped,
        "collectors":[{"id":"minecraft.mods","status":"ok","files":mods},{"id":"minecraft.resourcepacks","status":"ok","files":[],"inventory":packs}]});
    if serde_json::to_vec(&report).unwrap().len() > 4 * 1024 * 1024 - 4096 {
        return Err("Отчёт больше 4 МиБ. Выберите меньше инстансов".into());
    }
    Ok(report)
}

pub(crate) fn is_link(meta: &fs::Metadata) -> bool {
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
    fn streaming_fingerprint_matches_original_across_buffer_boundaries() {
        for len in [0, 1, 3, 4, 5, 65535, 65536, 65537, 131075] {
            let data: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let filtered_len = data
                .iter()
                .filter(|b| !matches!(b, 9 | 10 | 13 | 32))
                .count() as u32;
            assert_eq!(
                fingerprint_reader(&data[..], filtered_len, &Sha512::digest(&data)).unwrap(),
                fingerprint(&data)
            );
        }
    }

    #[test]
    fn streaming_fingerprint_rejects_changed_file_contents() {
        let expected = Sha512::digest(b"abcd");
        assert!(fingerprint_reader(&b"abce"[..], 4, &expected).is_err());
    }

    #[test]
    fn scan_accepts_mod_larger_than_128_mib() {
        let root = std::env::temp_dir().join(format!("avior-large-mod-{}", std::process::id()));
        fs::create_dir_all(root.join("mods")).unwrap();
        let file = fs::File::create(root.join("mods/large.jar")).unwrap();
        file.set_len(128 * 1024 * 1024 + 1).unwrap();
        let report = scan(&root).unwrap();
        assert_eq!(
            report["collectors"][0]["files"].as_array().unwrap().len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn fingerprint_ignores_whitespace() {
        assert_eq!(fingerprint(b"a b\nc\td\r"), fingerprint(b"abcd"));
        assert_ne!(fingerprint(b"abcd"), fingerprint(b"abce"));
        assert_eq!(fingerprint(b""), 1540447798);
        assert_eq!(fingerprint(b"abcd"), 3376380438);
        assert_eq!(fingerprint(b"a b\nc"), 1621425345);
    }
}

#[test]
fn launcher_layout_and_catalog_scope() {
    let base = std::env::temp_dir().join(format!("avior-layout-{}", std::process::id()));
    let root = base.join("instances/Pack/.minecraft");
    let second = base.join("instances/Vanilla");
    for folder in [
        "mods/1.21",
        "libraries",
        "resourcepacks",
        "mods/libs",
        "config/Wurst",
    ] {
        fs::create_dir_all(root.join(folder)).unwrap();
    }
    fs::create_dir_all(second.join("saves")).unwrap();
    for file in [
        "mods/1.21/Meteor-Client.JAR",
        "libraries/a.jar",
        "mods/libs/b.jar",
        "resourcepacks/a.zip",
        "config/Wurst/settings.json",
    ] {
        fs::write(root.join(file), b"abc").unwrap();
    }
    fs::write(base.join("external.jar"), b"x").unwrap();
    fs::write(second.join("vanilla.jar"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(&base, root.join("link")).unwrap();
    let roots = crate::discovery::discover(&base);
    assert_eq!(roots.len(), 2);
    let r = scan_many(&roots).unwrap();
    let mods = &r["collectors"][0]["files"];
    assert_eq!(mods.as_array().unwrap().len(), 1);
    assert_eq!(
        Path::new(mods[0]["path"].as_str().unwrap()),
        root.join("mods/1.21/Meteor-Client.JAR")
    );
    assert_eq!(mods[0]["sha512"], format!("{:x}", Sha512::digest(b"abc")));
    assert_eq!(r["other_jars"].as_array().unwrap().len(), 3);
    assert_eq!(r["name_matches"].as_array().unwrap().len(), 2);
    assert_eq!(r["collectors"][1]["files"], json!([]));
    assert_eq!(r["collectors"][1]["inventory"].as_array().unwrap().len(), 1);
    fs::remove_dir_all(base).unwrap();
}
