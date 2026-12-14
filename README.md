# Android Remote Web

A lightweight, self-contained Rust web remote control for Android devices over **ADB TCP** (`:5555`) and **Android 11+ Wireless Debugging** (with pairing PIN support). Built with **Axum** and **Tokio**, embedding the web UI directly into the compiled binary so you can control your phone from any browser on your LAN or private mesh network.

## Features

- **Persistent ADB Shell Worker:** Keeps a background `adb -s <addr> shell` pipe open instead of spawning a new `adb` process per press, reducing command overhead.
- **Media, Volume, Seek & Navigation Controls:**
  - Playback: Play/Pause (`85`), Next (`87`), Previous (`88`), Stop (`86`)
  - Seeking: Dispatch `fast-forward` and `rewind` to the active media session (when supported by the media player)
  - Volume & Display: Volume Up (`24`), Volume Down (`25`), Mute (`164`), Brightness Up/Down (`221` / `220`)
  - System & Navigation: Back (`4`), Home (`3`), Recents (`187`), Power (`26`), Expand Notifications (`cmd statusbar expand-notifications`), Screenshot (`120`)
- **Direct Text Input:** Sends text from the browser to the active Android input field via `input text`.
- **Wireless Debugging PIN Pairing:** Optional **Pair PIN** panel (`adb pair <ip:pair_port> <pin>`) for devices using pairing codes and rotating connection ports, alongside standard `:5555` TCP connections.
- **Browser IP Memory:** Saves addresses in `localStorage` with quick-select chips and removal buttons.
- **Live Command Log & Counter:** Tracks total commands sent (`Sent: N`), last action status, and a scrollable timestamped log so rapid presses (such as volume steps) are immediately visible.
- **Optional Token Auth:** Protect API routes with `REMOTE_TOKEN` (`X-Remote-Token` header or `Authorization: Bearer <token>`).
- **Responsive Embedded UI:** Single-file HTML/CSS/JS baked into the binary via `include_str!`, scaling comfortably from mobile screens up to wide desktop layouts.

## Prerequisites

- **Rust** toolchain (`cargo`, `rustc`)
- **`adb`** installed and available in `PATH` on the host machine running this server
- **Target Android device** with **Wireless debugging** or **ADB over TCP** enabled and authorized

## Project Structure

```text
android-remote-web/
├── Cargo.toml
├── src/
│   └── main.rs
└── web/
    └── index.html