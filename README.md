# Hyperion City

An open-world, performance-first urban sandbox built with **Godot 4.8** and a **Rust GDExtension** simulation core (`gdext` 0.5.5), engineered to run smoothly at **60 FPS** even on 3 GB RAM mobile devices, integrated-GPU Windows laptops, and Intel x86_64 macOS / Hackintosh systems.

---

## Vision & Feature Roadmap

Hyperion City splits responsibilities cleanly: **Godot 4.8** handles rendering, scene composition, audio, input, and cross-platform export, while **Rust** powers deterministic world streaming, frame-time governors, traffic/NPC simulation, and memory-bounded data structures.

| Phase | Milestone | Status |
| :--- | :--- | :--- |
| **Phase 1** | Core architecture, Rust `gdext` bridge (`HyperionEngineRuntime`, `WorldChunkStreamer`), Godot 4.8 Compatibility boot scene, telemetry overlay, and automated cross-platform CI exports | **In Progress / Current** |
| **Phase 2** | Procedural district grid, modular road/building chunk streaming, LOD impostors, and occlusion tuning | Planned |
| **Phase 3** | Jolt Physics vehicle controller, suspension tuning, and drivable test city block | Planned |
| **Phase 4** | On-foot character controller, camera rig, day/night cycle, and ambient city audio | Planned |
| **Phase 5** | Rust-driven pedestrian/traffic AI swarms using data-oriented pools & spatial hashing | Planned |
| **Phase 6** | Missions, persistence/save system, audio/lighting polish, and mobile touch controls | Planned |

---

## Tech Stack

- **Engine:** Godot Engine `4.8-stable` (`GL Compatibility` default renderer)
- **Native Core:** Rust (stable) compiled via `gdext` `0.5.5` (`cdylib` library `hyperion_gdext`, entry symbol `gdext_rust_init`, `compatibility_minimum = "4.7"`)
- **Physics:** Jolt Physics (`physics/3d/physics_engine="Jolt Physics"`)
- **CI / CD:** GitHub Actions (Linux, Windows, macOS Intel x86_64, Android ARM64 & ARMv7)
- **Audio:** Low-latency driver target (`25 ms` output latency)

---

## 60 FPS / 3 GB RAM "Potato" Budget

Every preset targets predictable frame pacing and strict static RAM ceilings. The Rust runtime tracks rolling frame times and drives dynamic resolution scaling (`0.65x`–`1.00x`).

| Budget Category | Potato 60FPS | Balanced | Ultra |
| :--- | :--- | :--- | :--- |
| **Target Frame Rate** | `60 FPS` (capped, `16.6 ms`) | Uncapped (vsync/driver) | Uncapped |
| **Base 3D Resolution Scale** | `0.72x` (dynamic down to `0.65x`) | `0.90x` | `1.00x` |
| **MSAA 3D** | Disabled | 2× | 4× |
| **Mesh LOD Threshold** | `2.5` (aggressive) | `1.25` | `0.75` |
| **Directional Shadows** | Disabled (`1024` atlas hint) | Enabled (`2048`, `75 m`) | Enabled (`4096`, `150 m`) |
| **Total RAM Ceiling** | `≤ 3072 MB` device / lean static heap | `≤ 4096 MB` | Unconstrained desktop |
| **Texture Compression** | ETC2/ASTC (mobile), S3TC/BPTC (desktop) | ETC2/ASTC, S3TC/BPTC | ETC2/ASTC, S3TC/BPTC |

---

## Controls

| Action | Keys |
| :--- | :--- |
| Move Forward | `W` / `Up Arrow` |
| Move Back | `S` / `Down Arrow` |
| Move Left | `A` / `Left Arrow` |
| Move Right | `D` / `Right Arrow` |
| Jump | `Space` |
| Cycle Graphics Preset (`Potato 60FPS` → `Balanced` → `Ultra`) | `F2` |
| Toggle Telemetry / Profiler Overlay | `F3` |

---

## macOS Intel x86_64 & Hackintosh Guide

GitHub Actions builds an **ad-hoc signed** `x86_64` app bundle (`HyperionCity.app`) with no paid Apple Developer certificate required.

1. Download and unzip `HyperionCity-macos-x86_64.zip` from GitHub Actions artifacts.
2. Clear the quarantine extended attribute before first launch:
   ```bash
   xattr -cr /path/to/HyperionCity.app
   ```
3. Launch using the default **OpenGL 3.3 Core** compatibility backend (most reliable on older Intel GPUs and Hackintosh setups):
   ```bash
   /path/to/HyperionCity.app/Contents/MacOS/HyperionCity --rendering-driver opengl3
   ```
4. *(Optional)* On Metal-capable macOS Intel systems, you can test the Metal driver:
   ```bash
   /path/to/HyperionCity.app/Contents/MacOS/HyperionCity --rendering-driver metal
   ```

---

## Zero-License CI Artifact Downloads

Every push and pull request targeting `main` runs `.github/workflows/godot-export.yml`, producing ready-to-run artifacts without requiring local SDKs or commercial signing licenses:

- **`HyperionCity-windows-x86_64`** — Windows desktop archive (`.exe`, `.pck`, `hyperion_gdext.dll`)
- **`HyperionCity-android-debug-apk`** — Debug-signed APK bundling both `arm64-v8a` and `armeabi-v7a` native libraries
- **`HyperionCity-macos-x86_64`** — Ad-hoc signed macOS Intel x86_64 `.app` zip

---

## Local Build Instructions

### Prerequisites
- Rust stable toolchain (`rustup`)
- Godot `4.8-stable` editor
- For Android: `cargo-ndk` + Android NDK (`aarch64-linux-android`, `armv7-linux-androideabi`)

### 1. Build the Rust GDExtension

```bash
cd rust

# Lint & test
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace

# Linux x86_64
cargo build --release -p hyperion_gdext --target x86_64-unknown-linux-gnu
cp target/x86_64-unknown-linux-gnu/release/libhyperion_gdext.so ../godot/bin/linux/

# macOS Intel x86_64
cargo build --release -p hyperion_gdext --target x86_64-apple-darwin
cp target/x86_64-apple-darwin/release/libhyperion_gdext.dylib ../godot/bin/macos/

# Windows x86_64 (PowerShell / cmd)
cargo build --release -p hyperion_gdext --target x86_64-pc-windows-msvc
copy target\x86_64-pc-windows-msvc\release\hyperion_gdext.dll ..\godot\bin\windows\

# Android ARM64 & ARMv7
cargo ndk -t arm64-v8a -t armeabi-v7a -o ./android-libs build --release -p hyperion_gdext
cp -r android-libs/* ../godot/bin/android/
```

### 2. Import & Run in Godot 4.8

```bash
# Headless import & smoke check
godot --headless --path godot --import
godot --headless --path godot --quit-after 5

# Open interactively
godot --path godot
```

> **Note:** If the native GDExtension binary is not yet compiled for your host platform, `boot_controller.gd` checks `ClassDB.class_exists(...)` and gracefully falls back to GDScript so the project still imports and runs cleanly.

---

## License

This project is licensed under the **MIT License** — see [LICENSE](LICENSE) for details.

## Asset & Reference Attribution

- Engine: [Godot Engine](https://godotengine.org/) (MIT License)
- Rust bindings: [gdext / godot-rust](https://github.com/godot-rust/gdext) (MPL-2.0)
- Physics backend: [Jolt Physics](https://github.com/jrouwe/JoltPhysics) (MIT License)
- Phase 1 scene geometry, emblem icon (`godot/icon.svg`), and materials are original procedural assets created for Hyperion City (CC0/MIT compatible).
