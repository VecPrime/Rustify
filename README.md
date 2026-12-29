<div align="center">

<img src="docs/banner.png" width="100%" alt="Rustify: a small, native Spotify player for Windows">

<br>

[![Latest release](https://img.shields.io/github/v/release/VecPrime/Rustify?label=download&color=2b6cff&style=for-the-badge)](https://github.com/VecPrime/Rustify/releases/latest)
[![Build](https://img.shields.io/github/actions/workflow/status/VecPrime/Rustify/release.yml?branch=main&style=for-the-badge&label=build)](https://github.com/VecPrime/Rustify/actions)

![Windows 10 and 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2b6cff)
![Rust](https://img.shields.io/badge/built%20with-Rust-b7410e)
![Premium](https://img.shields.io/badge/needs-Spotify%20Premium-1db954)
![No browser engine](https://img.shields.io/badge/browser%20engine-none-555)

**[Features](#-features) · [Screenshots](#-screenshots) · [Install](#-install) · [Setup](#-one-time-spotify-setup) · [Shortcuts](#%EF%B8%8F-shortcuts) · [Good to know](#-good-to-know)**

</div>

## ✨ Features

<table>
<tr>
<td width="50%" valign="top">

### 🎧 Listening
- Native streaming, crossfade, gapless, autoplay
- 96 / 160 / 320 kbps
- Six-band equaliser with presets, loudness level, mono
- Choice of output device, Spotify Connect speaker

</td>
<td width="50%" valign="top">

### 🔀 Your rules
- True shuffle of a playlist, Liked Songs or every pin
- Play next, or add to the queue
- Trim intros and outros
- Block songs or artists, with Undo
- Sleep timer

</td>
</tr>
<tr>
<td valign="top">

### 🔎 Finding things
- Fast search with recent searches
- Paste a Spotify link to open it
- Jump to the playing song in a long list
- Filter and sort long lists
- Search Liked Songs by a line of lyrics
- Back and forward, like a browser

</td>
<td valign="top">

### 📚 Library
- Pinned playlists in the sidebar
- Make playlists, add and remove songs
- Copy a song link
- Artists split into Albums, EPs and Singles

</td>
</tr>
<tr>
<td valign="top">

### 🎨 Looks
- Dark or light, any colour
- Your own picture or GIF behind frosted panels
- Accent follows the album art, or your pick
- Animations, loading screen, blackout mode

</td>
<td valign="top">

### 🖥️ Desktop
- Mini player that stays on top
- Global shortcuts that work in games
- Reopens where you left off
- Tray with the current song, media keys, Discord status
- Signed auto-update, and an error log you can open

</td>
</tr>
</table>

## 📸 Screenshots

<div align="center">
<img src="docs/background.png" width="49%" alt="Custom background"> <img src="docs/nowplaying.png" width="49%" alt="Now playing panel">
<img src="docs/liked.png" width="49%" alt="Sorted Liked Songs"> <img src="docs/lyrics.png" width="49%" alt="Synced lyrics">
<img src="docs/appearance.png" width="49%" alt="Appearance settings"> <img src="docs/queue.png" width="49%" alt="Queue">
<br><img src="docs/mini.png" width="380" alt="Mini player">
<br><sub>Screenshots use made-up music and artwork.</sub>
</div>

## 📦 Install

1. Download **Rustify-setup.exe** from the [latest release](https://github.com/VecPrime/Rustify/releases/latest) and run it.
   Windows may warn about an unknown publisher: choose **More info → Run anyway**.
2. Do the one-time setup below.

Updates arrive inside the app. Each one is checked against a signature before it installs.

## 🔑 One-time Spotify setup

You need **Spotify Premium**.

1. Open the [Spotify Developer Dashboard](https://developer.spotify.com/dashboard) and choose **Create app**. Any name and description will do.
2. Under **Redirect URIs** add exactly `http://127.0.0.1:8888/callback`, and tick **Web API**.
3. Copy the **Client ID** (never the secret) into Rustify and press **Sign in with Spotify**.
4. Approve twice in your browser: once for your library, once for playback.

> **Updating from 2.0?** Sign out and in once to allow *Add to playlist*.

**Sharing with friends:** each person can make their own Client ID. If they use yours, add them under *User Management* (up to five people).

## ⌨️ Shortcuts

| In the app | |
|---|---|
| <kbd>Space</kbd> | Play or pause |
| <kbd>←</kbd> <kbd>→</kbd> | Jump 5 seconds |
| <kbd>Ctrl</kbd> + <kbd>←</kbd> <kbd>→</kbd> | Previous or next song |
| <kbd>Ctrl</kbd> + <kbd>↑</kbd> <kbd>↓</kbd> | Volume |
| <kbd>Ctrl</kbd> + <kbd>K</kbd> | Search |
| <kbd>Ctrl</kbd> + <kbd>M</kbd> | Mini player |
| <kbd>Alt</kbd> + <kbd>←</kbd> <kbd>→</kbd>, mouse side buttons | Back and forward |
| Scroll over the volume bar | Volume |

| Anywhere (turn on in **Settings → General**) | |
|---|---|
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>Space</kbd> | Play or pause |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>←</kbd> <kbd>→</kbd> | Previous or next song |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>↑</kbd> <kbd>↓</kbd> | Volume |
| <kbd>Ctrl</kbd> + <kbd>Alt</kbd> + <kbd>L</kbd> | Save to Liked Songs |

## 💡 Good to know

- **Unofficial.** Playback uses [librespot](https://github.com/librespot-org/librespot), which Spotify does not endorse and which may go against Spotify's terms. Use it at your own risk. Not affiliated with Spotify.
- **Spotify's limits** for personal developer apps: search returns 10 results per type.
- **Where things live:** refresh tokens in Windows Credential Manager; settings and up to 80 MB of artwork in `%LOCALAPPDATA%\Rustify`.
- **Network:** talks to Spotify, lrclib.net (track, artist, album and length, when lyrics are open or when you collect lyrics for search) and GitHub (update checks).

## 🛠️ Building

See [building and releasing](docs/DEVELOPMENT.md). The patched librespot crates in `vendor/` keep their [MIT licence](vendor/LICENSE-librespot).
