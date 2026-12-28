# Hyperion City — Architecture

This document defines the Phase 1 architectural boundaries, Godot ↔ Rust data flow, performance budgets, renderer compatibility matrix, and multi-phase engineering roadmap for **Hyperion City**.

---

## 1. System & Crate Boundaries

Hyperion City keeps platform rendering, input, audio, and UI inside **Godot 4.8**, while isolating deterministic performance-critical systems inside a **Rust workspace** exposed via a single `cdylib` GDExtension (`hyperion_gdext`).

```mermaid
flowchart LR
    subgraph Godot["Godot 4.8 (godot/)"]
        Main["main.tscn (Root Node3D)"]
        Boot["boot_controller.gd"]
        Presets["GraphicsPresets (Autoload)"]
        HUD["CanvasLayer / TelemetryPanel"]
        RS["RenderingServer / Jolt Physics"]
    end

    subgraph Bridge["GDExtension Bridge (godot/hyperion_gdext.gdextension)"]
        Sym["gdext_rust_init (compat >= 4.7)"]
        Lib["hyperion_gdext (.so / .dll / .dylib)"]
    end

    subgraph Rust["Rust Workspace (rust/)"]
        GDExt["hyperion_gdext (cdylib bindings)"]
        RT["HyperionEngineRuntime (Node)"]
        WS["WorldChunkStreamer (Node3D)"]
        Core["Core Simulation & Governors"]
    end

    Main --> Boot
    Boot --> Presets
    Boot --> HUD
    Presets --> RS
    Boot -. "ClassDB.class_exists / instantiate" .-> Sym
    Sym --> Lib
    Lib --> GDExt
    GDExt --> RT
    GDExt --> WS
    RT --> Core
    WS --> Core
```

### Contract Summary (Phase 1)

- **Library base name:** `hyperion_gdext`
- **Entry symbol:** `gdext_rust_init`
- **Compatibility minimum:** `4.7` (targeting Godot `4.8-stable`)
- **Exposed classes:**
  - `HyperionEngineRuntime` (`extends Node`): preset state (`0=Potato60`, `1=Balanced`, `2=Ultra`), rolling frame-time smoothing, dynamic resolution scale output, RAM budget, and engine banner string.
  - `WorldChunkStreamer` (`extends Node3D`): grid chunk configuration (`chunk_size`, `active_radius`, `lod_radius`), focus-position streaming deltas (`loaded`, `unloaded`, `upgraded`, `downgraded`, `active_count`, `lod_count`), and active chunk count.

---

## 2. Per-Frame Data Flow

```mermaid
sequenceDiagram
    participant Godot as Godot Main Loop
    participant Boot as boot_controller.gd
    participant RT as HyperionEngineRuntime (Rust)
    participant WS as WorldChunkStreamer (Rust)
    participant GP as GraphicsPresets (Autoload)
    participant UI as TelemetryPanel

    Godot->>Boot: _ready()
    Boot->>RT: ClassDB.instantiate + add_child
    Boot->>WS: ClassDB.instantiate + configure(128.0, 2, 4)
    Boot->>RT: set_preset(current_preset_index)

    loop Every Frame (_process)
        Godot->>Boot: delta (seconds)
        Boot->>RT: record_frame_time_ms(delta * 1000.0)
        RT-->>Boot: target_resolution_scale (0.65..1.00)
        Boot->>GP: apply_dynamic_resolution(target_resolution_scale)
        opt Every 0.50s
            Boot->>WS: update_focus(camera.global_position)
            WS-->>Boot: {loaded, unloaded, upgraded, downgraded, active_count, lod_count}
        end
        opt Every 0.25s
            Boot->>UI: Refresh FPS, avg ms, static RAM vs budget, GPU, preset, chunks
        end
    end
```

### Graceful Fallback Guarantee

`boot_controller.gd` never hard-references native types at GDScript parse time. It guards instantiation with `ClassDB.class_exists(...)` and calls methods dynamically. This allows:
- Clean project imports in fresh CI/editor environments before native binaries are placed in `godot/bin/`.
- Headless smoke verification with clear diagnostic output (`[Hyperion] Booted | ...`).

---

## 3. Memory & Draw-Call Budgets

Designed around the lowest common denominator (**3 GB RAM Android devices** and **integrated GPU laptops**):

| Metric | Potato 60FPS | Balanced | Ultra |
| :--- | :--- | :--- | :--- |
| Frame Budget | `16.67 ms` (60 FPS cap) | `≤ 16.67 ms` target | Best effort |
| Static RAM Target (Engine + Game) | `≤ 600 MB` baseline (`3072 MB` device cap) | `≤ 1024 MB` | `≤ 2048 MB` |
| Active Chunk Radius | `2` (`5×5` = `25` active chunks @ `128 m`) | `2` | `2` (tunable Phase 2+) |
| LOD Ring Radius | `4` (`9×9 - 5×5` = `56` LOD chunks) | `4` | `4` (tunable Phase 2+) |
| Dynamic Resolution Clamp | `0.65x`–`1.00x` | `0.65x`–`1.00x` | `0.65x`–`1.00x` |
| Shadow Map Atlas | Disabled (`1024` hint) | `2048` (`75 m`) | `4096` (`150 m`) |
| Texture Streaming | Off (`gl_compatibility`) | On only if non-compat renderer | On only if non-compat renderer |

---

## 4. Renderer Compatibility Matrix

| Platform | Default Backend | Optional Backend | Texture Compression | Native Binary Path |
| :--- | :--- | :--- | :--- | :--- |
| **Android (ARM64)** | GLES 3 (`gl_compatibility`) | — | ETC2 / ASTC | `res://bin/android/arm64-v8a/libhyperion_gdext.so` |
| **Android (ARMv7)** | GLES 3 (`gl_compatibility`) | — | ETC2 / ASTC | `res://bin/android/armeabi-v7a/libhyperion_gdext.so` |
| **Windows (x86_64)** | OpenGL 3.3 (`gl_compatibility`) | Forward+ (future) | S3TC / BPTC | `res://bin/windows/hyperion_gdext.dll` |
| **Linux (x86_64)** | OpenGL 3.3 (`gl_compatibility`) | Forward+ (future) | S3TC / BPTC | `res://bin/linux/libhyperion_gdext.so` |
| **macOS Intel (x86_64)** | OpenGL 3.3 Core (`--rendering-driver opengl3`) | Metal (`--rendering-driver metal`) | S3TC / BPTC | `res://bin/macos/libhyperion_gdext.dylib` |

> **Why `gl_compatibility` by default?** It guarantees consistent shader compilation, lower driver overhead, and predictable startup across older Intel GPUs, Hackintosh setups, budget Windows laptops, and mid-to-low-end Android hardware.

---

## 5. Phase 1–6 Engineering Breakdown

1. **Phase 1 — Foundation & CI (Current):**
   - Godot 4.8 project config, `GL Compatibility`, Jolt Physics, input map, `GraphicsPresets` autoload, `boot_controller.gd`, minimal lit `main.tscn`, telemetry HUD.
   - Rust `gdext` contract (`HyperionEngineRuntime`, `WorldChunkStreamer`).
   - Two-workflow GitHub Actions pipeline (`rust-gdext.yml` + `godot-export.yml`) producing Linux/Windows/macOS Intel/Android artifacts with zero commercial signing licenses.
2. **Phase 2 — World Streaming & City Geometry:**
   - Tie `WorldChunkStreamer` delta dictionaries to async scene/mesh instantiation pools.
   - Procedural district blocks, road splines, and low-poly LOD impostor meshes.
3. **Phase 3 — Vehicle Physics:**
   - Jolt raycast/wheel suspension vehicle controller and drift/traction curves.
4. **Phase 4 — Character & Atmosphere:**
   - On-foot controller, spring-arm camera, dynamic sky/time-of-day cycle, ambient soundscapes.
5. **Phase 5 — Traffic & Pedestrian Simulation:**
   - Data-oriented Rust entity pools with spatial grid queries and instanced rendering (`MultiMeshInstance3D`).
6. **Phase 6 — Gameplay Loop & Packaging:**
   - Save/load serialization, missions/checkpoints, mobile touch UI overlay, store-ready release signing options.
