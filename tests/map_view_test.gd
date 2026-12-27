# {
#   "責務": { "MapViewTest": "地形の格子計算・地形メッシュの生成・拾得物の色対応を検査する" },
#   "処理": ["MapView と LootView の静的関数を検査する", "Godot の実行環境が無くても動く純粋計算だけを対象にする"],
#   "補足": ["BrMap は使わない（W3-3 の後に橋渡し試験で扱う）"]
# }
extends "res://tests/test_case.gd"

# 地形表示の静的関数を持つスクリプト
const MapView := preload("res://scripts/game/map_view.gd")
# 拾得物の表示の静的関数を持つスクリプト
const LootView := preload("res://scripts/game/loot_view.gd")

# 仕様のアイテムID（14種）
const ITEM_IDS := [
	"pistol", "assault_rifle", "shotgun", "sniper",
	"ammo_pistol", "ammo_rifle", "ammo_shotgun", "ammo_sniper",
	"bandage", "medkit", "shield_drink", "booster",
	"armor_light", "armor_heavy",
]

# {
#   "責務": { "test_grid_counts": "格子の頂点数とインデックス数が正しく求まることを検査する" },
#   "処理": ["4×3 の格子で頂点数 12、インデックス数 36 を検査する", "2未満の格子は 0 を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_grid_counts() -> void:
	check(MapView.grid_vertex_count(4, 3) == 12, "4×3 の頂点数は 12")
	check(MapView.grid_index_count(4, 3) == 36, "4×3 のインデックス数は 36")
	check(MapView.grid_vertex_count(0, 3) == 0, "幅 0 の頂点数は 0")
	check(MapView.grid_index_count(1, 3) == 0, "幅 1 はマスが無いので 0")

# {
#   "責務": { "test_terrain_mesh_shape": "高さ格子から作った地形メッシュの頂点数とインデックス数を検査する" },
#   "処理": ["4×3 の高さ格子でメッシュを作る", "頂点数 12・インデックス数 36 の1面になることを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_terrain_mesh_shape() -> void:
	var heights := PackedFloat32Array()
	heights.resize(12)
	heights.fill(1.0)
	var mesh: ArrayMesh = MapView.build_terrain_mesh(heights, 4, 3, 2.0)
	check(mesh != null, "地形メッシュが作られる")
	if mesh == null:
		return
	check(mesh.get_surface_count() == 1, "面は1つ")
	var arrays := mesh.surface_get_arrays(0)
	check(arrays[Mesh.ARRAY_VERTEX].size() == 12, "頂点数は 12")
	check(arrays[Mesh.ARRAY_INDEX].size() == 36, "インデックス数は 36")

# {
#   "責務": { "test_terrain_mesh_rejects_bad_input": "格子の大きさと高さの数が合わないとき null が返ることを検査する" },
#   "処理": ["高さの数が足りない場合を検査する", "幅が 1 の場合を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_terrain_mesh_rejects_bad_input() -> void:
	var short := PackedFloat32Array([0.0, 0.0, 0.0])
	check(MapView.build_terrain_mesh(short, 4, 3, 2.0) == null, "高さの数が足りないと null")
	var one_wide := PackedFloat32Array([0.0, 0.0])
	check(MapView.build_terrain_mesh(one_wide, 1, 2, 2.0) == null, "幅 1 は null")

# {
#   "責務": { "test_sample_height_interpolates": "高さの双線形補間と範囲外の丸めが正しいことを検査する" },
#   "処理": [
#     "5×5 の格子で x 方向に 0・1・2・3・4 の値を入れ、中心と端の値を検査する",
#     "格子の外は端の値に丸まることを検査する",
#     "格子が不正なら 0 を返すことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_height_interpolates() -> void:
	var ramp := PackedFloat32Array()
	for z in range(5):
		for x in range(5):
			ramp.append(float(x))
	# 幅 5・セル 2m なので x は -4 から 4 まで。値は x の添字と同じ
	check(is_equal_approx(MapView.sample_height(ramp, 5, 5, 2.0, -4.0, 0.0), 0.0), "左端は 0")
	check(is_equal_approx(MapView.sample_height(ramp, 5, 5, 2.0, 0.0, 0.0), 2.0), "中心は 2")
	check(is_equal_approx(MapView.sample_height(ramp, 5, 5, 2.0, 1.0, 0.0), 2.5), "中間は線形に 2.5")
	check(is_equal_approx(MapView.sample_height(ramp, 5, 5, 2.0, 100.0, 0.0), 4.0), "範囲の外は端の値 4 に丸める")
	check(MapView.sample_height(PackedFloat32Array([1.0]), 1, 1, 2.0, 0.0, 0.0) == 0.0, "格子が不正なら 0")

# {
#   "責務": { "test_road_band_mesh_counts": "道路の帯の頂点数・インデックス数と、不正な引数で null になることを検査する" },
#   "処理": [
#     "5×5 の平らな格子で、8 分割の帯を作り、頂点数 18・インデックス数 48 を検査する",
#     "分割数 2・道路の幅 0・内側の半径が 0 以下の時に null になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_road_band_mesh_counts() -> void:
	var flat := PackedFloat32Array()
	flat.resize(25)
	flat.fill(0.0)
	var band := MapView.build_road_band_mesh(flat, 5, 5, 2.0, 2.0, 1.0, 8, 0.1)
	check(band != null, "正しい引数では帯を作る")
	if band != null:
		var arrays := band.surface_get_arrays(0)
		check(arrays[Mesh.ARRAY_VERTEX].size() == 18, "頂点数は (8+1)×2 の 18")
		check(arrays[Mesh.ARRAY_INDEX].size() == 48, "インデックス数は 8×6 の 48")
	check(MapView.build_road_band_mesh(flat, 5, 5, 2.0, 2.0, 1.0, 2, 0.1) == null, "分割数 2 は null")
	check(MapView.build_road_band_mesh(flat, 5, 5, 2.0, 2.0, 0.0, 8, 0.1) == null, "道路の幅 0 は null")
	check(MapView.build_road_band_mesh(flat, 5, 5, 2.0, 0.5, 1.0, 8, 0.1) == null, "内側の半径が 0 以下は null")

# {
#   "責務": { "test_loot_colors_cover_all_ids": "仕様の14種のアイテムIDがすべて固有の色を持つことを検査する" },
#   "処理": ["14種それぞれの色を求める", "未知のIDは灰色の既定色になることを検査する", "同じ色が2種類に割り当たっていないことを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_loot_colors_cover_all_ids() -> void:
	var seen := {}
	var all_listed := true
	for item_id in ITEM_IDS:
		if not LootView.ITEM_COLORS.has(item_id):
			all_listed = false
		var color: Color = LootView.color_for_item(item_id)
		seen[color.to_html()] = true
	check(all_listed, "14種すべてが色の表に載っている")
	check(seen.size() == ITEM_IDS.size(), "14種の色が互いに異なる")
	check(LootView.color_for_item("unknown_item") == LootView.FALLBACK_COLOR, "未知のIDは既定色")

# {
#   "責務": { "test_loot_removed_on_pick": "picked の拾得物の箱だけが表示から消えることを検査する" },
#   "処理": [
#     "番号 7 と 8 の箱を並べ、2 件あることを検査する",
#     "番号 7 の picked で 7 だけが消えることを検査する",
#     "pickup_id の無い picked と拾得以外のイベントでは何も消えないことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_loot_removed_on_pick() -> void:
	var loot = LootView.new()
	loot.show_loot([
		{"id": 7, "item_id": "pistol", "position": Vector3(1, 0, 1)},
		{"id": 8, "item_id": "medkit", "position": Vector3(2, 0, 2)},
	])
	check(loot._boxes.size() == 2, "箱が2件できる")
	check(loot.remove_picked({"type": "picked", "player": 1, "item_id": "pistol", "pickup_id": 7}), "番号7の拾得で箱が消える")
	check(not loot._boxes.has(7) and loot._boxes.has(8), "消えるのは番号7の箱だけ")
	check(not loot.remove_picked({"type": "picked", "player": 1, "item_id": "medkit"}), "pickup_id が無ければ何も消さない")
	check(not loot.remove_picked({"type": "eliminated", "victim": 3, "killer": 1}), "拾得以外では何も消さない")
	check(loot._boxes.size() == 1, "残りは1件")
	loot.free()
