# {
#   "責務": { "Minimap": "島の枠、現在のストームの円と次の円、自分の位置と向きをミニマップに描く" },
#   "処理": [
#     "apply_state で受け取った辞書から円の中心・半径と自分の位置・向きを更新する",
#     "_draw で円を折れ線として描き、自分の位置に向きの線を描く",
#     "ワールド座標（x, z）をミニマップの画素座標へ変換する"
#   ],
#   "フィールド": {
#     "island_radius": "島の半辺（m）。島は中心（0,0）の正方形で、一辺は 2 × island_radius（800m 四方なら 400）",
#     "storm_center": "現在の安全地帯の中心（x, z の m）",
#     "storm_radius": "現在の安全地帯の半径（m）",
#     "next_center": "次の安全地帯の中心（x, z の m）",
#     "next_radius": "次の安全地帯の半径（m）",
#     "self_pos": "自分の位置（x, z の m）",
#     "self_yaw": "自分の向き（ラジアン・0 は前方）"
#   },
#   "補足": [
#     "描画は _draw だけで行い、ゲームの状態は変更しない",
#     "円の点列と座標変換は static 関数にしてテストできるようにする"
#   ]
# }
extends Control

# 円を折れ線にする時の分割数
const SEGMENTS := 64
# 自分の位置を示す点の半径（px）
const SELF_DOT_RADIUS := 4.0
# 島の枠線の線幅（px）
const ISLAND_OUTLINE_WIDTH := 2.0
# 環状道路の武器の置き場所を示す点の半径（px）
const WEAPON_DOT_RADIUS := 2.0
# 環状道路の道路の帯の色
const ROAD_BAND_COLOR := Color(0.5, 0.5, 0.5, 0.6)
# 環状道路の車の色
const CAR_DOT_COLOR := Color(0.9, 0.4, 0.4)
# 環状道路の武器の置き場所の色
const WEAPON_DOT_COLOR := Color(1.0, 0.8, 0.2)

# 島の枠の半辺（m）
var island_radius := 400.0
# 現在の安全地帯の中心（x, z の m）
var storm_center := Vector2.ZERO
# 現在の安全地帯の半径（m）
var storm_radius := 400.0
# 次の安全地帯の中心（x, z の m）
var next_center := Vector2.ZERO
# 次の安全地帯の半径（m）
var next_radius := 400.0
# 自分の位置（x, z の m）
var self_pos := Vector2.ZERO
# 自分の向き（ラジアン・0 は前方）
var self_yaw := 0.0
# 環状道路の中心線の半径（m）。0 なら環状道路が無い（島）
var ring_radius := 0.0
# 環状道路の道路の幅（m）
var ring_road_width := 0.0
# 環状道路の車の半径（m）
var ring_car_radius := 0.0
# 環状道路の車の位置（x, z の m）
var ring_cars := PackedVector2Array()
# 環状道路の武器の置き場所（x, z の m）
var ring_weapons := PackedVector2Array()

# {
#   "責務": { "apply_state": "自分の状態と円の情報を辞書から更新する" },
#   "処理": [
#     "自分の位置（pos_x・pos_z）と向き（yaw）を読む",
#     "ストームの円（storm_center_x・storm_center_z・storm_radius）を読む",
#     "次の円（next_center_x・next_center_z・next_radius）と島の半辺（m・island_radius）を読む",
#     "画面に入っている時だけ再描画を予約する"
#   ],
#   "引数": { "state": "辞書。無いキーは現在値を保つ" },
#   "戻り値": [],
#   "副作用": { "表示値": "フィールドを更新し、再描画を予約する" }
# }
func apply_state(state: Dictionary) -> void:
	# 自分の位置と向き
	self_pos = Vector2(float(state.get("pos_x", self_pos.x)), float(state.get("pos_z", self_pos.y)))
	self_yaw = float(state.get("yaw", self_yaw))
	# 現在の安全地帯
	storm_center = Vector2(float(state.get("storm_center_x", storm_center.x)), float(state.get("storm_center_z", storm_center.y)))
	storm_radius = float(state.get("storm_radius", storm_radius))
	# 次の安全地帯
	next_center = Vector2(float(state.get("next_center_x", next_center.x)), float(state.get("next_center_z", next_center.y)))
	next_radius = float(state.get("next_radius", next_radius))
	# 島の枠
	island_radius = float(state.get("island_radius", island_radius))
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "set_ring": "BrMap.ring_layout の辞書から環状道路の道路の帯・車・武器の置き場所を保持する" },
#   "処理": [
#     "辞書が空なら環状道路を消す（島の試合）",
#     "半径・道路の幅・車の半径を読む",
#     "車と武器の位置の (x, z) を読み、再描画を予約する"
#   ],
#   "引数": { "ring": "BrMap.ring_layout の辞書（radius・road_width・car_radius・cars・weapon_spots）。空なら島" },
#   "戻り値": [],
#   "副作用": { "表示値": "環状道路の値を更新し、画面に入っていれば再描画を予約する" },
#   "補足": ["cars と weapon_spots は (x, y, z) の並びで、描画には x と z だけを使う"]
# }
func set_ring(ring: Dictionary) -> void:
	if ring.is_empty():
		ring_radius = 0.0
		ring_road_width = 0.0
		ring_car_radius = 0.0
		ring_cars = PackedVector2Array()
		ring_weapons = PackedVector2Array()
	else:
		ring_radius = float(ring["radius"])
		ring_road_width = float(ring["road_width"])
		ring_car_radius = float(ring["car_radius"])
		ring_cars = _to_xz(ring["cars"])
		ring_weapons = _to_xz(ring["weapon_spots"])
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "_to_xz": "(x, y, z) の 3D 点の並びから (x, z) の並びを作る（純粋計算）" },
#   "引数": { "points": "Vector3 の配列（PackedVector3Array）" },
#   "戻り値": { "xz": "各点の x と z を並べた PackedVector2Array" },
#   "副作用": {}
# }
static func _to_xz(points: PackedVector3Array) -> PackedVector2Array:
	var out := PackedVector2Array()
	for p in points:
		out.append(Vector2(p.x, p.z))
	return out

# {
#   "責務": { "circle_points": "中心と半径から、円周上の点の列を作る" },
#   "処理": [
#     "分割数を 3 以上に補正する",
#     "0 から 2PI まで等間隔の角度で円周上の点を求める"
#   ],
#   "引数": {
#     "center": "円の中心",
#     "radius": "円の半径",
#     "segments": "分割数（3 未満は 3 とする）"
#   },
#   "戻り値": { "points": "円周上の点の配列。最初の点と最後の点は同じ位置ではない（閉じた線は呼び出し側で作る）" },
#   "副作用": {},
#   "エラー": { "分割数が小さい": "3 に補正する" }
# }
static func circle_points(center: Vector2, radius: float, segments: int) -> PackedVector2Array:
	var points := PackedVector2Array()
	var n := maxi(3, segments)
	for i in range(n):
		var angle := TAU * float(i) / float(n)
		points.append(center + Vector2(cos(angle), sin(angle)) * radius)
	return points

# {
#   "責務": { "square_corners": "島の正方形の四隅を、ワールド座標（x, z の m）で求める" },
#   "処理": [
#     "半辺 half_side を使い、(-h,-h)・(h,-h)・(h,h)・(-h,h) の順に4点を作る"
#   ],
#   "引数": { "half_side": "島の中心から辺までの距離（m）。800m 四方なら 400" },
#   "戻り値": { "corners": "四隅の配列（4点・順に隣り合う頂点）" },
#   "副作用": {}
# }
static func square_corners(half_side: float) -> PackedVector2Array:
	var h := half_side
	return PackedVector2Array([
		Vector2(-h, -h),
		Vector2(h, -h),
		Vector2(h, h),
		Vector2(-h, h),
	])

# {
#   "責務": { "island_outline_px": "島の正方形の枠を、閉じた折れ線の画素座標として求める" },
#   "処理": [
#     "square_corners で四隅を求める",
#     "world_to_minimap で各隅を画素座標へ変換する",
#     "各隅を中心へ向けて線幅の半分（1px）だけ縮め、線が描画範囲の外へ切れないようにする",
#     "最初の点を末尾に足して閉じる"
#   ],
#   "引数": {
#     "half_side": "島の半辺（m）",
#     "map_size": "ミニマップの大きさ（px）"
#   },
#   "戻り値": { "points": "枠の画素座標の配列（5点。最初と最後は同じ位置）" },
#   "副作用": {},
#   "補足": {
#     "縮める量": "線幅 2.0 の半分の 1px。枠線は頂点を中心に線幅の半分ずつ外側へ広がるため、端の頂点のままだと描画範囲の外に 1px はみ出して切れる"
#   }
# }
static func island_outline_px(half_side: float, map_size: Vector2) -> PackedVector2Array:
	var points := PackedVector2Array()
	var half := map_size * 0.5
	# 島の正方形の px 半辺（短い方の辺に収まる値）
	var extent := minf(half.x, half.y)
	# 線幅の半分だけ内側へ縮める係数（頂点は中心から extent の位置にあるため）
	var shrink := (extent - ISLAND_OUTLINE_WIDTH * 0.5) / maxf(extent, 0.0001)
	for c in square_corners(half_side):
		var p := world_to_minimap(c, half_side, map_size)
		points.append(half + (p - half) * shrink)
	# 最初の点を末尾に足して閉じる
	points.append(points[0])
	return points

# {
#   "責務": { "world_to_minimap": "ワールド座標（x, z の m）をミニマップの画素座標へ変換する" },
#   "処理": [
#     "島の半辺（world_radius）が画面の短い方の辺に収まるように倍率を求める",
#     "原点を画面の中心に置き、倍率を掛けて平行移動する"
#   ],
#   "引数": {
#     "p": "ワールド座標（x = p.x、z = p.y）",
#     "world_radius": "島の半辺（m）。島は中心（0,0）の正方形で、一辺は 2 × world_radius",
#     "map_size": "ミニマップの大きさ（px）"
#   },
#   "戻り値": { "pos": "画素座標" },
#   "副作用": {},
#   "エラー": { "半径が 0 以下": "極小の値に置き換えて割り算を避ける" }
# }
static func world_to_minimap(p: Vector2, world_radius: float, map_size: Vector2) -> Vector2:
	var half := map_size * 0.5
	# 短い方の辺に島が収まる倍率
	var scale := minf(half.x, half.y) / maxf(world_radius, 0.0001)
	return half + p * scale

# {
#   "責務": { "_draw": "島の枠・ストームの円・次の円・自分の位置と向きを描く" },
#   "処理": [
#     "島の正方形の枠を灰色の折れ線で描く（island_outline_px の点列を使う）",
#     "現在の安全地帯を白、次の安全地帯を水色の折れ線で描く",
#     "自分の位置に点と向きの線を描く"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "描画": "Control の表示領域に描く" }
# }
func _draw() -> void:
	var map_size := size
	var half := map_size * 0.5
	var scale := minf(half.x, half.y) / maxf(island_radius, 0.0001)

	# 島の正方形の枠（閉じた折れ線）
	draw_polyline(island_outline_px(island_radius, map_size), Color(0.6, 0.6, 0.6, 0.8), ISLAND_OUTLINE_WIDTH)

	# 現在の安全地帯
	var storm_px := world_to_minimap(storm_center, island_radius, map_size)
	_draw_ring(storm_px, storm_radius * scale, Color.WHITE)

	# 次の安全地帯
	var next_px := world_to_minimap(next_center, island_radius, map_size)
	_draw_ring(next_px, next_radius * scale, Color(0.4, 0.8, 1.0))

	# 環状道路（島では半径 0 なので描かない）
	if ring_radius > 0.0:
		var center_px := world_to_minimap(Vector2.ZERO, island_radius, map_size)
		# 道路の帯は中心線の円を道路の幅で太くした線にする（幅も px に直す）
		draw_arc(center_px, ring_radius * scale, 0.0, TAU, SEGMENTS, ROAD_BAND_COLOR, ring_road_width * scale)
		for car in ring_cars:
			draw_circle(world_to_minimap(car, island_radius, map_size), ring_car_radius * scale, CAR_DOT_COLOR)
		for spot in ring_weapons:
			draw_circle(world_to_minimap(spot, island_radius, map_size), WEAPON_DOT_RADIUS, WEAPON_DOT_COLOR)

	# 自分の位置と向き
	var self_px := world_to_minimap(self_pos, island_radius, map_size)
	draw_circle(self_px, SELF_DOT_RADIUS, Color(1, 0.9, 0.2))
	var dir := Vector2(sin(self_yaw), -cos(self_yaw))
	draw_line(self_px, self_px + dir * SELF_DOT_RADIUS * 3.0, Color(1, 0.9, 0.2), 2.0)

# {
#   "責務": { "_draw_ring": "円周を閉じた折れ線として描く" },
#   "処理": ["円周上の点を求める", "最初の点を末尾に足して閉じた線を描く"],
#   "引数": {
#     "center": "画素座標の中心",
#     "radius": "画素の半径",
#     "color": "線の色"
#   },
#   "戻り値": [],
#   "副作用": { "描画": "線を1本描く" }
# }
func _draw_ring(center: Vector2, radius: float, color: Color) -> void:
	var points := circle_points(center, radius, SEGMENTS)
	# 最初の点を末尾に足して閉じる
	points.append(points[0])
	draw_polyline(points, color, 2.0)
