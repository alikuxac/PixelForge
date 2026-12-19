# Security Policy

## Supported Versions

| Version | Supported          |
| ------- | ------------------ |
| 0.0.1   | :white_check_mark: |

## Reporting a Vulnerability

Please disclose security vulnerabilities responsibly. Do not file a public
issue for security concerns.

Email the maintainer directly with details of the issue, steps to reproduce,
and any suggested fix. You can expect an initial response within 72 hours.

## Security Notes

- PixelForge works offline and does not send artwork anywhere unless you
  explicitly enable MCP sharing.
- MCP sharing is opt-in and starts off. It exposes the current document,
  including unsaved changes, to local clients you choose to connect.
- Proposed edits from external clients wait for your review. Only you can
  Accept or Reject them unless Auto-accept proposals is enabled.
- Installers are unsigned; verify the SHA-256 digest against the release
  checksum before installing.
