# Security

## Reporting a problem

Report a vulnerability privately through [GitHub security advisories](https://github.com/vunamhung/orbis-music/security/advisories/new). Please do not open a public issue for it.

Say what you found, how to reproduce it, and which version of Orbis you used.

## Supported versions

Only the latest release gets security fixes. The in-app updater installs it.

## What matters most

Reports in these areas are especially welcome:

- **Mods:** a mod that escapes the QuickJS sandbox, or reads credentials, dotfiles or the private network.
- **Remote control:** pairing by QR code or PIN, and the WebSocket and Mac-to-Mac remote.
- **Updater:** anything that makes Orbis install a release it should have refused.
- **Local control:** the Unix socket, `orbis ctl` and the MCP server.
