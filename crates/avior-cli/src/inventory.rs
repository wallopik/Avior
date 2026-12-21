use avior_core::{
    CollectorId, CollectorOutcome, CollectorRun, FailureReason, FileInventory, HashedFile,
    SkipReason,
};
use sha2::{Digest, Sha512};
use std::fs::{self, File, Metadata};
use std::io::{self, Read};
use std::path::Path;
use std::time::Instant;

const MAX_ENTRIES: usize = 10_000;
const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

pub fn run(instance: &Path) -> [CollectorRun; 2] {
    [
        run_inventory(
            &instance.join("mods"),
            CollectorId::MinecraftMods,
            "jar",
            CollectorOutcome::Failed {
                reason: FailureReason::ModsDirectoryMissing,
            },
        ),
        run_inventory(
            &instance.join("resourcepacks"),
            CollectorId::MinecraftResourcepacks,
            "zip",
            CollectorOutcome::Skipped {
                reason: SkipReason::DirectoryMissing,
            },
        ),
    ]
}

fn run_inventory(
    directory: &Path,
    id: CollectorId,
    extension: &str,
    on_missing: CollectorOutcome,
) -> CollectorRun {
    let start = Instant::now();
    let outcome = match collect(directory, extension) {
        Ok(Some(data)) => CollectorOutcome::Ok { data },
        Ok(None) => on_missing,
        Err(reason) => CollectorOutcome::Failed { reason },
    };
    CollectorRun {
        id,
        version: 1,
        duration_ms: start.elapsed().as_millis() as u64,
        outcome,
    }
}

fn collect(directory: &Path, extension: &str) -> Result<Option<FileInventory>, FailureReason> {
    let metadata = match fs::symlink_metadata(directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) if error.kind() == io::ErrorKind::NotADirectory => {
            return Err(FailureReason::ExpectedDirectory);
        }
        Err(error) => return Err(io_failure(error)),
    };
    if is_link(&metadata) {
        return Err(FailureReason::UnsafePath);
    }
    if !metadata.is_dir() {
        return Err(FailureReason::ExpectedDirectory);
    }

    let mut files = Vec::new();
    let mut skipped_links = 0;
    let mut remaining = MAX_TOTAL_BYTES;
    for (index, entry) in fs::read_dir(directory).map_err(io_failure)?.enumerate() {
        if index >= MAX_ENTRIES {
            return Err(FailureReason::LimitExceeded);
        }
        let entry = entry.map_err(io_failure)?;
        let name = entry.file_name();
        if !Path::new(&name)
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            continue;
        }

        let metadata = entry.metadata().map_err(io_failure)?;
        if is_link(&metadata) {
            skipped_links += 1;
            continue;
        }
        if !metadata.is_file() {
            continue;
        }

        let name = name
            .into_string()
            .map_err(|_| FailureReason::CollectionFailed)?;
        let (sha512, bytes_read) = hash_file(&entry.path(), remaining.min(MAX_FILE_BYTES))?;
        remaining -= bytes_read;
        files.push(HashedFile { name, sha512 });
    }

    files.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    Ok(Some(FileInventory {
        files,
        skipped_links,
    }))
}

fn hash_file(path: &Path, limit: u64) -> Result<(String, u64), FailureReason> {
    let file = File::open(path).map_err(io_failure)?;
    let metadata = file.metadata().map_err(io_failure)?;
    if !metadata.is_file() {
        return Err(FailureReason::UnsafePath);
    }
    if metadata.len() > limit {
        return Err(FailureReason::LimitExceeded);
    }

    let mut hash = Sha512::new();
    let bytes_read = io::copy(&mut file.take(limit + 1), &mut hash).map_err(io_failure)?;
    if bytes_read > limit {
        return Err(FailureReason::LimitExceeded);
    }
    Ok((format!("{:x}", hash.finalize()), bytes_read))
}

fn is_link(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;

        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.is_symlink()
    }
}

fn io_failure(error: io::Error) -> FailureReason {
    match error.kind() {
        io::ErrorKind::PermissionDenied => FailureReason::AccessDenied,
        _ => FailureReason::CollectionFailed,
    }
}
