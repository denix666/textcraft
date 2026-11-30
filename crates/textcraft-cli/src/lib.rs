//! Headless CLI and MCP entry point.

mod mcp;

use clap::{Parser, Subcommand};
use serde_json::{Value, json};
use std::{net::SocketAddr, path::PathBuf, process::ExitCode};
use textcraft_core::{Document, engine};

#[derive(Parser)]
#[command(
    name = "textcraft-cli",
    version,
    about = "TextCraft commands, live GUI control and MCP server"
)]
struct Arguments {
    #[command(subcommand)]
    action: Action,
}

#[derive(Subcommand)]
enum Action {
    /// List the shared editor command registry and JSON argument schemas.
    Commands,
    /// Execute a command in a headless session or a running editor.
    Run {
        #[arg(long, alias = "cmd")]
        command: String,
        #[arg(long, default_value = "{}")]
        params: String,
        #[arg(long, conflicts_with = "connect")]
        file: Option<PathBuf>,
        #[arg(long)]
        connect: Option<SocketAddr>,
        /// Save the headless document after the command succeeds.
        #[arg(long, conflicts_with = "connect")]
        save: bool,
    },
    /// Serve MCP over stdio, retaining document state between tool calls.
    Mcp {
        #[arg(long, conflicts_with = "connect")]
        file: Option<PathBuf>,
        /// Bridge tools to a running TextCraft window started with --control.
        #[arg(long)]
        connect: Option<SocketAddr>,
    },
}

pub fn run() -> ExitCode {
    let result = dispatch(Arguments::parse());
    match result {
        Ok(Some(value)) => {
            println!("{value}");
            ExitCode::SUCCESS
        }
        Ok(None) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", json!({"status":"error","error":error}));
            ExitCode::FAILURE
        }
    }
}

fn dispatch(arguments: Arguments) -> Result<Option<Value>, String> {
    match arguments.action {
        Action::Commands => serde_json::to_value(engine::commands())
            .map(Some)
            .map_err(|error| error.to_string()),
        Action::Run {
            command,
            params,
            file,
            connect,
            save,
        } => {
            let params = serde_json::from_str(&params).map_err(|error| error.to_string())?;
            let mut backend = Backend::new(file, connect)?;
            let mut value = backend.execute(&command, params)?;
            if save {
                let saved = backend.execute("file.save", json!({}))?;
                value = json!({"result":value,"saved":true,"document":saved.get("document")});
            }
            Ok(Some(value))
        }
        Action::Mcp { file, connect } => {
            let backend = Backend::new(file, connect)?;
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .map_err(|error| error.to_string())?
                .block_on(mcp::serve(backend))?;
            Ok(None)
        }
    }
}

pub(crate) enum Backend {
    Headless(Document),
    Connected(SocketAddr),
}

impl Backend {
    fn new(file: Option<PathBuf>, connect: Option<SocketAddr>) -> Result<Self, String> {
        if let Some(address) = connect {
            if !address.ip().is_loopback() {
                return Err("Only loopback control addresses are supported".into());
            }
            Ok(Self::Connected(address))
        } else {
            let document = match file {
                Some(path) => Document::open(path).map_err(|error| error.to_string())?,
                None => Document::new(),
            };
            Ok(Self::Headless(document))
        }
    }

    pub(crate) fn execute(&mut self, command: &str, params: Value) -> Result<Value, String> {
        match self {
            Self::Headless(document) => engine::execute(document, command, params),
            Self::Connected(address) => textcraft_control::call(
                *address,
                &textcraft_control::Request {
                    command: command.to_owned(),
                    params,
                },
            ),
        }
    }
}
