# AGENTS.md — rules for agents working in this repo

This is a Rust pixel-art editor (egui + eframe + wgpu). Workspace version stays `0.0.1` until the first commit. All `0.x.x` releases are beta — features can break anytime.

## Branch model
- `dev` — beta builds (default work branch)
- `master` — stable releases, tagged `v*`

## Build and test
- `cargo build --release --offline` — release build
- `cargo test --workspace --locked` — run tests
- `cargo fmt --all -- --check` — formatting
- `cargo clippy --workspace --all-targets --locked -- -D warnings` — lints

Do not commit with formatting or clippy failures.

## Editing engine
All edits — manual, MCP proposals, and AI proposals — route through the same command engine in `crates/engine`. Validate before applying, render a preview, apply accepted batches as one undoable edit.

## MCP sharing
- Opt-in per document, starts off.
- HTTP listener defaults to `127.0.0.1:4417` with a fallback ephemeral port.
Only the artist can Accept/Reject proposals unless `auto_accept` is checked in the MCP panel.

## Conventions
- Rust 2024 edition, `unsafe_code = "forbid"`
- Keep edits scoped to the module that owns the behavior. Do not add abstractions unless they remove real duplication.
- ASCII only in source files. No emoji in docs headings.
