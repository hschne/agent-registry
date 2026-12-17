mod observe;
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
    /// Read a successful tool call from stdin and record values selected by the user's rules.
    Observe {
        /// Native session ID. Defaults to the current session inside an agr-enabled agent.
        #[arg(env = "AGR_SESSION_ID", hide_env_values = true, value_parser = NonEmptyStringValueParser::new(), required_unless_present = "dry_run")]
        session_id: Option<String>,
        /// Print the records selected by the rules without opening the database.
        #[arg(long)]
        dry_run: bool,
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

    match cli.command {
        Command::Register {
            session_id,
            harness,
            cwd,
        } => registry::register(
            &registry::open(&database_path(cli.db)?)?,
            &session_id,
            &harness,
            &cwd,
        ),
        Command::Update { session_id } => {
            let patch = serde_json::from_reader(io::stdin().lock())
                .context("read JSON Patch array from stdin")?;
            registry::update(
                &mut registry::open(&database_path(cli.db)?)?,
                &session_id,
                &patch,
            )
        }
        Command::Observe {
            session_id,
            dry_run,
        } => {
            let call =
                serde_json::from_reader(io::stdin().lock()).context("read tool call from stdin")?;
            let candidates = observe::records(&call, dry_run)?;
            if dry_run || candidates.is_empty() {
                return print_json(&candidates);
            }
            let session_id = session_id.context("observe requires a session ID")?;
            let changes = registry::record(
                &mut registry::open(&database_path(cli.db)?)?,
                &session_id,
                candidates,
            )?;
            print_json(&changes)
        }
        Command::Query { sql } => print_json(&registry::query(
            &registry::open(&database_path(cli.db)?)?,
            &sql,
        )?),
    }
}

fn print_json(value: &impl serde::Serialize) -> Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, value)?;
    writeln!(stdout)?;
    Ok(())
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
