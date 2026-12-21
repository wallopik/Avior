#![forbid(unsafe_code)]

use schemars::JsonSchema;
use serde::Serialize;

/// Report format used by the local preview.
#[derive(Debug, JsonSchema, Serialize)]
pub struct Report {
    pub schema_version: u32,
    pub client_version: String,
    pub client_commit: String,
    /// Null when the preview did not check the process privileges.
    pub elevated: Option<bool>,
    pub collectors: Vec<CollectorRun>,
}

#[derive(Debug, JsonSchema, Serialize)]
pub struct CollectorRun {
    pub id: CollectorId,
    pub version: u32,
    pub duration_ms: u64,
    #[serde(flatten)]
    pub outcome: CollectorOutcome,
}

#[derive(Debug, JsonSchema, Serialize)]
pub enum CollectorId {
    #[serde(rename = "minecraft.mods")]
    MinecraftMods,
    #[serde(rename = "minecraft.resourcepacks")]
    MinecraftResourcepacks,
}

#[derive(Debug, JsonSchema, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum CollectorOutcome {
    Ok { data: FileInventory },
    Skipped { reason: SkipReason },
    Failed { reason: FailureReason },
}

#[derive(Debug, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileInventory {
    pub files: Vec<HashedFile>,
    pub skipped_links: u32,
}

#[derive(Debug, JsonSchema, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HashedFile {
    /// File basename, without the path to the instance.
    pub name: String,
    #[schemars(regex(pattern = "^[0-9a-f]{128}$"))]
    pub sha512: String,
}

#[derive(Debug, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipReason {
    NeedsElevation,
    UnsupportedPlatform,
    DirectoryMissing,
}

#[derive(Debug, JsonSchema, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureReason {
    AccessDenied,
    CollectionFailed,
    ModsDirectoryMissing,
    ExpectedDirectory,
    UnsafePath,
    LimitExceeded,
}
