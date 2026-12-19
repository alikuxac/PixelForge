# Contributing to PixelForge

PixelForge is a Rust pixel-art editor for Windows and macOS. We welcome bug reports, feature ideas, pull requests, and documentation improvements.

## Before you contribute

- Check existing [Issues](https://github.com/alikuxac/PixelForge/issues) and [Discussions](https://github.com/alikuxac/PixelForge/discussions) first.
- For anything non-trivial, open an issue to discuss the approach before writing code.
- Beta (dev) builds may contain bugs — tag them as `beta` when reporting.

## Development setup

You need Rust 1.89+, the MSVC toolchain on Windows, or Xcode Command Line Tools on macOS.

```powershell
cargo run --locked -p pixelforge
```

Run checks before submitting:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
```

## Branches and releases

- **`dev`** — beta builds. Every green push publishes an immutable Beta (Dev) prerelease tagged `beta-<commit-SHA>`.
- **`master`** — stable builds. Matching `v*` tags publish stable releases.

Keep the workspace version at `0.0.1` through the first commit. Use `-Channel development` for dev packages and `-Channel stable` for stable packages.

```powershell
.\scripts\Package-Windows.ps1 -Architecture both -Channel development
.\scripts\Package-Windows.ps1 -Architecture both -Channel stable
```

## License

MIT. See [LICENSE](LICENSE).
