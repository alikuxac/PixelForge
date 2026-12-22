# Local AI Agents Implementation Plan

> For agentic workers: use the subagent-driven development or executing-plans workflow to implement this plan task-by-task. Steps use checkbox syntax for tracking.

**Goal:** Let PixelForge use installed AI agents through ACP or a generic CLI while preserving the existing HTTP and Codex flows.

**Architecture:** Add a process-backed agent adapter in crates/ai, persist an agent profile next to existing AI settings, and expose discovery/selection controls in the desktop assistant. The adapter returns the same JSON proposal text consumed by Request::preview, so validation, preview, approval and undo remain unchanged.

**Tech Stack:** Rust 2024, Tokio process I/O, serde/serde_json, egui, existing PixelForge proposal engine.

**Spec:** docs/superpowers/specs/2026-12-22-local-ai-agents-design.md

## Global Constraints

- All edits route through the existing proposal validator and preview flow.
- Do not import or persist API keys from agent configuration files.
- Child processes use explicit executable plus argument vectors; never invoke a shell.
- Bound process output and stop work after three minutes.
- Keep source ASCII only.
- Preserve existing Codex and HTTP provider behavior and tests.

---

### Task 1: Add process-backed agent adapters

**Files:**
- Create: crates/ai/src/agents.rs
- Modify: crates/ai/src/lib.rs
- Modify: crates/ai/src/request.rs
- Modify: crates/ai/Cargo.toml
- Test: crates/ai/src/agents/tests.rs

**Interfaces:**
- Produces AgentTransport, AgentConfig, discover(), and async generate() functions.
- Request::generate accepts Provider::Agent(AgentConfig) and returns the same proposal text used by existing providers.

- [ ] Write tests for executable discovery, JSON extraction from plain/fenced output, ACP text chunk extraction, and argument validation.
- [ ] Implement bounded process spawning with explicit command and args, stdin prompt writing, stdout capture, timeout and JSON extraction.
- [ ] Implement ACP v1 initialization/session/prompt messages over newline JSON-RPC and collect text content from session updates.
- [ ] Add Provider::Agent dispatch while keeping Codex and Api unchanged.
- [ ] Run cargo test -p pixelforge-ai --all-features --locked --offline.

### Task 2: Persist agent profiles and discover installed commands

**Files:**
- Modify: crates/ai/src/store.rs
- Modify: crates/ai/src/profiles.rs
- Test: crates/ai/src/store/tests.rs
- Test: crates/ai/src/profiles/tests.rs

**Interfaces:**
- store::Settings gains an optional agent: Option<AgentConfig> field with serde defaults for old files.
- profiles::discover returns known settings sources plus executable candidates from PATH.

- [ ] Add serde-compatible agent fields and validation limits for command, args and cwd.
- [ ] Add PATH discovery for known commands and a custom executable candidate.
- [ ] Test old settings files, round trips and filtering unsafe/invalid command data.
- [ ] Run AI crate tests.

### Task 3: Expose agent selection in the assistant UI

**Files:**
- Modify: crates/desktop/src/assistant.rs
- Modify: crates/desktop/src/assistant/settings.rs
- Modify: crates/desktop/src/assistant/connection.rs
- Modify: crates/desktop/src/assistant/profiles.rs
- Test: crates/desktop/src/assistant/settings/tests.rs
- Test: crates/desktop/src/assistant/connection/tests.rs

**Interfaces:**
- Settings presents Codex, API, ACP agent and CLI agent modes.
- A detected agent can be selected, edited and saved; connection test only starts the process and validates a bounded response.

- [ ] Add UI state for agent mode, command, arguments and working directory.
- [ ] Render detected candidates and custom command inputs while keeping existing API controls.
- [ ] Convert selected UI state to Provider::Agent and persist it.
- [ ] Add tests for mode switching, save/restore and invalid command messages.
- [ ] Run desktop assistant tests.

### Task 4: Make the feature available in normal builds and update docs

**Files:**
- Modify: crates/desktop/Cargo.toml
- Modify: crates/desktop/src/main.rs
- Modify: crates/desktop/src/panels/bars.rs
- Modify: README.md
- Modify: PLAN.md

- [ ] Enable the AI module in the normal desktop build while preserving the opt-in toggle inside the panel.
- [ ] Replace the inactive Coming soon toolbar path with the assistant panel.
- [ ] Document ACP, CLI, discovery, privacy and the existing approval flow.
- [ ] Run fmt, workspace tests, release build and clippy.
