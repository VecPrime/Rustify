# Building and releasing

You don't need any of this to use Rustify.

## Build on Windows

Install [Rust](https://rustup.rs) (MSVC toolchain, with the Visual Studio C++ build tools), then:

```powershell
cargo build --release        # target\release\rustify.exe
cargo test
```

The installer needs [NSIS](https://nsis.sourceforge.io):

```powershell
makensis /DVERSION=2.0.0 /DEXE=%CD%\target\release\rustify.exe installer\rustify.nsi
```

The release profile uses `opt-level = 3`, `lto = true` and `strip = true`.

## Release

1. One time only: add the repository secret `RUSTIFY_SIGNING_KEY` with the contents of your private key file.
2. Raise `version` in `Cargo.toml` and push.
3. Run the **release** workflow from the Actions tab (or push a tag such as `v2.0.0`).

Installed copies accept an update only if it is signed by that key for that exact version. Keep a copy of the key; without it, existing installs can't be updated. The public half is `assets/update.pub`.

## Layout

| Path | Contents |
|---|---|
| `src/auth` | PKCE sign-in, Credential Manager |
| `src/api` | Web API calls, rate limits, retries |
| `src/player` | librespot Connect device, reconnect, audio stats |
| `src/lyrics` | LRCLIB and LRC parsing |
| `src/cache` | Artwork disk LRU and accent colour |
| `src/ui` | egui interface |
| `src/platform` | Tray, media keys, Discord, Windows calls |
| `src/update` | Signed auto-update |
| `vendor` | Two patched librespot crates (MIT) |

## How it fits together

The UI sends commands to the player over a bounded `tokio::sync::mpsc` channel and never waits. Playback state comes back over a `watch` channel, so a hidden window can't stall the audio.

`rspotify` handles the PKCE sign-in and tokens. The data calls use `reqwest` directly, because Spotify renamed several endpoints in 2026.

## Patches to librespot

- `librespot-connect`: add to queue, reorder and remove, and publish the upcoming list.
- `librespot-core`: don't exit the whole program for a non-Premium account.

`cargo run --features demo` with `GW_VIEW=home|queue|lyrics|settings|setup` shows the UI with invented data.

## Vendored librespot-playback

`vendor/librespot-playback` is librespot 0.8.0 with one change: the audio `Sink` is told about
track boundaries, skips and the end of playback (`boundary`, `clear`, `finish`), which crossfade needs.
