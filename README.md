# nodesw

Minimal Node.js version manager for Linux (x64 / arm64), written in Rust.

## Install

```sh
cargo install --path .
```

Then add the selected version to your `PATH` (once, in `~/.bashrc` / `~/.zshrc`):

```sh
export PATH="$HOME/.local/share/nodesw/current/bin:$PATH"
```

## Usage

```
nodesw                              # interactive menu
nodesw list [--lts] [--installed]   # * = selected, ✓ = installed
nodesw install <version>            # 22, 20.11, v18.19.0, lts, lts/iron, latest
nodesw uninstall <version> [--force]
nodesw use <version>                # select an installed version
nodesw unuse                        # deselect
nodesw current
nodesw dir [<path>]                 # show / change install directory
nodesw --help | --version
```

## How it works

- Versions come from `https://nodejs.org/dist/index.json`; downloads are verified against `SHASUMS256.txt`.
- Versions are extracted to `<dir>/versions/vX.Y.Z` (via a temporary directory, then moved).
- The selected version is the symlink `<dir>/current`, so the choice applies to all shells.

## Install directory

Resolved in this order:

1. `$NODESW_DIR`
2. `install_dir` in `~/.config/nodesw/config.toml` (set with `nodesw dir <path>`)
3. `~/.local/share/nodesw`

Changing the directory does not move already installed versions.
