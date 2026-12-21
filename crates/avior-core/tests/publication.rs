use std::{path::Path, process::Command};

#[test]
fn tracked_files_follow_publication_policy() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("git")
        .args(["ls-files", "-z"])
        .current_dir(root)
        .output()
        .expect("git is required to verify publication policy");
    assert!(output.status.success());
    for path in output.stdout.split(|b| *b == 0).filter(|p| !p.is_empty()) {
        let name = std::str::from_utf8(path).expect("tracked path is UTF-8");
        let allowed = matches!(
            name,
            ".gitignore"
                | "LICENSE"
                | "README.md"
                // Public product/design notes and assets used by the desktop client.
                | "DESIGN.md"
                | "PRODUCT.md"
                | "crates/avior-desktop/fonts/GolosBold.ttf"
                | "crates/avior-desktop/fonts/GolosText.ttf"
                | "crates/avior-desktop/fonts/OFL.txt"
                | "crates/avior-desktop/fonts/avior.mask"
                | "Cargo.toml"
                | "Cargo.lock"
                | "rust-toolchain.toml"
                | "deny.toml"
                | "schema/report.schema.json"
                | ".github/workflows/ci.yml"
        ) || (name.starts_with("crates/")
            && (name.ends_with(".rs") || name.ends_with("/Cargo.toml")));
        assert!(
            allowed,
            "Public file requires review and an explicit documented exception: {name}"
        );
    }
}
