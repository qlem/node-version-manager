mod config;
mod local;
mod menu;
mod remote;
mod version;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use std::io::{ErrorKind, IsTerminal, Write};
use std::path::{Path, PathBuf};

/// Manage locally installed Node.js versions.
///
/// Run without arguments to open the interactive menu.
/// Add `<install dir>/current/bin` to your PATH to use the selected version.
#[derive(Parser)]
#[command(version, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// List available versions (marks installed `✓` and selected `*`)
    #[command(alias = "ls")]
    List {
        /// Only LTS versions
        #[arg(long)]
        lts: bool,
        /// Only installed versions (no network access)
        #[arg(long)]
        installed: bool,
    },
    /// Install a version (e.g. 22, 20.11, v18.19.0, lts, lts/iron, latest)
    Install { version: String },
    /// Remove an installed version
    #[command(alias = "rm")]
    Uninstall {
        version: String,
        /// Allow removing the selected version
        #[arg(short, long)]
        force: bool,
    },
    /// Select an installed version
    Use { version: String },
    /// Deselect the current version
    Unuse,
    /// Print the selected version
    Current,
    /// Show or change the install directory
    Dir { path: Option<PathBuf> },
}

fn main() {
    if let Err(e) = run() {
        // Output piped to a closed reader (e.g. `nodesw list | head`)
        if e.downcast_ref::<std::io::Error>().is_some_and(|e| e.kind() == ErrorKind::BrokenPipe) {
            return;
        }
        eprintln!("error: {e:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();
    let root = config::install_dir()?;
    match cli.command {
        None if std::io::stdin().is_terminal() => menu::run(&root),
        None => {
            use clap::CommandFactory;
            Cli::command().print_help()?;
            Ok(())
        }
        Some(Command::List { lts, installed }) => list(&root, lts, installed),
        Some(Command::Install { version }) => install(&root, &version),
        Some(Command::Uninstall { version, force }) => {
            uninstall(&root, &local::resolve_installed(&root, &version)?, force)
        }
        Some(Command::Use { version }) => use_version(&root, &local::resolve_installed(&root, &version)?),
        Some(Command::Unuse) => unuse(&root),
        Some(Command::Current) => {
            match local::current(&root) {
                Some(v) => println!("{v}"),
                None => bail!("no version selected"),
            }
            Ok(())
        }
        Some(Command::Dir { path: None }) => {
            println!("{}", root.display());
            Ok(())
        }
        Some(Command::Dir { path: Some(path) }) => set_dir(&root, &path),
    }
}

pub fn marker(root: &Path, version: &str) -> &'static str {
    if local::current(root).as_deref() == Some(version) {
        "*"
    } else if local::is_installed(root, version) {
        "✓"
    } else {
        " "
    }
}

fn list(root: &Path, lts_only: bool, installed_only: bool) -> Result<()> {
    let mut out = std::io::stdout().lock();
    if installed_only {
        for v in local::installed(root)? {
            writeln!(out, "{} {v}", marker(root, &v))?;
        }
        return Ok(());
    }
    for r in remote::fetch_releases()? {
        if lts_only && r.lts().is_none() {
            continue;
        }
        let lts = r.lts().unwrap_or("");
        writeln!(out, "{} {:<10} {}  {lts}", marker(root, &r.version), r.version, r.date)?;
    }
    Ok(())
}

pub fn install(root: &Path, spec: &str) -> Result<()> {
    let releases = remote::fetch_releases()?;
    let Some(release) = remote::resolve(&releases, spec) else {
        bail!("no release matches '{spec}'");
    };
    let v = &release.version;
    println!("Installing {v}...");
    if local::install(root, v)? {
        println!("Installed {v}. Select it with: nodesw use {v}");
    } else {
        println!("{v} is already installed");
    }
    Ok(())
}

pub fn uninstall(root: &Path, version: &str, force: bool) -> Result<()> {
    local::uninstall(root, version, force)?;
    println!("Removed {version}");
    Ok(())
}

pub fn use_version(root: &Path, version: &str) -> Result<()> {
    local::use_version(root, version)?;
    println!("Now using {version}");
    path_hint(root);
    Ok(())
}

pub fn unuse(root: &Path) -> Result<()> {
    if local::unuse(root)? {
        println!("No version selected");
    } else {
        println!("No version was selected");
    }
    Ok(())
}

pub fn set_dir(old: &Path, path: &Path) -> Result<()> {
    let new = config::set_install_dir(path)?;
    println!("Install directory set to {}", new.display());
    if std::env::var_os(config::ENV_DIR).is_some() {
        eprintln!("warning: ${} is set and overrides this setting", config::ENV_DIR);
    }
    if new != old && !local::installed(old)?.is_empty() {
        eprintln!("warning: versions installed in {} were not moved", old.display());
    }
    path_hint(&new);
    Ok(())
}

/// Remind the user to add the bin directory to PATH if missing.
fn path_hint(root: &Path) {
    let bin = local::bin_dir(root);
    let in_path = std::env::var_os("PATH")
        .is_some_and(|p| std::env::split_paths(&p).any(|d| d == bin));
    if !in_path {
        println!("Add this line to your shell profile (~/.bashrc, ~/.zshrc...):");
        println!("  export PATH=\"{}:$PATH\"", bin.display());
    }
}
