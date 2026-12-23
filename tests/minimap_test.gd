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
