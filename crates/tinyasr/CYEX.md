# TinyASR in cyex deck
Source: https://github.com/dkaraush/tinyasr, commit 39021c5372df3d311c9968583c60331e03ab097b (2026/12/23), GPL-3.0-or-later, library version 10. `src`, `include`, `LICENSE` and `README.md` as they came; no models here.

Changed by us, each marked `cyex:` in the code:
- `Cargo.toml`: not published, no static library, no release profile, our lints off.
- `src/session.rs`: `set_unseen`, a session whose words nobody sees decodes again every 8 s and at pauses only.

To update: copy the same folders over, put the marked changes back, run `cargo test -p tinyasr -p cyex-captions` and the caption checks of `docs/captions`.
