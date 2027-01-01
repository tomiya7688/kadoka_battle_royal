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
# 環状道路の道路の帯の色（アスファルト）
const ROAD_COLOR := Color(0.25, 0.25, 0.27)
# 環状道路の車の色
const CAR_COLOR := Color(0.55, 0.2, 0.2)
# 環状道路の武器の置き場所を示す印の色
const WEAPON_MARKER_COLOR := Color(1.0, 0.8, 0.2)
# 地形の種類の番号: 島（br_gdext の map_kind_from_code の 0 と揃える）
const KIND_ISLAND := 0
# 道路の帯を円に沿って分ける数（表示だけの分割数）
const RING_SEGMENTS := 96
# 道路の帯を地面より持ち上げる量（m）。地面と重なって消えないための表示上の値（未決の地面の高さとは別）
const ROAD_LIFT := 0.1
# 武器の置き場所の印の半径（m）。表示だけの大きさ
const WEAPON_MARKER_RADIUS := 0.5

# 表示用の子ノード（地形・建物・木・岩）をまとめる親ノード
var _content: Node3D = null
# 最後に読み込んだ環状道路の配置（BrMap.ring_layout の辞書）。島では空
var _ring: Dictionary = {}

# {
#   "責務": { "get_ring": "最後に読み込んだ環状道路の配置を返す（ミニマップに渡すため）" },
#   "処理": ["_ring をそのまま返す"],
#   "引数": {},
#   "戻り値": { "ring": "BrMap.ring_layout の辞書。島・未読込みの時は空の辞書" },
#   "副作用": {}
# }
func get_ring() -> Dictionary:
	# 環状道路の配置
	return _ring

# {
#   "責務": { "load_map": "指定シードと地形の種類の BrMap を読み込み、地形と配置物を作り直す" },
#   "処理": [
#     "既存の表示を消す",
#     "BrMap からデータを取り出す（取得できなければ何もしない）",
#     "地形・建物・木・岩を作る",
#     "環状道路なら道路の帯・車・武器の印を作る（島では何もしない）",
#     "環状道路の配置を _ring に保持する（get_ring で取り出す）"
#   ],
#   "引数": {
#     "map_seed": "マップのシード（クライアントとサーバーで同じ値）",
#     "kind_code": "地形の種類の番号（0 は島、1 は環状道路）。省略時は島"
#   },
#   "戻り値": [],
#   "副作用": { "シーン": "子ノードを作り直す", "_ring": "環状道路の配置を保持する（島・未読込みは空）" }
# }
func load_map(map_seed: int, kind_code: int = KIND_ISLAND) -> void:
	# 前回の表示を消す
	if _content != null:
		_content.queue_free()
	_content = Node3D.new()
	add_child(_content)
	_ring = {}

	# BrMap からデータを取る（未実装なら空）
	var data := _fetch_map_data(map_seed, kind_code)
	if data.is_empty():
		return
	# 環状道路の配置を保持する（島では空のまま）
	_ring = data["ring"]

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

	# 環状道路（島では ring が空なので何もしない）
	var ring: Dictionary = data["ring"]
	if not ring.is_empty():
		_add_ring_content(ring, data)

# {
#   "責務": { "_add_ring_content": "環状道路の道路の帯・車・武器の印を子ノードとして作る" },
#   "処理": [
#     "道路の帯を地面の高さに沿った ArrayMesh で作る（build_road_band_mesh）",
#     "車を、基部の高さから車の高さの円柱として置く",
#     "武器の置き場所に小さな球の印を置く"
#   ],
#   "引数": {
#     "ring": "BrMap.ring_layout の辞書（radius・road_width・car_radius・car_height・cars・weapon_spots）",
#     "data": "_fetch_map_data の辞書（heights・width・depth を使う）"
#   },
#   "戻り値": [],
#   "副作用": { "シーン": "_content に子ノードを足す" },
#   "補足": ["車と武器の位置は br_core と同じ中心原点の座標（建物と同じ）"]
# }
func _add_ring_content(ring: Dictionary, data: Dictionary) -> void:
	var band := build_road_band_mesh(data["heights"], data["width"], data["depth"], CELL_SIZE, ring["radius"], ring["road_width"], RING_SEGMENTS, ROAD_LIFT)
	if band != null:
		var band_instance := MeshInstance3D.new()
		band_instance.mesh = band
		# 帯の巻き順に依らず両面を描く
		var road_material := _make_material(ROAD_COLOR)
		road_material.cull_mode = BaseMaterial3D.CULL_DISABLED
		band_instance.material_override = road_material
		_content.add_child(band_instance)

	var car_radius: float = ring["car_radius"]
	var car_height: float = ring["car_height"]
	for car in ring["cars"]:
		var base: Vector3 = car
		_content.add_child(make_cylinder(car_radius, car_radius, car_height, base + Vector3(0, car_height * 0.5, 0), CAR_COLOR))

	for spot in ring["weapon_spots"]:
		var base: Vector3 = spot
		_content.add_child(make_sphere(WEAPON_MARKER_RADIUS, base + Vector3(0, WEAPON_MARKER_RADIUS, 0), WEAPON_MARKER_COLOR))

# {
#   "責務": { "_fetch_map_data": "BrMap を生成し、表示に必要なデータを辞書にまとめる（BrMap 呼び出しはここだけ）" },
#   "処理": [
#     "ClassDB で BrMap を作る。無ければ空の辞書を返す",
#     "generate(seed, kind) を呼ぶ",
#     "高さ格子・格子の幅と奥行き・建物・木・岩・環状道路の一覧を辞書に詰める"
#   ],
#   "引数": {
#     "map_seed": "マップのシード",
#     "kind_code": "地形の種類の番号（0 は島、1 は環状道路）"
#   },
#   "戻り値": {
#     "data": "heights（PackedFloat32Array）、width・depth（int）、buildings・trees・rocks（Array）、ring（Dictionary。島では空）。BrMap が無いときは空の辞書"
#   },
#   "副作用": { "警告": "BrMap が無いときは push_warning を出す" }
# }
func _fetch_map_data(map_seed: int, kind_code: int) -> Dictionary:
	# BrMap は GDExtension のクラス。未登録なら null になる
	var map = ClassDB.instantiate("BrMap")
	if map == null:
		push_warning("BrMap が未登録のため地形を作りません（W3-3 の後に接続）")
		return {}

	# 生成と各データの取得（仮の呼び出し名。接続時に br_gdext の実名へ合わせる）
	map.call("generate", map_seed, kind_code)
	return {
		"heights": map.call("height_grid"),
		"width": map.call("grid_width"),
		"depth": map.call("grid_depth"),
		"buildings": map.call("buildings"),
		"trees": map.call("trees"),
		"rocks": map.call("rocks"),
		"ring": map.call("ring_layout"),
	}

# {
#   "責務": { "sample_height": "高さ格子から (x, z) の地面の高さを双線形補間で求める（中心原点の格子・純粋計算）" },
#   "処理": [
#     "格子の範囲を、原点を中心にした -(幅-1)×cell/2 から +(幅-1)×cell/2 とし、(x, z) の格子上の位置を求める",
#     "範囲の外は端の値に丸める",
#     "周りの4点を x・z の順に線形に混ぜる"
#   ],
#   "引数": {
#     "heights": "高さ格子（行優先、行が z）",
#     "width": "x 方向の頂点数",
#     "depth": "z 方向の頂点数",
#     "cell": "格子1マスの一辺（m）",
#     "x": "x 座標（m）",
#     "z": "z 座標（m）"
#   },
#   "戻り値": { "height": "地面の高さ（m）。格子が不正なら 0" },
#   "副作用": {},
#   "補足": ["高さ格子は map.rs と同じく原点を中心に並ぶ（GRID_N 格子の -ISLAND_HALF 起点と同じ）"]
# }
static func sample_height(heights: PackedFloat32Array, width: int, depth: int, cell: float, x: float, z: float) -> float:
	# 格子が作れない時は 0 を返す
	if width < 2 or depth < 2 or heights.size() != grid_vertex_count(width, depth):
		return 0.0
	# 格子上の位置（0 から幅-1 まで）。範囲の外は端に丸める
	var half_x := (width - 1) * cell * 0.5
	var half_z := (depth - 1) * cell * 0.5
	var fx := clampf((x + half_x) / cell, 0.0, float(width - 1))
	var fz := clampf((z + half_z) / cell, 0.0, float(depth - 1))
	# 左上の格子点と、その右・下の点を使う（右端・下端では1つ手前のマス）
	var x0 := mini(int(floor(fx)), width - 2)
	var z0 := mini(int(floor(fz)), depth - 2)
	var tx := fx - float(x0)
	var tz := fz - float(z0)
	var top := lerpf(heights[z0 * width + x0], heights[z0 * width + x0 + 1], tx)
	var bottom := lerpf(heights[(z0 + 1) * width + x0], heights[(z0 + 1) * width + x0 + 1], tx)
	return lerpf(top, bottom, tz)

# {
#   "責務": { "build_road_band_mesh": "環状道路の道路の帯を、地面の高さに沿った ArrayMesh として作る（純粋計算）" },
#   "処理": [
#     "内側の半径（radius - road_width / 2）と外側の半径（radius + road_width / 2）の点を、角度を segments 等分して並べる",
#     "各点の高さを sample_height で求め、lift だけ持ち上げる",
#     "隣り合う内側・外側の4点を2枚の三角形にして帯にする（両面を描く）"
#   ],
#   "引数": {
#     "heights": "高さ格子",
#     "width": "x 方向の頂点数",
#     "depth": "z 方向の頂点数",
#     "cell": "格子1マスの一辺（m）",
#     "radius": "中心線の半径（m）",
#     "road_width": "道路の幅（m）",
#     "segments": "円の分割数（3 以上）",
#     "lift": "地面からの持ち上げ量（m）"
#   },
#   "戻り値": { "mesh": "道路の帯の ArrayMesh。引数が不正なら null" },
#   "副作用": {},
#   "補足": ["道路の幅と半径は BrMap.ring_layout の値を使い、数値を決め打ちしない"]
# }
static func build_road_band_mesh(heights: PackedFloat32Array, width: int, depth: int, cell: float, radius: float, road_width: float, segments: int, lift: float) -> ArrayMesh:
	# 分割数・道路の幅・内側の半径が不正なら作らない
	var inner := radius - road_width * 0.5
	if segments < 3 or road_width <= 0.0 or inner <= 0.0:
		return null

	var verts := PackedVector3Array()
	var normals := PackedVector3Array()
	for i in range(segments + 1):
		var angle := TAU * float(i) / float(segments)
		var dir := Vector2(cos(angle), sin(angle))
		# 内側と外側の点（同じ角度で2つ並べる）
		for r in [inner, radius + road_width * 0.5]:
			var p: Vector2 = dir * r
			var h := sample_height(heights, width, depth, cell, p.x, p.y) + lift
			verts.append(Vector3(p.x, h, p.y))
			normals.append(Vector3.UP)

	# 隣り合う角度の4点を2枚の三角形にする（両面を描くため、巻き順は問わない）
	var indices := PackedInt32Array()
	for i in range(segments):
		var a := i * 2
		var b := a + 1
		var c := a + 2
		var d := a + 3
		indices.append_array([a, b, c, b, d, c])

	var arrays := []
	arrays.resize(Mesh.ARRAY_MAX)
	arrays[Mesh.ARRAY_VERTEX] = verts
	arrays[Mesh.ARRAY_NORMAL] = normals
	arrays[Mesh.ARRAY_INDEX] = indices
	var mesh := ArrayMesh.new()
	mesh.add_surface_from_arrays(Mesh.PRIMITIVE_TRIANGLES, arrays)
	return mesh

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
