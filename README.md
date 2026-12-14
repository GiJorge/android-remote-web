# Android Remote Web

A lightweight, self-contained Rust web remote control for Android devices over **ADB TCP** (`:5555`) and **Android 11+ Wireless Debugging** (with pairing PIN support). Built with **Axum** and **Tokio**, embedding the web UI directly into the compiled binary so you can control your phone from any browser on your LAN or private mesh network.

![App Screenshot](./Screenshot.png)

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
```

## Build & Run

Bash

```shell
cargo build --release
strip target/release/android-remote-web

BIND_ADDR=0.0.0.0:8080 \
PHONE_ADDR=127.0.0.1:5555 \
REMOTE_TOKEN=your-secret-token \
./target/release/android-remote-web
```


  Open `http://<server-host>:8080` in your browser. If `REMOTE_TOKEN` is set, enter it in the token field at the top of the UI (stored in `localStorage` for convenience).

## Environment Variables

| **Variable** | **Default** | **Description** |
| --- | --- | --- |
| `BIND_ADDR` | `0.0.0.0:8080` | Interface and port the HTTP server listens on |
| `PHONE_ADDR` | `127.0.0.1:5555` | Default target `IP:Port` prefilled in the UI |
| `REMOTE_TOKEN` | *(unset)* | Optional bearer / `X-Remote-Token` secret required for `/api/*` routes |

## Connecting Devices

### Static / TCP Port (e.g., `:5555` or Loopback)

1. Enter `<ip>:5555` (or `127.0.0.1:5555` if running locally on the device).
2. Click **Save** (optional) and **Connect**.

### Wireless Debugging with PIN & Rotating Port

1. On the Android device, open **Developer options → Wireless debugging → Pair device with pairing code**.
2. In the web UI, click **Pair PIN**, enter the **Pair IP:Port** and **6-digit PIN**, and click **Pair**.
3. On the main **Wireless debugging** screen, copy the current **IP address & port** (which may change across reboots or toggles) into the main **Connect** field and click **Connect**.

> **Note on Seek Controls:** Seek/fast-forward/rewind behavior depends on the active media app on Android. Apps that expose seek/rewind/fast-forward actions on their media session respond to seek commands, while some music players ignore them or treat media keys differently.

## Security Note

This server executes `adb` commands against a connected Android device. Always set `REMOTE_TOKEN` and place the service behind HTTPS (for example, via a reverse proxy or private mesh network) rather than exposing it unauthenticated on a public network.

## License
  MIT GPL-3.0