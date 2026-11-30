use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result};
use clap::Parser;
use serde::Serialize;
use textcraft_core::{Document, DocumentStats, EditorCommand};

#[derive(Debug, Parser)]
#[command(
    name = "textcraft",
    version,
    about = "A minimal native UTF-8 text editor with a headless JSON API"
)]
struct Arguments {
    /// UTF-8 file to open.
    path: Option<PathBuf>,
    /// Execute an EditorCommand, save the file, and print a JSON report without opening a window.
    #[arg(long, value_name = "JSON", requires = "path")]
    exec_json: Option<String>,
    /// Interface language; auto follows the operating system.
    #[arg(long, default_value="auto", value_parser=["auto", "en", "ru"])]
    language: String,
    /// Enable authenticated control on 127.0.0.1 (0 chooses an available port).
    #[arg(long)]
    control: Option<u16>,
}

#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
enum Report {
    Ok {
        path: PathBuf,
        changed: bool,
        saved: bool,
        stats: DocumentStats,
    },
    Error {
        error: String,
    },
}

fn main() -> ExitCode {
    let arguments = Arguments::parse();
    if let Some(json) = arguments.exec_json {
        let result = execute_json(arguments.path.as_deref(), &json);
        let (report, exit_code) = match result {
            Ok(report) => (report, ExitCode::SUCCESS),
            Err(error) => (
                Report::Error {
                    error: format!("{error:#}"),
                },
                ExitCode::FAILURE,
            ),
        };
        if let Err(error) = write_report(&report) {
            eprintln!("Cannot write JSON report: {error}");
            return ExitCode::FAILURE;
        }
        return exit_code;
    }
    match run_gui(
        arguments.path.as_deref(),
        &arguments.language,
        arguments.control,
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("TextCraft: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn execute_json(path: Option<&Path>, json: &str) -> Result<Report> {
    let command: EditorCommand =
        serde_json::from_str(json).context("Invalid editor command JSON")?;
    let path = path.context("A file path is required for --exec-json")?;
    let mut document = Document::open(path)?;
    let changed = document.execute(command)?;
    if changed {
        document.save()?;
    }
    Ok(Report::Ok {
        path: path.to_owned(),
        changed,
        saved: changed,
        stats: document.stats(),
    })
}

fn write_report(report: &Report) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, report)?;
    writeln!(stdout)?;
    Ok(())
}

#[cfg(feature = "gui")]
fn run_gui(path: Option<&Path>, language: &str, control: Option<u16>) -> Result<()> {
    let document = path.map_or_else(|| Ok(Document::new()), Document::open)?;
    textcraft_ui::run_with_options(
        document,
        textcraft_ui::RunOptions {
            language: textcraft_i18n::Language::from_code(language).unwrap_or_default(),
            control,
        },
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}

#[cfg(not(feature = "gui"))]
fn run_gui(_path: Option<&Path>, _language: &str, _control: Option<u16>) -> Result<()> {
    anyhow::bail!("GUI support is disabled; use --exec-json or rebuild with the gui feature")
}
