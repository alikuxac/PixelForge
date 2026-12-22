# Local AI Agent Integration Design

## Goal

PixelForge will let artists select an AI agent already installed on the computer, reuse the agent's own login/configuration, and route every generated edit through the existing preview and approval flow.

## Architecture

The AI crate will expose a provider-neutral AgentConfig with three execution modes: existing Codex app-server, generic ACP over a child process, and generic CLI over stdin/stdout. API-compatible HTTP providers remain available. ACP is the preferred mode because it preserves the agent's installed authentication and supports interactive agent implementations; CLI is the fallback for tools that expose a prompt command but do not implement ACP.

Agent discovery will inspect PATH for known ACP-capable commands (Codex, Claude, Gemini, OpenCode, Kilo and Pi) and will also let the user enter any executable path. Discovery only reports executable names and never imports keys, prompts or command arguments from arbitrary files.

The desktop settings panel will show a single agent list, a custom command editor, transport selection, and a connection test. Saved settings will include the selected agent and command fields, while credentials remain owned by the selected agent or the existing credential store.

## Data flow

1. The assistant builds the same bounded PixelForge prompt and JSON edit schema used today.
2. The selected agent transport receives that prompt.
3. The adapter extracts one JSON proposal from the agent response and sends it to Proposal::prepare.
4. PixelForge renders the preview and requires Accept/Reject; accepted changes stay one undoable batch.

## Safety and errors

Agent processes run with stdin/stdout pipes, a three minute timeout, bounded output, and no shell interpolation. ACP sessions are initialized with the current working directory and no MCP servers. A failed, timed out or non-JSON response leaves the document unchanged and reports the transport error in the assistant panel.

## Testing

Unit tests cover executable discovery, settings round trips, command argument validation, ACP text chunk extraction, CLI JSON extraction, timeout/error handling, and the existing preview/approval behavior.
