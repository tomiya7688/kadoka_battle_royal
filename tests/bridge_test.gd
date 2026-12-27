# {
#   "責務": { "TestBridge": "BrMap と BrWorld（GDExtension）の橋渡しを検査する。両クラスが登録されていない時はスキップする" },
#   "処理": [
#     "同じシードで作った BrMap の高さ格子が同一かを検査する",
#     "BrWorld を 600 tick 進め、エラーなく tick が 600 になることを検査する",
#     "どちらかのクラスが ClassDB に無ければ、検査せずにスキップと表示する"
#   ],
#   "補足": [
#     "BrMap・BrWorld が登録されていない環境（拡張が未読込み）ではスキップになる",
#     "スキップは検査件数に入れないが、テストランナーは test_ メソッドが例外なく終われば ok と数える（ランナーの変更は別作業）",
#     "メソッド名（generate・height_grid・step・tick）は gdext 側の #[func] と合わせている。合わなければ検査が ng になる"
#   ]
# }
extends "res://tests/test_case.gd"

# 検査に使うシード値（同じ値で2回作る）
const TEST_SEED := 12345
# 進行させる tick 数
const TICKS := 600
# 検査に必要な GDExtension クラス名
const REQUIRED_CLASSES := ["BrMap", "BrWorld"]

# {
#   "責務": { "_bridge_ready": "必要な GDExtension クラスが全て登録されているかを判定する" },
#   "処理": ["REQUIRED_CLASSES を順に ClassDB.class_exists で確かめる", "1つでも無ければ偽を返す"],
#   "引数": {},
#   "戻り値": { "ready": "全て登録されていれば真" },
#   "副作用": {}
# }
func _bridge_ready() -> bool:
	for name in REQUIRED_CLASSES:
		if not ClassDB.class_exists(name):
			return false
	return true

# {
#   "責務": { "_skip": "スキップした理由を表示する（検査は行わない）" },
#   "処理": ["不足しているクラス名を標準出力に出す"],
#   "引数": { "test_name": "スキップしたテストの名前" },
#   "戻り値": [],
#   "副作用": { "標準出力": "SKIP の行を表示する" }
# }
func _skip(test_name: String) -> void:
	var missing: Array[String] = []
	for name in REQUIRED_CLASSES:
		if not ClassDB.class_exists(name):
			missing.append(name)
	print("SKIP %s: 未登録のクラス %s" % [test_name, ", ".join(missing)])

# {
#   "責務": { "test_bridge_map_ring_kind": "環状道路の種類で BrMap が道路の配置を返し、島では空になることを検査する" },
#   "処理": [
#     "BrMap が無ければスキップする",
#     "種類 1 で生成し、ring_layout の半径・車の数（24）・武器の置き場所の数（40）を検査する",
#     "種類 0 では ring_layout が空になることを検査する"
#   ],
#   "補足": ["未知の種類の検査は Rust の map_kind_from_code の単体試験に任せる（GDScript 側では Godot のエラーを出さないため）"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "不一致があれば記録される", "標準出力": "スキップ時に SKIP を表示する" }
# }
func test_bridge_map_ring_kind() -> void:
	if not _bridge_ready():
		_skip("test_bridge_map_ring_kind")
		return
	var ring_map = ClassDB.instantiate("BrMap")
	ring_map.call("generate", TEST_SEED, 1)
	var ring: Dictionary = ring_map.call("ring_layout")
	check(is_equal_approx(float(ring.get("radius", 0.0)), 350.0), "環状道路の半径は既定の 350m")
	check(ring.get("cars", PackedVector3Array()).size() == 24, "車は 24 台")
	check(ring.get("weapon_spots", PackedVector3Array()).size() == 40, "武器の置き場所は 40 か所")
	var island_map = ClassDB.instantiate("BrMap")
	island_map.call("generate", TEST_SEED, 0)
	check((island_map.call("ring_layout") as Dictionary).is_empty(), "島では環状道路の辞書が空")

# {
#   "責務": { "test_bridge_map_same_seed": "同じシードの BrMap が同じ高さ格子を作ることを検査する" },
#   "処理": [
#     "BrMap が無ければスキップする",
#     "同じシードで2つ作り、height_grid の長さを比べる",
#     "各要素が一致することを比べる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "不一致があれば記録される", "標準出力": "スキップ時に SKIP を表示する" }
# }
func test_bridge_map_same_seed() -> void:
	if not _bridge_ready():
		_skip("test_bridge_map_same_seed")
		return
	var a = ClassDB.instantiate("BrMap")
	var b = ClassDB.instantiate("BrMap")
	check(a.has_method("generate"), "BrMap に generate が無い")
	if not a.has_method("generate") or not b.has_method("generate"):
		return
	a.call("generate", TEST_SEED, 0)
	b.call("generate", TEST_SEED, 0)
	var grid_a: PackedFloat32Array = a.call("height_grid")
	var grid_b: PackedFloat32Array = b.call("height_grid")
	check(grid_a.size() == grid_b.size(), "高さ格子の長さが一致しない")
	if grid_a.size() != grid_b.size():
		return
	var same := true
	for i in range(grid_a.size()):
		if grid_a[i] != grid_b[i]:
			same = false
			break
	check(same, "同じシードの高さ格子の内容が一致しない")

# {
#   "責務": { "test_bridge_world_600_ticks": "BrWorld を 600 tick 進め、エラーなく tick が 600 になることを検査する" },
#   "処理": [
#     "BrWorld が無ければスキップする",
#     "BrWorld を作り、step を 600 回呼ぶ",
#     "tick が 600 になることを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "進行できない・tick が違う時に記録される", "標準出力": "スキップ時に SKIP を表示する" }
# }
func test_bridge_world_600_ticks() -> void:
	if not _bridge_ready():
		_skip("test_bridge_world_600_ticks")
		return
	var world = ClassDB.instantiate("BrWorld")
	check(world.has_method("step"), "BrWorld に step が無い")
	if not world.has_method("step"):
		return
	world.call("start_offline", TEST_SEED, 0)
	for i in range(TICKS):
		world.call("step", {})
	check(int(world.call("tick")) == TICKS, "600 tick 後の tick が 600 にならない")

# {
#   "責務": { "test_bridge_world_ring_600_ticks": "環状道路の種類の BrWorld を 600 tick 進め、エラーなく tick が 600 になることを検査する" },
#   "処理": [
#     "BrWorld が無ければスキップする",
#     "種類 1（環状道路）で start_offline し、step を 600 回呼ぶ",
#     "tick が 600 になり、自分の状態が取れることを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "進行できない・tick が違う・状態が取れない時に記録される", "標準出力": "スキップ時に SKIP を表示する" }
# }
func test_bridge_world_ring_600_ticks() -> void:
	if not _bridge_ready():
		_skip("test_bridge_world_ring_600_ticks")
		return
	var world = ClassDB.instantiate("BrWorld")
	check(world.has_method("step"), "BrWorld に step が無い")
	if not world.has_method("step"):
		return
	world.call("start_offline", TEST_SEED, 1)
	for i in range(TICKS):
		world.call("step", {})
	check(int(world.call("tick")) == TICKS, "環状道路の 600 tick 後の tick が 600 にならない")
	check(not (world.call("get_self_state") as Dictionary).is_empty(), "環状道路の試合で自分の状態が取れない")
