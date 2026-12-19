# Tetsuyomi

> **Note:** Currently, this project is **Linux Desktop only**. Windows and Android support are on the way!

<p align="center">
  <img src="Tetsuyomi-desktop/src-tauri/assets/logo.png" alt="Tetsuyomi Logo" width="160" height="160">
</p>

<p align="center">
  <b>A local-first, blazing-fast Rust and Tauri rewrite of TachiyomiSY / Mihon manga reader.</b>
</p>

<p align="center">
  <a href="#features">Features</a> •
  <a href="#architecture">Architecture</a> •
  <a href="#getting-started">Getting Started</a> •
  <a href="#license">License</a>
</p>

---

## Overview

**Tetsuyomi** is a modern, cross-platform manga reader designed for performance, privacy, and local-first reliability. Built on a shared Rust core library (`tetsuyomi-core`) powering native Tauri 2 desktop apps and mobile ports, it brings the advanced features of TachiyomiSY and Mihon to a high-performance, memory-efficient stack.

---

## Features

- **Blazing-Fast Core (`tetsuyomi-core`)**: Shared Rust library handling domain models, SQLite repositories, extensions, updates, and backup management.
- **Local-First & Private**: All library data, reading progress, and backups stay 100% on your device, with no mandatory cloud accounts.
- **Google Drive Cloud Sync & Backups**: Automated and manual local gzip backups with seamless one-click Google Drive upload, retention policy (keeping the last $N$ backups), and loopback OAuth flow. *(Note: Google Drive integration is currently a work in progress / experimental due to Google Cloud Console project setup hurdles).*
- **Advanced Reading Modes**:
  - Continuous auto-scroll with adjustable speed and start delay.
  - Per-chapter full refresh during reading.
  - Reader settings (single, continuous, webtoon) with custom margins and gaps.
- **Batch & Smart Migration**: Migrate entire categories or batches of manga between sources with preserved reading progress and bookmarks.
- **Smart Recommendations**: Integrated client support for MAL, AniList, and Neko recommendations.
- **Download Continuity**: Resumable chunk-based downloads (1MiB chunks) that survive app closures and network drops.
- **Timed & Batch Updates**: Two-phase library update scheduler with backoff delay and notification tracking.
- **Material Design 3 Dark Theme**: Sleek, distraction-free UI inspired by modern design standards.

---

## Project Structure

```
Tetsuyomi-repo/
├── tetsuyomi-core/         # Shared Rust core library (domain models, SQLite repos, sync engine)
├── Tetsuyomi-desktop/      # Cross-platform desktop shell (Tauri 2, Linux & Windows)
│   └── src-tauri/          # Tauri 2 desktop shell, MD3 HTML/JS UI, IPC commands
├── Tetsuyomi-android/      # Android port (Tauri 2 + Kotlin extension host)
└── .github/workflows/      # CI / release pipeline
```

---

## Architecture

Tetsuyomi separates business logic from platform presentation:
1. **`tetsuyomi-core`**: Pure Rust domain logic, `sqlx` SQLite data layer, backup serialization (protobuf-compatible gzip), Google Drive v3 REST API client, loopback OAuth server, and schedulers.
2. **`src-tauri`**: Tauri 2 desktop window shell bridging the frontend HTML/CSS/JS SPA to `tetsuyomi-core` via type-safe `#[tauri::command]` IPC handlers.

---

## Getting Started

### Prerequisites

- [Rust](https://rustup.rs/) (edition 2021)
- [Node.js](https://nodejs.org/) & npm (for Tauri CLI)
- Tauri 2 system dependencies (on Linux: `webkit2gtk4.1-devel`, `gtk3-devel`, `libsoup3-devel`)

### Building for Linux / Windows (Desktop)

```bash
# Build & test the shared core library
cd Tetsuyomi-repo/tetsuyomi-core
cargo test

# Build the Tauri desktop app (release bundles: AppImage, Deb, RPM, Pacman / NSIS)
cd Tetsuyomi-repo/Tetsuyomi-desktop
cargo tauri build --manifest-path src-tauri/Cargo.toml

# Run in development mode
cargo tauri dev --manifest-path src-tauri/Cargo.toml
```

### Releases

The release pipeline lives in `.github/workflows/release-desktop.yml` and cross-compiles
the desktop shell on both Linux and Windows runners, packaging:
- **Linux**: `.deb`, `.rpm`, `.AppImage`, `.tar.gz` (pacman)
- **Windows**: `.exe` (NSIS installer) and `MSI`

Artifacts are attached to the GitHub Release automatically when a `v*` tag is pushed.

---

## Acknowledgments & Inspiration

Inspired by the incredible work of the open-source manga reading community:
- **Tachiyomi** / **TachiyomiSY** / **Mihon** — For pioneering modern mobile manga reading architecture and extension contracts.
- **Suwayomi** — For exploring desktop/server bridges for Tachiyomi extensions.

---

## License

This project is licensed under the **Apache License 2.0**. See the [LICENSE](LICENSE) file for details.
