<div align="center">

<img src="docs/banner.svg" alt="Loom, your music woven around you" width="100%">

<a href="https://github.com/loommusic/desktop/releases/latest"><img src="docs/get-windows.svg" alt="Download for Windows" height="46"></a>
&nbsp;
<a href="https://github.com/loommusic/desktop/releases/latest"><img src="docs/get-macos.svg" alt="Download for macOS" height="46"></a>
&nbsp;
<a href="https://github.com/loommusic/desktop/releases/latest"><img src="docs/get-linux.svg" alt="Download for Linux" height="46"></a>

[![Latest release](https://img.shields.io/github/v/release/loommusic/desktop?style=flat-square&label=release&labelColor=231008&color=EE7D52)](https://github.com/loommusic/desktop/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/loommusic/desktop/total?style=flat-square&labelColor=231008&color=EE7D52)](https://github.com/loommusic/desktop/releases)

[Features](#features) · [Install](#install) · [Shortcuts](#shortcuts) · [Build from source](#build-from-source)

</div>

<br>

<img src="docs/screens/home.webp" alt="Loom's home page, with the daily mixes and quick picks" width="100%">

Loom is a music player that feels at home on your desktop. There is no web view inside: every page, animation and lyric is drawn by the graphics card with [GPUI](https://www.gpui.rs), the framework behind the Zed editor.

## Features

<table>
  <tr>
    <td width="33%" valign="top">
      <img src="docs/icons/sparkles.svg" width="44" alt=""><br>
      <b>Daily mixes</b><br>
      Up to four mixes around your artists, plus Discovery, made of artists you have never played.
    </td>
    <td width="33%" valign="top">
      <img src="docs/icons/shuffle.svg" width="44" alt=""><br>
      <b>Quick picks</b><br>
      Songs for right now, each with the reason it is there. Refresh for another set.
    </td>
    <td width="33%" valign="top">
      <img src="docs/icons/queue.svg" width="44" alt=""><br>
      <b>Endless queue</b><br>
      When the queue runs low, Loom adds songs close to what you are playing.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <img src="docs/icons/lyrics.svg" width="44" alt=""><br>
      <b>Live lyrics</b><br>
      Synced lyrics on a backdrop that takes its colours from the cover.
    </td>
    <td valign="top">
      <img src="docs/icons/sliders.svg" width="44" alt=""><br>
      <b>Studio Tools</b><br>
      Ten-band equalizer, speed, pitch, reverb and a sleep timer.
    </td>
    <td valign="top">
      <img src="docs/icons/devices.svg" width="44" alt=""><br>
      <b>Loom Connect</b><br>
      See your other devices and move playback from one to another.
    </td>
  </tr>
  <tr>
    <td valign="top">
      <img src="docs/icons/import.svg" width="44" alt=""><br>
      <b>Playlist import</b><br>
      Paste a public link from Spotify, Deezer, Apple Music, YouTube, SoundCloud or Liner.
    </td>
    <td valign="top">
      <img src="docs/icons/wrapped.svg" width="44" alt=""><br>
      <b>Wrapped, all year</b><br>
      Your top artists and songs over 7 days, 30 days, 90 days, a year or all time.
    </td>
    <td valign="top">
      <img src="docs/icons/settings.svg" width="44" alt=""><br>
      <b>Part of the system</b><br>
      Media keys, system playback controls and built-in updates.
    </td>
  </tr>
</table>

### Mixes that follow your taste

Loom keeps track of what you really listen to and what you skip. Every day it builds new mixes from that, and each one has its own woven cover.

<img src="docs/screens/mix.webp" alt="A daily mix, with its woven cover and its songs" width="100%">

### Lyrics, front and centre

Lyrics light up as they are sung, and the background glows with the colours of the cover. When a song has syllable timing, Visual Lyrics adds two more ways to read it: **Tunnel**, a 3D camera flight through the words, and **Book**, where they fill the pages of a novel.

<img src="docs/screens/lyrics.webp" alt="Synced lyrics over a red and orange backdrop drawn from the cover" width="100%">

### Shape the sound

<table>
  <tr>
    <td width="46%"><img src="docs/screens/equalizer.webp" alt="The ten-band equalizer" width="100%"></td>
    <td valign="top">
      <b>Equalizer</b><br>
      Ten bands from 32 Hz to 16 kHz, 12 dB either way, with presets for genres and devices.<br><br>
      <b>Audio FX</b><br>
      Speed and pitch, linked or separate, and a reverb for slowed versions.<br><br>
      <b>Sleeper</b><br>
      Stops the music after 10 to 90 minutes, or at the end of the song.
    </td>
  </tr>
</table>

### More of Loom

<table>
  <tr>
    <td width="50%"><img src="docs/screens/wrapped.webp" alt="Wrapped, with listening time, top artists and top tracks"><br><b>Wrapped</b></td>
    <td width="50%"><img src="docs/screens/search.webp" alt="Search results with songs, artists and albums"><br><b>Search</b></td>
  </tr>
  <tr>
    <td><img src="docs/screens/playlist.webp" alt="A playlist whose banner is woven from its covers"><br><b>Playlists</b></td>
    <td><img src="docs/screens/library.webp" alt="The library, with playlists and recently played songs"><br><b>Library</b></td>
  </tr>
</table>

### Make it yours

Light or dark, with eight accent colours.

<img src="docs/accents.svg" alt="Loom Peach, Electric Indigo, Emerald Mint, Rose Crimson, Cobalt Sky, Amber Gold, Amethyst and Coral Sunset" width="100%">

## Install

Get the file for your system from the [latest release](https://github.com/loommusic/desktop/releases/latest). Loom then tells you when a new version is out.

| System | File | |
| :-- | :-- | :-- |
| Windows x64 | `Loom-Setup-<version>.exe` | Installer |
| Windows x64 | `Loom-<version>-windows-x64.exe` | Portable, nothing to install |
| macOS, Apple silicon | `Loom-<version>-macos-arm64.dmg` | Drag Loom to Applications |
| Linux x64 | `Loom-<version>-linux-x64.AppImage` | Make it executable, then run it |
| Linux x64 | `Loom-<version>-linux-x64.tar.gz` | The binary on its own |

You sign in with a Loom account: email, Discord or Google.

## Shortcuts

| Keys | Action |
| :-- | :-- |
| <kbd>Space</kbd> | Play or pause |
| <kbd>Ctrl</kbd> <kbd>K</kbd> or <kbd>Cmd</kbd> <kbd>K</kbd> | Search |
| <kbd>Esc</kbd> | Close the settings |
| Scroll on the volume bar | Change the volume |
| Media keys | Play, pause, next and previous |

## Build from source

You need [Rust](https://rustup.rs) stable, 1.88 or newer.

```bash
git clone https://github.com/loommusic/desktop.git
cd desktop
cargo run --release
```

<details>
<summary><b>What each system needs</b></summary>

<br>

**Windows**: Visual Studio Build Tools with the C++ workload.

**macOS**: the Xcode command line tools.

**Linux** (Debian and Ubuntu):

```bash
sudo apt-get install -y \
  pkg-config cmake \
  libasound2-dev libdbus-1-dev \
  libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libvulkan-dev libfontconfig1-dev \
  libxcb1-dev libxcb-shape0-dev libxcb-xfixes0-dev
```

</details>

<details>
<summary><b>Where things are</b></summary>

<br>

| Path | What it holds |
| :-- | :-- |
| `src/views/home/` | Pages, player bar, lyrics and Studio Tools |
| `src/views/visual_lyrics.rs` | The Tunnel and Book lyrics |
| `src/mixes.rs` | Daily mixes, quick picks and the endless queue |
| `src/audio.rs` | Decoding, equalizer, speed, pitch and reverb |
| `src/connect.rs` | Loom Connect |
| `src/api.rs` | The Loom server |
| `src/theme.rs` | Light and dark themes, accent colours |
| `assets/` | Fonts, icons and woven artwork |
| `installer/` | The Windows installer |

Loom keeps its own files in `.loom-desktop`, in your home folder.

</details>

## The rest of Loom

[Web app](https://github.com/loommusic/pwa) · [Android](https://github.com/loommusic/android) · [Server](https://github.com/loommusic/server)

<br>

<div align="center">
<sub>Album covers, songs and lyrics in the screenshots belong to their owners.</sub>
</div>
