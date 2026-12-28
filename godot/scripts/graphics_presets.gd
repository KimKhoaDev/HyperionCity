extends Node

signal preset_changed(preset_index: int, preset_name: String)

enum Preset {
	POTATO_60 = 0,
	BALANCED = 1,
	ULTRA = 2,
}

const PRESET_CONFIGS: Array[Dictionary] = [
	{
		"name": "Potato 60FPS",
		"scaling_3d_scale": 0.72,
		"msaa_3d": Viewport.MSAA_DISABLED,
		"mesh_lod_threshold": 2.5,
		"shadows_enabled": false,
		"shadow_atlas_size": 1024,
		"shadow_max_distance": 32.0,
		"max_fps": 60,
		"texture_streaming": false,
	},
	{
		"name": "Balanced",
		"scaling_3d_scale": 0.90,
		"msaa_3d": Viewport.MSAA_2X,
		"mesh_lod_threshold": 1.25,
		"shadows_enabled": true,
		"shadow_atlas_size": 2048,
		"shadow_max_distance": 75.0,
		"max_fps": 0,
		"texture_streaming": true,
	},
	{
		"name": "Ultra",
		"scaling_3d_scale": 1.00,
		"msaa_3d": Viewport.MSAA_4X,
		"mesh_lod_threshold": 0.75,
		"shadows_enabled": true,
		"shadow_atlas_size": 4096,
		"shadow_max_distance": 150.0,
		"max_fps": 0,
		"texture_streaming": true,
	},
]

var _current_preset_index: int = Preset.BALANCED
var _current_dynamic_scale: float = 0.90


func _ready() -> void:
	apply_preset(_current_preset_index)


func apply_preset(index: int) -> void:
	var clamped_index := clampi(index, 0, PRESET_CONFIGS.size() - 1)
	_current_preset_index = clamped_index

	var cfg: Dictionary = PRESET_CONFIGS[clamped_index]
	var viewport := get_viewport()

	if viewport != null:
		var base_scale: float = float(cfg["scaling_3d_scale"])
		_current_dynamic_scale = base_scale
		viewport.scaling_3d_scale = base_scale
		viewport.msaa_3d = int(cfg["msaa_3d"]) as Viewport.MSAA
		viewport.mesh_lod_threshold = float(cfg["mesh_lod_threshold"])

		var is_compat := _is_compatibility_renderer()
		# Safe directional shadow hints; Compatibility renderer skips Forward+/Mobile atlas features if unsupported.
		if not is_compat:
			RenderingServer.directional_shadow_atlas_set_size(int(cfg["shadow_atlas_size"]), true)
		else:
			RenderingServer.directional_shadow_atlas_set_size(int(cfg["shadow_atlas_size"]), false)

	_apply_directional_light_settings(
		bool(cfg["shadows_enabled"]),
		float(cfg["shadow_max_distance"])
	)

	Engine.max_fps = int(cfg["max_fps"])

	# Note: Texture streaming is only enabled when not running on gl_compatibility.
	var want_streaming := bool(cfg["texture_streaming"]) and not _is_compatibility_renderer()
	if want_streaming:
		# Hook for Forward+/Mobile texture streaming manager in Phase 2+.
		pass

	preset_changed.emit(_current_preset_index, String(cfg["name"]))


func cycle_preset() -> int:
	var next_index := (_current_preset_index + 1) % PRESET_CONFIGS.size()
	apply_preset(next_index)
	return next_index


func apply_dynamic_resolution(scale: float) -> void:
	var clamped := clampf(scale, 0.65, 1.00)
	if is_equal_approx(clamped, _current_dynamic_scale):
		return
	_current_dynamic_scale = clamped
	var viewport := get_viewport()
	if viewport != null:
		viewport.scaling_3d_scale = clamped


func get_current_preset_index() -> int:
	return _current_preset_index


func get_current_preset_name() -> String:
	return String(PRESET_CONFIGS[_current_preset_index]["name"])


func get_current_resolution_scale() -> float:
	return _current_dynamic_scale


func _is_compatibility_renderer() -> bool:
	var method := String(ProjectSettings.get_setting("rendering/renderer/rendering_method", "gl_compatibility"))
	return method == "gl_compatibility"


func _apply_directional_light_settings(shadows_enabled: bool, max_distance: float) -> void:
	var tree := get_tree()
	if tree == null or tree.current_scene == null:
		return
	for node in tree.current_scene.find_children("*", "DirectionalLight3D", true, false):
		var sun := node as DirectionalLight3D
		if sun != null:
			sun.shadow_enabled = shadows_enabled
			sun.directional_shadow_max_distance = max_distance
