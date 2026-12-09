mod registry;

use std::{
    env, io,
    io::Write,
    path::{Path, PathBuf},
    process::ExitCode,
};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand, builder::NonEmptyStringValueParser};

#[derive(Parser)]
#[command(name = "agr", version, about = env!("CARGO_PKG_DESCRIPTION"))]
struct Cli {
    /// Override the per-user registry database.
    #[arg(long, global = true)]
    db: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Register a session, leaving any existing row unchanged.
    Register {
        #[arg(value_parser = NonEmptyStringValueParser::new())]
        session_id: String,
        #[arg(long)]
        harness: String,
        #[arg(long)]
        cwd: String,
    },
    /// Apply a JSON Patch from stdin to a session's status and metadata.
    Update {
        /// Native session ID. Defaults to the current session inside an agr-enabled agent.
        #[arg(env = "AGR_SESSION_ID", hide_env_values = true, value_parser = NonEmptyStringValueParser::new())]
        session_id: String,
    },
    /// Execute one read-only SQLite statement and print a JSON array.
    Query { sql: String },
}

fn database_path(override_path: Option<PathBuf>) -> Result<PathBuf> {
    if let Some(path) = override_path {
        return Ok(path);
    }
    let data_dir = match env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
    {
        Some(path) => path,
        None => PathBuf::from(env::var_os("HOME").context("HOME is not set; use --db")?)
            .join(".local/share"),
    };
    Ok(data_dir.join("agr/registry.db"))
}

fn run(cli: Cli) -> Result<()> {
    if let Command::Register { cwd, .. } = &cli.command
        && !Path::new(cwd).is_absolute()
    {
        bail!("--cwd must be an absolute launch directory");
    }

    let mut connection = registry::open(&database_path(cli.db)?)?;
    match cli.command {
        Command::Register {
            session_id,
            harness,
            cwd,
        } => registry::register(&connection, &session_id, &harness, &cwd),
        Command::Update { session_id } => {
            let patch = serde_json::from_reader(io::stdin().lock())
                .context("read JSON Patch array from stdin")?;
            registry::update(&mut connection, &session_id, &patch)
        }
        Command::Query { sql } => {
            let rows = registry::query(&connection, &sql)?;
            let mut stdout = io::stdout().lock();
            serde_json::to_writer(&mut stdout, &rows)?;
            writeln!(stdout)?;
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("agr: {error:#}");
            ExitCode::FAILURE
        }
    }
}
