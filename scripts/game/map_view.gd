# {
#   "責務": { "MapView": "BrMap のデータから地形メッシュ・建物・木・岩（プリミティブ）を生成して表示する（表示のみで衝突は持たない）" },
#   "処理": [
#     "BrMap を生成し、高さ格子と建物・木・岩の一覧を取り出す（_fetch_map_data に集約）",
#     "高さ格子から地形の ArrayMesh を作る（build_terrain_mesh）",
#     "建物・木・岩を BoxMesh・CylinderMesh・SphereMesh で子ノードとして作る"
#   ],
#   "フィールド": {
#     "CELL_SIZE": "格子1マスの一辺の長さ（メートル）",
#     "TERRAIN_COLOR": "地形の色",
#     "BUILDING_COLOR": "建物の色",
#     "TREE_TRUNK_COLOR": "木の幹の色",
#     "TREE_CROWN_COLOR": "木の葉の色",
#     "ROCK_COLOR": "岩の色"
#   },
#   "補足": [
#     "BrMap（Rust の GDExtension クラス、W3-3 で作成）は未実装の間は存在しない。ClassDB.instantiate で取得し、無ければ何もしない",
#     "BrMap の呼び出し名は design.md に個別の節が無いため仮の名前を使う。接続時に br_gdext の実名へ合わせる",
#     "class_name は付けない（--script 実行時に res:// パスで読み込むため）"
#   ]
# }
extends Node3D

# 格子1マスの一辺の長さ（メートル）
const CELL_SIZE := 2.0
# 地形の色（暗い緑）
const TERRAIN_COLOR := Color(0.32, 0.45, 0.28)
# 建物の色（灰色のコンクリート）
const BUILDING_COLOR := Color(0.62, 0.62, 0.6)
# 木の幹の色
const TREE_TRUNK_COLOR := Color(0.4, 0.27, 0.15)
# 木の葉の色
const TREE_CROWN_COLOR := Color(0.18, 0.4, 0.18)
# 岩の色
const ROCK_COLOR := Color(0.5, 0.48, 0.45)

# 表示用の子ノード（地形・建物・木・岩）をまとめる親ノード
var _content: Node3D = null

# {
#   "責務": { "load_map": "指定シードの BrMap を読み込み、地形と配置物を作り直す" },
#   "処理": [
#     "既存の表示を消す",
#     "BrMap からデータを取り出す（取得できなければ何もしない）",
#     "地形・建物・木・岩を作る"
#   ],
#   "引数": { "map_seed": "マップのシード（クライアントとサーバーで同じ値）" },
#   "戻り値": [],
#   "副作用": { "シーン": "子ノードを作り直す" }
# }
func load_map(map_seed: int) -> void:
	# 前回の表示を消す
	if _content != null:
		_content.queue_free()
	_content = Node3D.new()
	add_child(_content)

	# BrMap からデータを取る（未実装なら空）
	var data := _fetch_map_data(map_seed)
	if data.is_empty():
		return

	# 地形メッシュ
	var terrain := build_terrain_mesh(data["heights"], data["width"], data["depth"], CELL_SIZE)
	if terrain != null:
		var terrain_instance := MeshInstance3D.new()
		terrain_instance.mesh = terrain
		terrain_instance.material_override = _make_material(TERRAIN_COLOR)
		_content.add_child(terrain_instance)

	# 建物
	for building in data["buildings"]:
		var size: Vector3 = building["size"]
		var base: Vector3 = building["position"]
		_content.add_child(make_box(size, base + Vector3(0, size.y * 0.5, 0), BUILDING_COLOR))

	# 木（幹と葉）
	for tree in data["trees"]:
		var base: Vector3 = tree["position"]
		var height: float = tree["height"]
		_content.add_child(make_cylinder(0.3, 0.3, height * 0.6, base + Vector3(0, height * 0.3, 0), TREE_TRUNK_COLOR))
		_content.add_child(make_sphere(height * 0.35, base + Vector3(0, height * 0.75, 0), TREE_CROWN_COLOR))

	# 岩
	for rock in data["rocks"]:
		var base: Vector3 = rock["position"]
		var radius: float = rock["radius"]
		_content.add_child(make_sphere(radius, base + Vector3(0, radius * 0.5, 0), ROCK_COLOR))

# {
#   "責務": { "_fetch_map_data": "BrMap を生成し、表示に必要なデータを辞書にまとめる（BrMap 呼び出しはここだけ）" },
#   "処理": [
#     "ClassDB で BrMap を作る。無ければ空の辞書を返す",
#     "generate(seed) を呼ぶ",
#     "高さ格子・格子の幅と奥行き・建物・木・岩の一覧を辞書に詰める"
#   ],
#   "引数": { "map_seed": "マップのシード" },
#   "戻り値": {
#     "data": "heights（PackedFloat32Array）、width・depth（int）、buildings・trees・rocks（Array）。BrMap が無いときは空の辞書"
#   },
#   "副作用": { "警告": "BrMap が無いときは push_warning を出す" }
# }
func _fetch_map_data(map_seed: int) -> Dictionary:
	# BrMap は GDExtension のクラス。未登録なら null になる
	var map = ClassDB.instantiate("BrMap")
	if map == null:
		push_warning("BrMap が未登録のため地形を作りません（W3-3 の後に接続）")
		return {}

	# 生成と各データの取得（仮の呼び出し名。接続時に br_gdext の実名へ合わせる）
	map.call("generate", map_seed)
	return {
		"heights": map.call("height_grid"),
		"width": map.call("grid_width"),
		"depth": map.call("grid_depth"),
		"buildings": map.call("buildings"),
		"trees": map.call("trees"),
		"rocks": map.call("rocks"),
	}

# {
#   "責務": { "grid_vertex_count": "幅と奥行きの格子から頂点数を求める（純粋計算）" },
#   "処理": ["幅と奥行きを掛ける", "負の値や 0 の場合は 0 を返す"],
#   "引数": { "width": "x 方向の頂点数", "depth": "z 方向の頂点数" },
#   "戻り値": { "count": "頂点数" },
#   "副作用": {}
# }
static func grid_vertex_count(width: int, depth: int) -> int:
	# 負の値は 0 として扱う
	if width <= 0 or depth <= 0:
		return 0
	return width * depth

# {
#   "責務": { "grid_index_count": "幅と奥行きの格子から、三角形2枚ずつのインデックス数を求める（純粋計算）" },
#   "処理": ["マス数（幅-1）×（奥行き-1）を求め、1マスあたり6インデックスを掛ける", "2未満の格子は 0 を返す"],
#   "引数": { "width": "x 方向の頂点数", "depth": "z 方向の頂点数" },
#   "戻り値": { "count": "インデックス数" },
#   "副作用": {}
# }
static func grid_index_count(width: int, depth: int) -> int:
	# 頂点が2未満だとマスが無い
	if width < 2 or depth < 2:
		return 0
	return (width - 1) * (depth - 1) * 6

# {
#   "責務": { "build_terrain_mesh": "高さ格子から地形の ArrayMesh を作る（純粋計算でメッシュを作る）" },
#   "処理": [
#     "格子の大きさと高さの数が合わなければ null を返す",
#     "各頂点の位置と、周りの高さから求めた法線を並べる",
#     "1マスごとに2枚の三角形を並べる（表は上向き）"
#   ],
#   "引数": {
#     "heights": "頂点ごとの高さ（幅×奥行きの要素数、x が速く動く順）",
#     "width": "x 方向の頂点数",
#     "depth": "z 方向の頂点数",
#     "cell": "格子1マスの一辺の長さ"
#   },
#   "戻り値": { "mesh": "地形の ArrayMesh。作れないときは null" },
#   "副作用": {}
# }
static func build_terrain_mesh(heights: PackedFloat32Array, width: int, depth: int, cell: float) -> ArrayMesh:
	# 格子の大きさと配列の数が合わなければ作らない
	if width < 2 or depth < 2 or heights.size() != grid_vertex_count(width, depth):
		return null

	var verts := PackedVector3Array()
	var normals := PackedVector3Array()
	verts.resize(width * depth)
	normals.resize(width * depth)

	for z in range(depth):
		for x in range(width):
			var i := z * width + x
			verts[i] = Vector3(x * cell, heights[i], z * cell)
			# 左右と前後の高さの差から法線を求める（端は内側の値で代用する）
			var xl := maxi(x - 1, 0)
			var xr := mini(x + 1, width - 1)
			var zu := maxi(z - 1, 0)
			var zd := mini(z + 1, depth - 1)
			var dhdx := (heights[z * width + xr] - heights[z * width + xl]) / ((xr - xl) * cell)
			var dhdz := (heights[zd * width + x] - heights[zu * width + x]) / ((zd - zu) * cell)
			normals[i] = Vector3(-dhdx, 1.0, -dhdz).normalized()

	# 三角形の並び（表は上向きで時計回り）
	var indices := PackedInt32Array()
	indices.resize(grid_index_count(width, depth))
	var k := 0
	for z in range(depth - 1):
		for x in range(width - 1):
			var a := z * width + x
			var b := a + 1
			var c := a + width
			var d := c + 1
			indices[k] = a
			indices[k + 1] = b
			indices[k + 2] = c
			indices[k + 3] = b
			indices[k + 4] = d
			indices[k + 5] = c
			k += 6

	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = verts
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_INDEX] = indices
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh

# {
#   "責務": { "make_box": "直方体（BoxMesh）の表示ノードを作る" },
#   "処理": ["BoxMesh の大きさと色を設定する", "中心位置へ置く"],
#   "引数": {
#     "size": "直方体の大きさ（幅・高さ・奥行き）",
#     "center": "中心の位置",
#     "color": "表面の色"
#   },
#   "戻り値": { "node": "MeshInstance3D" },
#   "副作用": {}
# }
static func make_box(size: Vector3, center: Vector3, color: Color) -> MeshInstance3D:
	var mesh := BoxMesh.new()
	mesh.size = size
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.material_override = _make_material(color)
	instance.position = center
	return instance

# {
#   "責務": { "make_cylinder": "円柱（CylinderMesh）の表示ノードを作る" },
#   "処理": ["CylinderMesh の半径・高さを設定する", "中心位置へ置く"],
#   "引数": {
#     "top_radius": "上面の半径",
#     "bottom_radius": "下面の半径",
#     "height": "高さ",
#     "center": "中心の位置",
#     "color": "表面の色"
#   },
#   "戻り値": { "node": "MeshInstance3D" },
#   "副作用": {}
# }
static func make_cylinder(top_radius: float, bottom_radius: float, height: float, center: Vector3, color: Color) -> MeshInstance3D:
	var mesh := CylinderMesh.new()
	mesh.top_radius = top_radius
	mesh.bottom_radius = bottom_radius
	mesh.height = height
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.material_override = _make_material(color)
	instance.position = center
	return instance

# {
#   "責務": { "make_sphere": "球（SphereMesh）の表示ノードを作る。岩と木の葉に使う" },
#   "処理": ["SphereMesh の半径を設定する", "中心位置へ置く"],
#   "引数": {
#     "radius": "球の半径",
#     "center": "中心の位置",
#     "color": "表面の色"
#   },
#   "戻り値": { "node": "MeshInstance3D" },
#   "副作用": {}
# }
static func make_sphere(radius: float, center: Vector3, color: Color) -> MeshInstance3D:
	var mesh := SphereMesh.new()
	mesh.radius = radius
	mesh.height = radius * 2.0
	var instance := MeshInstance3D.new()
	instance.mesh = mesh
	instance.material_override = _make_material(color)
	instance.position = center
	return instance

# {
#   "責務": { "_make_material": "単色の標準マテリアルを作る" },
#   "処理": ["StandardMaterial3D を作り、色を設定する"],
#   "引数": { "color": "表面の色" },
#   "戻り値": { "material": "StandardMaterial3D" },
#   "副作用": {}
# }
static func _make_material(color: Color) -> StandardMaterial3D:
	var material := StandardMaterial3D.new()
	material.albedo_color = color
	return material
