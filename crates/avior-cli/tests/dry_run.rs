use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

struct Fixture(PathBuf);

impl Fixture {
    fn new(name: &str) -> Self {
        let timestamp = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let path = std::env::temp_dir().join(format!(
            "avior-test-{}-{}-{name}",
            std::process::id(),
            timestamp.as_nanos()
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn preview(instance: &Path, expected_exit: i32) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_avior"))
        .args(["--dry-run", "--instance-dir"])
        .arg(instance)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(expected_exit));
    assert!(output.stderr.is_empty());
    let json = String::from_utf8(output.stdout).unwrap();
    assert!(!json.contains(instance.file_name().unwrap().to_str().unwrap()));
    serde_json::from_str(&json).unwrap()
}

#[test]
fn hashes_only_direct_jar_files_and_sorts_by_basename() {
    let fixture = Fixture::new("direct-jars");
    let mods = fixture.0.join("mods");
    fs::create_dir_all(mods.join("subdir.jar")).unwrap();
    fs::write(mods.join("subdir.jar/nested.jar"), b"nested").unwrap();
    fs::write(mods.join("ignored.txt"), b"ignored").unwrap();
    fs::write(fixture.0.join("outside.jar"), b"outside").unwrap();
    fs::write(mods.join("z.JAR"), b"abc").unwrap();
    fs::write(mods.join("a.jar"), b"abc").unwrap();

    let report = preview(&fixture.0, 0);
    assert_eq!(report["schema_version"], 1);
    let collector = &report["collectors"][0];
    assert_eq!(collector["id"], "minecraft.mods");
    assert_eq!(collector["status"], "ok");
    assert_eq!(collector["data"]["skipped_links"], 0);
    let files = collector["data"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["name"], "a.jar");
    assert_eq!(files[1]["name"], "z.JAR");
    assert_eq!(
        files[0]["sha512"],
        concat!(
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a",
            "2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        )
    );
}

#[test]
fn distinguishes_missing_mods_from_empty_mods() {
    let fixture = Fixture::new("empty-mods");
    let missing = preview(&fixture.0, 1);
    let collector = &missing["collectors"][0];
    assert_eq!(collector["status"], "failed");
    assert_eq!(collector["reason"], "mods_directory_missing");
    assert!(collector.get("data").is_none());

    fs::create_dir(fixture.0.join("mods")).unwrap();
    let empty = preview(&fixture.0, 0);
    let collector = &empty["collectors"][0];
    assert_eq!(collector["status"], "ok");
    assert!(collector["data"]["files"].as_array().unwrap().is_empty());
    let resourcepacks = &empty["collectors"][1];
    assert_eq!(resourcepacks["id"], "minecraft.resourcepacks");
    assert_eq!(resourcepacks["status"], "skipped");
    assert_eq!(resourcepacks["reason"], "directory_missing");
}

#[test]
fn collects_resourcepack_archives_even_if_mods_fail() {
    let fixture = Fixture::new("resourcepacks");
    let resourcepacks = fixture.0.join("resourcepacks");
    fs::create_dir_all(resourcepacks.join("unpacked.ZIP")).unwrap();
    fs::write(resourcepacks.join("unpacked.ZIP/nested.zip"), b"nested").unwrap();
    fs::write(resourcepacks.join("ignored.jar"), b"ignored").unwrap();
    let mut empty_zip = [0; 22];
    empty_zip[..4].copy_from_slice(b"PK\x05\x06");
    fs::write(resourcepacks.join("example.ZIP"), empty_zip).unwrap();

    let report = preview(&fixture.0, 1);
    assert_eq!(report["collectors"][0]["reason"], "mods_directory_missing");
    let collector = &report["collectors"][1];
    assert_eq!(collector["id"], "minecraft.resourcepacks");
    assert_eq!(collector["status"], "ok");
    let files = collector["data"]["files"].as_array().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0]["name"], "example.ZIP");
    assert_eq!(
        files[0]["sha512"],
        concat!(
            "5e2f959f36b66df0580a94f384c5fc1ceeec4b2a3925f062d7b68f21758b86581",
            "ac2adcfdde73a171a28496e758ef1b23ca4951c05455cdae9357cc3b5a5825f"
        )
    );
}

#[test]
fn rejects_a_file_in_place_of_the_resourcepacks_directory() {
    let fixture = Fixture::new("invalid-resourcepacks");
    fs::create_dir(fixture.0.join("mods")).unwrap();
    fs::write(fixture.0.join("resourcepacks"), b"file").unwrap();

    let report = preview(&fixture.0, 1);
    assert_eq!(report["collectors"][0]["status"], "ok");
    let collector = &report["collectors"][1];
    assert_eq!(collector["status"], "failed");
    assert_eq!(collector["reason"], "expected_directory");
}

#[cfg(unix)]
#[test]
fn skips_file_symlinks_and_rejects_a_linked_mods_directory() {
    use std::os::unix::fs::symlink;

    let fixture = Fixture::new("symlinks");
    let mods = fixture.0.join("mods");
    let other = fixture.0.join("other");
    fs::create_dir(&mods).unwrap();
    fs::create_dir(&other).unwrap();
    fs::write(other.join("secret.jar"), b"other").unwrap();
    symlink(other.join("secret.jar"), mods.join("linked.jar")).unwrap();

    let report = preview(&fixture.0, 0);
    let data = &report["collectors"][0]["data"];
    assert!(data["files"].as_array().unwrap().is_empty());
    assert_eq!(data["skipped_links"], 1);

    fs::remove_dir_all(&mods).unwrap();
    symlink(&other, &mods).unwrap();
    let linked = preview(&fixture.0, 1);
    assert_eq!(linked["collectors"][0]["reason"], "unsafe_path");
}
