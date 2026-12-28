<div align="center">

<img src="docs/icon.png" width="112" alt="">

# Rustify

**A small, native Spotify player for Windows. No browser engine, one 15 MB program.**

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2b6cff)
![Rust](https://img.shields.io/badge/built%20with-Rust-b7410e)
![Premium](https://img.shields.io/badge/needs-Spotify%20Premium-1db954)

<img src="docs/home.png" width="860" alt="Rustify home screen (demo data)">

</div>

## What it does

| | |
|---|---|
| **Playback** | Native streaming (librespot), crossfade, gapless, autoplay, 96 / 160 / 320 kbps, Connect speaker |
| **Sound** | Six-band equaliser, loudness level, mono, choice of output device |
| **Shuffle** | True shuffle of a whole playlist or Liked Songs, or of all pinned playlists |
| **Your rules** | Trim intros and outros, block songs or artists, sleep timer |
| **Finding things** | Fast search with recent searches, filters inside long lists, search Liked Songs by lyric |
| **Library** | Pinned playlists, saved albums, artists split into Albums, EPs and Singles |
| **Looks** | Dark or light, any colour, your own picture or GIF behind frosted panels, blackout screen |
| **Desktop** | Tray, media keys, start with Windows, notifications, Discord status, signed updates |

<div align="center">
<img src="docs/background.png" width="425" alt="Custom background"> <img src="docs/appearance.png" width="425" alt="Appearance settings">
<img src="docs/queue.png" width="425" alt="Queue"> <img src="docs/lyrics.png" width="425" alt="Lyrics">
<br><sub>Screenshots use made-up music.</sub>
</div>

## Install

1. Download **Rustify-setup.exe** from the [latest release](https://github.com/VecPrime/Rustify/releases/latest) and run it.
   Windows may warn about an unknown publisher: choose **More info → Run anyway**.
2. Follow the one-time setup below.

## One-time Spotify setup

1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) and choose **Create app**. Any name and description will do.
2. Under **Redirect URIs** add exactly `http://127.0.0.1:8888/callback`, and tick **Web API**.
3. Copy the **Client ID** (never the secret) into Rustify and press **Sign in with Spotify**.
4. Approve twice in your browser: once for your library, once for playback.

**Sharing with friends:** each person can make their own Client ID. If they use yours, add them under *User Management* (up to five people).

## Good to know

- **Unofficial.** Playback uses librespot, which Spotify does not endorse and which may go against Spotify's terms. Use it at your own risk. Not affiliated with Spotify.
- **Spotify's limits** for personal developer apps: search returns 10 results per type.
- **Where things live:** refresh tokens in Windows Credential Manager; settings and up to 80 MB of artwork in `%LOCALAPPDATA%\Rustify`.
- **Network:** talks to Spotify, lrclib.net (track, artist, album and length, when lyrics are open or when you collect lyrics for search) and GitHub (update checks).

More: [building and releasing](docs/DEVELOPMENT.md).
