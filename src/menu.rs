use crate::{config, local, marker, remote};
use anyhow::Result;
use dialoguer::theme::ColorfulTheme;
use dialoguer::{Confirm, FuzzySelect, Input, Select};
use std::path::{Path, PathBuf};

const ACTIONS: &[&str] = &[
    "List installed versions",
    "Install a version",
    "Select a version",
    "Deselect current version",
    "Remove a version",
    "Show/change install directory",
    "Quit",
];

pub fn run(root: &Path) -> Result<()> {
    let theme = ColorfulTheme::default();
    let mut root = root.to_path_buf();
    loop {
        let current = local::current(&root).unwrap_or_else(|| "none".into());
        println!("\nCurrent: {current}  |  Install dir: {}", root.display());
        let Some(action) = Select::with_theme(&theme)
            .with_prompt("nodesw")
            .items(ACTIONS)
            .default(0)
            .interact_opt()?
        else {
            return Ok(());
        };
        let result = match action {
            0 => list_installed(&root),
            1 => install(&theme, &root),
            2 => select(&theme, &root),
            3 => crate::unuse(&root),
            4 => remove(&theme, &root),
            5 => change_dir(&theme, &mut root),
            _ => return Ok(()),
        };
        if let Err(e) = result {
            eprintln!("error: {e:#}");
        }
    }
}

fn list_installed(root: &Path) -> Result<()> {
    let versions = local::installed(root)?;
    if versions.is_empty() {
        println!("No version installed");
    }
    for v in versions {
        println!("{} {v}", marker(root, &v));
    }
    Ok(())
}

fn install(theme: &ColorfulTheme, root: &Path) -> Result<()> {
    println!("Fetching available versions...");
    let releases = remote::fetch_releases()?;
    let items: Vec<String> = releases
        .iter()
        .map(|r| format!("{} {:<10} {}  {}", marker(root, &r.version), r.version, r.date, r.lts().unwrap_or("")))
        .collect();
    let picked = FuzzySelect::with_theme(theme)
        .with_prompt("Version to install (type to filter, Esc to cancel)")
        .items(&items)
        .default(0)
        .interact_opt()?;
    match picked {
        Some(i) => crate::install(root, &releases[i].version),
        None => Ok(()),
    }
}

/// Pick an installed version. Returns `None` if there is none or the user cancels.
fn pick_installed(theme: &ColorfulTheme, root: &Path, prompt: &str) -> Result<Option<String>> {
    let versions = local::installed(root)?;
    if versions.is_empty() {
        println!("No version installed");
        return Ok(None);
    }
    let items: Vec<String> = versions.iter().map(|v| format!("{} {v}", marker(root, v))).collect();
    let current = local::current(root);
    let default = versions.iter().position(|v| Some(v) == current.as_ref()).unwrap_or(0);
    let picked = Select::with_theme(theme)
        .with_prompt(prompt)
        .items(&items)
        .default(default)
        .interact_opt()?;
    Ok(picked.map(|i| versions[i].clone()))
}

fn select(theme: &ColorfulTheme, root: &Path) -> Result<()> {
    match pick_installed(theme, root, "Version to select")? {
        Some(v) => crate::use_version(root, &v),
        None => Ok(()),
    }
}

fn remove(theme: &ColorfulTheme, root: &Path) -> Result<()> {
    let Some(v) = pick_installed(theme, root, "Version to remove")? else {
        return Ok(());
    };
    let selected = local::current(root).as_deref() == Some(v.as_str());
    let prompt = if selected {
        format!("{v} is currently selected. Remove it anyway?")
    } else {
        format!("Remove {v}?")
    };
    if Confirm::with_theme(theme).with_prompt(prompt).default(false).interact()? {
        crate::uninstall(root, &v, true)?;
    }
    Ok(())
}

fn change_dir(theme: &ColorfulTheme, root: &mut PathBuf) -> Result<()> {
    println!("Install directory: {}", root.display());
    let input: String = Input::with_theme(theme)
        .with_prompt("New directory (empty to keep)")
        .allow_empty(true)
        .interact_text()?;
    let input = input.trim();
    if !input.is_empty() {
        crate::set_dir(root, Path::new(input))?;
        *root = config::install_dir()?;
    }
    Ok(())
}
