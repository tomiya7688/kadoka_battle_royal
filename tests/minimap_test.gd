# {
#   "責務": { "MinimapTest": "ミニマップの島の枠（正方形）と座標変換の静的関数を検査する" },
#   "処理": ["Minimap の静的関数だけを検査する", "Godot の描画が無くても動く純粋計算だけを対象にする"],
#   "補足": ["島は中心（0,0）の正方形で、800m 四方なら半辺は 400m"]
# }
extends "res://tests/test_case.gd"

# ミニマップの静的関数を持つスクリプト
const Minimap := preload("res://scripts/ui/minimap.gd")

# {
#   "責務": { "test_island_outline_is_square_inside_view": "島の枠が正方形で、四隅がミニマップの描画範囲に収まることを検査する" },
#   "処理": [
#     "800m 四方（半辺 400m）の島を 200px の正方形に描く",
#     "四隅の画素座標が（1,1）から（199,199）の範囲に入ることを検査する（線幅 2.0 の半分の 1px を内側に縮めた値）",
#     "枠の点列が閉じていて、x と y の幅が等しい正方形になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": {},
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_island_outline_is_square_inside_view() -> void:
	var map_size := Vector2(200, 200)
	var points := Minimap.island_outline_px(400.0, map_size)
	check(points.size() == 5, "枠は4隅と閉じ点の5点")
	check(points[0].is_equal_approx(points[4]), "最初の点と最後の点は同じ位置")

	# 四隅が描画範囲（0 から 200 px）に入る
	var inside := true
	for i in range(4):
		var p: Vector2 = points[i]
		if p.x < 0.0 or p.x > map_size.x or p.y < 0.0 or p.y > map_size.y:
			inside = false
	check(inside, "島の四隅がミニマップの描画範囲に入る")

	# 島の四隅は描画範囲の四隅から線幅の半分（1px）内側に寄る（半辺 400m を 200px に収めた後に縮める）
	check(points[0].is_equal_approx(Vector2(1, 1)), "左上の隅は（1,1）")
	check(points[2].is_equal_approx(Vector2(199, 199)), "右下の隅は（199,199）")

	# 正方形であること（幅と高さが等しく、隣り合う隅が直交する）
	var width := points[1].x - points[0].x
	var height := points[3].y - points[0].y
	check(absf(width - height) < 0.001 and width > 0.0, "幅と高さが等しい正方形")
	check(absf(points[1].y - points[0].y) < 0.001, "上辺は水平")
	check(absf(points[3].x - points[0].x) < 0.001, "左辺は垂直")

# {
#   "責務": { "test_heading_up_rotation": "自分の向きが画面の上に来る回転が、前方を上・右を右へ送ることを検査する" },
#   "処理": [
#     "yaw 0 では恒等（前方 (0,-1) は上のまま）",
#     "yaw PI/2 では前方 (-1,0) が上（(0,-1)）へ、右 (0,-1) が右（(1,0)）へ移ることを検査する",
#     "任意の yaw で前方 (-sin yaw, -cos yaw) が常に上へ移ることを検査する（hit_relative_angle と同じ前方）"
#   ],
#   "引数": {},
#   "戻り値": {},
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_heading_up_rotation() -> void:
	var up := Vector2(0, -1)
	check(Minimap.heading_rotate(Vector2(0, -1), 0.0).is_equal_approx(up), "yaw 0 は恒等（前方は上）")
	check(Minimap.heading_rotate(Vector2(-1, 0), PI / 2.0).is_equal_approx(up), "yaw PI/2 で前方 (-1,0) は上")
	check(Minimap.heading_rotate(Vector2(0, -1), PI / 2.0).is_equal_approx(Vector2(1, 0)), "yaw PI/2 で右 (0,-1) は右")
	var all_up := true
	for i in range(8):
		var yaw := TAU * float(i) / 8.0 + 0.3
		var fwd := Vector2(-sin(yaw), -cos(yaw))
		if not Minimap.heading_rotate(fwd, yaw).is_equal_approx(up):
			all_up = false
	check(all_up, "任意の yaw で前方は上へ移る")

# {
#   "責務": { "test_self_forward_is_up_on_map": "自分の前方にある点が、ミニマップで自分の位置より上に出ることを検査する" },
#   "処理": [
#     "自分を (0,0) から前方 100m に置き、yaw を PI/2 にする（前方は -x）",
#     "自分の前方の点 (-300, 0) が、自分の画素位置より上（y が小さい）に描かれることを検査する",
#     "ミニマップ上の自分の位置は、島の中心からの距離（100m 分）を保つことを検査する"
#   ],
#   "引数": {},
#   "戻り値": {},
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_self_forward_is_up_on_map() -> void:
	var map_size := Vector2(200, 200)
	var yaw := PI / 2.0
	var self_px := Minimap.world_to_minimap_heading(Vector2(-100, 0), 400.0, map_size, yaw)
	var ahead_px := Minimap.world_to_minimap_heading(Vector2(-300, 0), 400.0, map_size, yaw)
	check(ahead_px.y < self_px.y, "自分の前方の点は画面で自分より上に出る")
	check(absf(ahead_px.x - self_px.x) < 0.001, "前方の点は自分と同じ縦の線上にある")
	var center_px := Minimap.world_to_minimap_heading(Vector2.ZERO, 400.0, map_size, yaw)
	check(center_px.is_equal_approx(Vector2(100, 100)), "島の中心は回しても画面の中心のまま")
	check(absf(self_px.distance_to(center_px) - 25.0) < 0.001, "自分の位置は中心から 100m 分（25px）を保つ")
