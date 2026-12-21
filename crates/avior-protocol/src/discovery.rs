use crate::scan::is_link;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !is_link(&m))
}
pub fn instance(path: &Path) -> bool {
    directory(path)
        && (["mods", "saves", "resourcepacks", "versions", "screenshots"]
            .iter()
            .any(|d| directory(&path.join(d)))
            || [
                "options.txt",
                "instance.cfg",
                "minecraftinstance.json",
                "mmc-pack.json",
                "launcher_profiles.json",
            ]
            .iter()
            .any(|f| path.join(f).is_file()))
}

fn children(root: &Path) -> impl Iterator<Item = PathBuf> {
    directory(root)
        .then(|| fs::read_dir(root).ok())
        .flatten()
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| directory(p))
}

/// Inspect only the selected directory and common launcher layouts.
pub fn discover(base: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    if !directory(base) {
        return found;
    }
    if instance(base) {
        found.push(base.to_owned())
    }
    for folder in [
        "",
        "instances",
        #[cfg(not(windows))]
        "Instances",
        "profiles",
        #[cfg(not(windows))]
        "Profiles",
        "versions",
        "modpacks",
        "minecraft/Instances",
        "games/com.mojang",
    ] {
        let container = base.join(folder);
        if !directory(&container) {
            continue;
        }
        for child in children(&container) {
            let mut nested = false;
            for sub in [".minecraft", "minecraft"] {
                let path = child.join(sub);
                if instance(&path) {
                    found.push(path);
                    nested = true;
                }
            }
            if !nested && instance(&child) {
                found.push(child)
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

pub fn installed() -> BTreeMap<PathBuf, String> {
    let mut found = BTreeMap::new();
    for var in [
        "APPDATA",
        "LOCALAPPDATA",
        "USERPROFILE",
        "HOME",
        "XDG_DATA_HOME",
    ] {
        let Some(home) = env::var_os(var).map(PathBuf::from) else {
            continue;
        };
        for name in [
            ".minecraft",
            "PrismLauncher",
            "MultiMC",
            "PolyMC",
            "ATLauncher",
            "ModrinthApp",
            "com.modrinth.theseus",
            "CurseForge/minecraft",
            "GDLauncher",
            "gdlauncher_carbon/data",
            "FTBApp",
            ".ftba",
            ".lunarclient",
            "Badlion Client",
            ".tlauncher",
            ".tlauncher/legacy/Minecraft/game",
            ".legacy/Minecraft/game",
            ".salwyrr",
            ".feather",
            "Crystal-Launcher",
            "SKlauncher",
            "XMCL",
            "HMCL",
            "ZalithLauncher",
            ".local/share/PrismLauncher",
            ".local/share/ModrinthApp",
            ".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher",
        ] {
            for path in discover(&home.join(name)) {
                found.insert(path, name.into());
            }
        }
    }
    found
}
