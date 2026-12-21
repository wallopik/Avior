#![forbid(unsafe_code)]

mod inventory;

use avior_core::{CollectorOutcome, Report};
use std::env;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "Avior — часть экосистемы KozelSMP.\n\
    Использование: avior --dry-run --instance-dir <каталог инстанса>\n\
    Локальный JSON с именами и SHA-512 файлов из папок mods и resourcepacks.";

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match args.as_slice() {
        [help] if help == "--help" || help == "-h" => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        [mode, option, dir]
            if mode == "--dry-run" && option == "--instance-dir" && !dir.is_empty() =>
        {
            write_preview(Path::new(dir))
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn write_preview(instance: &Path) -> ExitCode {
    let collectors = Vec::from(inventory::run(instance));
    let failed = collectors
        .iter()
        .any(|collector| matches!(collector.outcome, CollectorOutcome::Failed { .. }));
    let report = Report {
        schema_version: 1,
        client_version: env!("CARGO_PKG_VERSION").into(),
        client_commit: "unknown".into(),
        elevated: None,
        collectors,
    };

    let mut stdout = io::stdout().lock();
    let result = serde_json::to_writer_pretty(&mut stdout, &report)
        .map_err(io::Error::other)
        .and_then(|()| writeln!(stdout))
        .and_then(|()| stdout.flush());
    if let Err(error) = result {
        eprintln!("Не удалось вывести JSON: {error}");
        return ExitCode::FAILURE;
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
