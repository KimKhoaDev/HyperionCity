extends Node3D

const CHUNK_SIZE: float = 128.0
const ACTIVE_RADIUS: int = 2
const LOD_RADIUS: int = 4
const TELEMETRY_INTERVAL: float = 0.25
const STREAM_UPDATE_INTERVAL: float = 0.50

@onready var _camera: Camera3D = $Camera3D
@onready var _telemetry_panel: PanelContainer = $HUD/TelemetryPanel
@onready var _telemetry_label: Label = $HUD/TelemetryPanel/MarginContainer/TelemetryLabel

var _runtime: Node = null
var _streamer: Node3D = null
var _has_rust_runtime: bool = false
var _has_rust_streamer: bool = false

var _telemetry_accum: float = 0.0
var _stream_accum: float = 0.0
var _fallback_avg_frame_ms: float = 16.67
var _active_chunks: int = 0
var _lod_chunks: int = 0


func _ready() -> void:
	_init_native_extension()
	if GraphicsPresets != null:
		GraphicsPresets.preset_changed.connect(_on_preset_changed)
		_sync_preset_to_runtime(GraphicsPresets.get_current_preset_index())

	_refresh_stream_focus()
	_update_telemetry_display()

	var banner := _get_engine_banner()
	var driver := RenderingServer.get_current_rendering_driver_name()
	var adapter := RenderingServer.get_video_adapter_name()
	if adapter.is_empty():
		adapter = "Software/Unknown"

	print("[Hyperion] Booted | %s | rust_runtime=%s | rust_streamer=%s | driver=%s | gpu=%s | preset=%s" % [
		banner,
		str(_has_rust_runtime),
		str(_has_rust_streamer),
		driver,
		adapter,
		_get_preset_name(),
	])


func _process(delta: float) -> void:
	var frame_ms := delta * 1000.0
	var target_scale := 1.0

	if _has_rust_runtime and _runtime != null:
		target_scale = float(_runtime.call("record_frame_time_ms", frame_ms))
		_fallback_avg_frame_ms = float(_runtime.call("get_avg_frame_ms"))
	else:
		_fallback_avg_frame_ms = lerpf(_fallback_avg_frame_ms, frame_ms, 0.1)
		if GraphicsPresets != null:
			target_scale = GraphicsPresets.get_current_resolution_scale()

	if GraphicsPresets != null:
		GraphicsPresets.apply_dynamic_resolution(target_scale)

	_stream_accum += delta
	if _stream_accum >= STREAM_UPDATE_INTERVAL:
		_stream_accum = 0.0
		_refresh_stream_focus()

	_telemetry_accum += delta
	if _telemetry_accum >= TELEMETRY_INTERVAL:
		_telemetry_accum = 0.0
		_update_telemetry_display()


func _unhandled_input(event: InputEvent) -> void:
	if event.is_action_pressed("cycle_preset"):
		if GraphicsPresets != null:
			GraphicsPresets.cycle_preset()
		_update_telemetry_display()
	elif event.is_action_pressed("toggle_profiler"):
		if _telemetry_panel != null:
			_telemetry_panel.visible = not _telemetry_panel.visible


func _init_native_extension() -> void:
	if ClassDB.class_exists("HyperionEngineRuntime"):
		var inst: Variant = ClassDB.instantiate("HyperionEngineRuntime")
		if inst is Node:
			_runtime = inst as Node
			_runtime.name = "HyperionEngineRuntime"
			add_child(_runtime)
			_has_rust_runtime = true
	else:
		push_warning("[Hyperion] Native class HyperionEngineRuntime not loaded; running in GDScript fallback mode.")

	if ClassDB.class_exists("WorldChunkStreamer"):
		var streamer_inst: Variant = ClassDB.instantiate("WorldChunkStreamer")
		if streamer_inst is Node3D:
			_streamer = streamer_inst as Node3D
			_streamer.name = "WorldChunkStreamer"
			add_child(_streamer)
			_streamer.call("configure", CHUNK_SIZE, ACTIVE_RADIUS, LOD_RADIUS)
			_has_rust_streamer = true
	else:
		push_warning("[Hyperion] Native class WorldChunkStreamer not loaded; chunk streaming disabled.")


func _on_preset_changed(preset_index: int, _preset_name: String) -> void:
	_sync_preset_to_runtime(preset_index)


func _sync_preset_to_runtime(preset_index: int) -> void:
	if _has_rust_runtime and _runtime != null:
		_runtime.call("set_preset", preset_index)


func _refresh_stream_focus() -> void:
	if not _has_rust_streamer or _streamer == null:
		return
	var focus_pos := global_position
	if _camera != null:
		focus_pos = _camera.global_position
	var stats: Variant = _streamer.call("update_focus", focus_pos)
	if stats is Dictionary:
		var dict := stats as Dictionary
		_active_chunks = int(dict.get("active_count", _active_chunks))
		_lod_chunks = int(dict.get("lod_count", _lod_chunks))
	else:
		_active_chunks = int(_streamer.call("get_active_chunk_count"))


func _get_engine_banner() -> String:
	if _has_rust_runtime and _runtime != null:
		return String(_runtime.call("get_engine_banner"))
	return "Hyperion City Core (GDScript Fallback — native GDExtension not loaded)"


func _get_preset_name() -> String:
	if _has_rust_runtime and _runtime != null:
		return String(_runtime.call("get_preset_name"))
	if GraphicsPresets != null:
		return GraphicsPresets.get_current_preset_name()
	return "Unknown"


func _get_resolution_scale() -> float:
	if _has_rust_runtime and _runtime != null:
		return float(_runtime.call("get_resolution_scale"))
	if GraphicsPresets != null:
		return GraphicsPresets.get_current_resolution_scale()
	return 1.0


func _get_ram_budget_mb() -> int:
	if _has_rust_runtime and _runtime != null:
		return int(_runtime.call("get_ram_budget_mb"))
	return 3072


func _update_telemetry_display() -> void:
	if _telemetry_label == null:
		return

	var fps := Engine.get_frames_per_second()
	var static_ram_mb := float(OS.get_static_memory_usage()) / (1024.0 * 1024.0)
	var budget_mb := _get_ram_budget_mb()
	var driver := RenderingServer.get_current_rendering_driver_name()
	var gpu := RenderingServer.get_video_adapter_name()
	if gpu.is_empty():
		gpu = "N/A"
	var res_scale := _get_resolution_scale()

	_telemetry_label.text = (
		"%s\n" % _get_engine_banner()
		+ "FPS: %d  |  Avg Frame: %.2f ms\n" % [fps, _fallback_avg_frame_ms]
		+ "RAM: %.1f / %d MB (static)\n" % [static_ram_mb, budget_mb]
		+ "Renderer: %s  |  GPU: %s\n" % [driver, gpu]
		+ "Preset: %s  |  Res Scale: %.2fx\n" % [_get_preset_name(), res_scale]
		+ "Chunks: %d active (%d LOD)\n" % [_active_chunks, _lod_chunks]
		+ "F2: Cycle Preset | F3: Toggle Profiler"
	)
