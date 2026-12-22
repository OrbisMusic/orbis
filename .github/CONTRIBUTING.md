# Contributing

Follow [AGENTS.md](../AGENTS.md) for architecture rules and verification commands.

## Releasing

1. Add `## [x.y.z] - YYYY-MM-DD` with release notes at the top of [CHANGELOG.md](../CHANGELOG.md); that heading sets the version of the app, CLI, bundle and update checker.
2. Push to `main` and wait for **Cache warm** to pass.
3. Push tag `vx.y.z`; it must match the top CHANGELOG heading. The release workflow runs fmt, clippy, tests and cargo-deny first. If it fails on the tag, delete and re-push the tag after fixing.

## License

By submitting a contribution you agree to license it under [GPL-3.0-only](../LICENSE), and you
confirm that you have the right to do so. Sample packs in [defaults/](../defaults) (themes,
layouts, example mods) and the mod typings are licensed under [MIT](../defaults/LICENSE-MIT).
Do not add code or assets from others without naming their source and license.

Names and logos are covered by [TRADEMARKS.md](TRADEMARKS.md).
