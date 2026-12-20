# Contributing

Thanks for helping with cyex deck.

- **Bugs and ideas:** open an issue. For a bug, add the version (Settings > About), your OS and
  steps to reproduce it. A debug report (Settings > About > Save report) helps; it removes names
  and tokens before you share it, but read it first.
- **Security problems:** not in an issue. See [SECURITY.md](SECURITY.md).
- **Pull requests:** welcome. Keep one change per pull request and make sure
  `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`,
  `npm run check` and `npm run test:ui` pass (see [Build from source](README.md#build-from-source)).
  The maintainer reviews every pull request before it's merged.
- **Licence:** by contributing you agree that your work is released under the project's licence,
  GPL-3.0-or-later ([LICENSE](LICENSE)).
- **Releases:** only the maintainer makes releases. Signed Windows releases are built from tags on
  `main` on GitHub's own runners (see [Code signing policy](README.md#code-signing-policy)).
