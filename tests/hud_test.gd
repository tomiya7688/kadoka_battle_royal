# {
#   "責務": { "HudTest": "HUD とミニマップの純粋計算と状態の取り込みを検査する" },
#   "処理": [
#     "ストームの秒数の整形を検査する",
#     "被弾方向から画面端の位置への変換を検査する",
#     "apply_state の取り込みと被弾マーカーの消滅を検査する",
#     "撃破表示の文字列・件数上限・消滅と、試合イベントの振り分けを検査する",
#     "円の点列とワールド座標の変換を検査する"
#   ],
#   "補足": ["描画そのものは検査しない。シーンツリーに入れずに生成して検査する"]
# }
extends "res://tests/test_case.gd"

# 検査で使う HUD のスクリプト
const HUD_SCRIPT := preload("res://scripts/ui/hud.gd")
# 検査で使うミニマップのスクリプト
const MINIMAP_SCRIPT := preload("res://scripts/ui/minimap.gd")
# 被弾の相対角度を求める静的関数を検査するため、試合画面のスクリプト
const GAME_FLOW_SCRIPT := preload("res://scripts/game/game_flow.gd")

# {
#   "責務": { "_near": "2つの実数が誤差の範囲で等しいかを判定する" },
#   "処理": ["差の絶対値が 0.001 以下なら真を返す"],
#   "引数": { "a": "比較する値", "b": "比較する値" },
#   "戻り値": { "same": "誤差の範囲で等しいか" },
#   "副作用": {}
# }
func _near(a: float, b: float) -> bool:
	return absf(a - b) <= 0.001

# {
#   "責務": { "test_format_storm_seconds": "ストームの残り秒が m:ss の文字列になることを検査する" },
#   "処理": [
#     "65.2 秒は 1:06 になることを検査する",
#     "0 秒と負の値は 0:00 になることを検査する",
#     "9 秒は 0:09 になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_format_storm_seconds() -> void:
	# 切り上げと 0 埋めを検査する
	check(HUD_SCRIPT.format_storm_seconds(65.2) == "1:06", "65.2秒は 1:06")
	check(HUD_SCRIPT.format_storm_seconds(0.0) == "0:00", "0秒は 0:00")
	check(HUD_SCRIPT.format_storm_seconds(-3.0) == "0:00", "負の値は 0:00")
	check(HUD_SCRIPT.format_storm_seconds(9.0) == "0:09", "9秒は 0:09")

# {
#   "責務": { "test_edge_position": "被弾方向の角度から画面端の位置が正しく求まることを検査する" },
#   "処理": [
#     "前方（角度 0）は画面の上端の中央になることを検査する",
#     "右（角度 PI/2）は画面の右端の中央になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_edge_position() -> void:
	var screen := Vector2(800, 600)
	# 前方は上端の中央（余白 50）
	var up: Vector2 = HUD_SCRIPT.edge_position(0.0, screen, 50.0)
	check(_near(up.x, 400.0) and _near(up.y, 50.0), "前方は上端の中央")
	# 右は右端の中央
	var right: Vector2 = HUD_SCRIPT.edge_position(PI * 0.5, screen, 50.0)
	check(_near(right.x, 750.0) and _near(right.y, 300.0), "右は右端の中央")

# {
#   "責務": { "test_apply_state": "辞書の値が HUD のフィールドに入り、無いキーは保たれることを検査する" },
#   "処理": [
#     "辞書の値を取り込むことを検査する",
#     "辞書に無いキーは前の値のままであることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_apply_state() -> void:
	var hud = HUD_SCRIPT.new()
	hud.apply_state({"hp": 73, "max_hp": 100, "armor": 40, "ammo_mag": 12, "ammo_reserve": 60, "weapon_name": "assault_rifle", "alive_count": 17, "storm_stage": 2, "storm_next_sec": 42.5})
	check(hud.hp == 73 and hud.max_hp == 100, "HP を取り込む")
	check(hud.armor == 40, "防具を取り込む")
	check(hud.ammo_mag == 12 and hud.ammo_reserve == 60, "弾（弾倉/予備）を取り込む")
	check(hud.weapon_name == "assault_rifle", "武器名を取り込む")
	check(hud.alive_count == 17, "生存者数を取り込む")
	check(hud.storm_stage == 2 and _near(hud.storm_next_sec, 42.5), "ストームを取り込む")
	# 無いキーは前の値を保つ
	hud.apply_state({"hp": 50})
	check(hud.hp == 50 and hud.armor == 40, "無いキーは前の値を保つ")
	hud.free()

# {
#   "責務": { "test_hit_marker_expires": "被弾マーカーが表示秒数を過ぎると消えることを検査する" },
#   "処理": [
#     "マーカーを1件追加する",
#     "表示秒数より短い時間では残ることを検査する",
#     "表示秒数を超えると消えることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_hit_marker_expires() -> void:
	var hud = HUD_SCRIPT.new()
	hud.show_hit_from(0.5)
	check(hud._hits.size() == 1, "マーカーが1件追加される")
	hud._process(0.4)
	check(hud._hits.size() == 1, "表示秒数内は残る")
	hud._process(1.0)
	check(hud._hits.is_empty(), "表示秒数を過ぎたら消える")
	hud.free()

# {
#   "責務": { "test_hit_marker_state": "被弾マーカーが方向付きと方向なしの両方で追加され、表示秒数を過ぎると消えることを検査する" },
#   "処理": [
#     "方向付きの被弾で角度が入ったマーカーが1件増えることを検査する",
#     "方向なしの被弾で角度が NAN のマーカーが1件増えることを検査する",
#     "表示秒数の途中では残り、過ぎると両方とも消えることを検査する",
#     "自分の yaw と dir（射手から被弾者へ向かう向き）から視点基準の角度（yaw - dir）を求める計算を検査する（dir が無い時と yaw が無い時は NAN）",
#     "Godot の Basis から求めた画面の前・右との内積と、同じ角度になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_hit_marker_state() -> void:
	var hud = HUD_SCRIPT.new()
	hud.show_hit_from(0.5)
	hud.show_hit_center()
	check(hud._hits.size() == 2, "方向付きと方向なしの2件が追加される")
	check(_near(float(hud._hits[0]["angle"]), 0.5), "方向付きの角度が入る")
	check(is_nan(float(hud._hits[1]["angle"])), "方向なしの角度は NAN になる")
	hud._process(0.5)
	check(hud._hits.size() == 2, "表示秒数の途中では残る")
	hud._process(0.5)
	check(hud._hits.is_empty(), "表示秒数を過ぎると両方とも消える")
	hud.free()
	# 視点基準の角度は 自分の yaw - aim（aim = dir × 2π/256）。yaw 0 の画面の前方は -z、右は +x。
	# dir 192（射手から自分へ -x）の射手は +x 側なので右。yaw PI/2（前方は -x）なら真後ろ
	check(_near(GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 192}, 0.0), PI / 2.0), "dir 192 は右（PI/2）")
	var back: float = GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 192}, PI / 2.0)
	check(_near(absf(back), PI), "yaw PI/2 で dir 192 は真後ろ（±PI）")
	# dir 0（+z）の射手は -z 側で前方
	check(_near(GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 0}, 0.0), 0.0), "dir 0 は前方（0）")
	# dir 64（+x）の射手は -x 側で左
	check(_near(GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 64}, 0.0), -PI / 2.0), "dir 64 は左（-PI/2）")
	# 検算: yaw PI/2 で dir 64 は前方（0）
	check(_near(GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 64}, PI / 2.0), 0.0), "yaw PI/2 で dir 64 は前方（0）")
	# Godot の回転から求めた画面の前・右と突き合わせる
	for yaw in [-2.5, -0.7, 0.0, 1.1, 2.9]:
		for dir in [0, 17, 64, 150, 192, 255]:
			var view := Basis(Vector3.UP, yaw)
			var aim := float(dir) * TAU / 256.0
			var to_shooter := -Vector3(sin(aim), 0.0, cos(aim))
			var expected := atan2(to_shooter.dot(view.x), to_shooter.dot(-view.z))
			var actual: float = GAME_FLOW_SCRIPT.hit_relative_angle({"dir": dir}, yaw)
			check(absf(angle_difference(expected, actual)) <= 0.001, "視点の基底と一致する（yaw %s・dir %d）" % [yaw, dir])
	check(is_nan(GAME_FLOW_SCRIPT.hit_relative_angle({"type": "hit"}, 0.0)), "dir が無ければ NAN")
	check(is_nan(GAME_FLOW_SCRIPT.hit_relative_angle({"dir": 64}, NAN)), "自分の yaw が無ければ NAN")

# {
#   "責務": { "test_kill_feed_text":"撃破の表示文字列が撃破者の有無と順位に応じて組み立てられることを検査する" },
#   "処理": [
#     "撃破者がいる時は「P撃破者 → P被撃破者 撃破」になることを検査する",
#     "外部要因（撃破者 -1 または 255）の時は脱落の文型になることを検査する",
#     "順位が分かる時は末尾に順位が付くことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_kill_feed_text() -> void:
	check(HUD_SCRIPT.kill_feed_text(3, 1, -1) == "P1 → P3 撃破", "撃破者がいる時の文字列")
	check(HUD_SCRIPT.kill_feed_text(3, -1, -1) == "P3 脱落（外部要因）", "外部要因の時の文字列")
	check(HUD_SCRIPT.kill_feed_text(3, 255, -1) == "P3 脱落（外部要因）", "撃破者なし（255）の時も外部要因の文字列")
	check(HUD_SCRIPT.kill_feed_text(3, 1, 4) == "P1 → P3 撃破  4位", "順位が付く時の文字列")

# {
#   "責務": { "test_kill_feed_limit_and_expiry": "撃破表示が上限件数に収まり、表示秒数を過ぎると消えることを検査する" },
#   "処理": [
#     "4件追加すると上限の3件に収まり、古いものから消えることを検査する",
#     "表示秒数の途中では残り、過ぎると消えることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_kill_feed_limit_and_expiry() -> void:
	var hud = HUD_SCRIPT.new()
	for victim in [2, 3, 4, 5]:
		hud.show_kill(victim, 1, -1)
	check(hud._feed.size() == HUD_SCRIPT.KILL_FEED_MAX, "撃破表示は上限件数に収まる")
	check(hud._feed[0]["text"] == "P1 → P3 撃破", "古い表示から消える")
	hud._process(3.0)
	check(hud._feed.size() == HUD_SCRIPT.KILL_FEED_MAX, "表示秒数の途中では残る")
	hud._process(1.5)
	check(hud._feed.is_empty(), "表示秒数を過ぎると消える")
	hud.free()

# {
#   "責務": { "test_apply_event": "試合イベントの辞書が撃破表示と被弾判定に正しく振り分けられることを検査する" },
#   "処理": [
#     "eliminated は撃破表示を1件追加し、被弾にはならないことを検査する",
#     "自分への hit は真を返し、他人への hit は偽を返すことを検査する",
#     "picked は表示を増やさず偽を返すことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_apply_event() -> void:
	var hud = HUD_SCRIPT.new()
	check(not hud.apply_event({"type": "eliminated", "victim": 3, "killer": 1}, 1), "撃破は被弾ではない")
	check(hud._feed.size() == 1 and hud._feed[0]["text"] == "P1 → P3 撃破", "撃破の表示が1件出る")
	check(hud.apply_event({"type": "hit", "shooter": 2, "target": 1, "damage": 10.0}, 1), "自分への被弾は真")
	check(not hud.apply_event({"type": "hit", "shooter": 1, "target": 5, "damage": 10.0}, 1), "他人への被弾は偽")
	check(not hud.apply_event({"type": "picked", "player": 1, "item_id": "pistol", "pickup_id": 7}, 1), "拾得は偽")
	check(hud._feed.size() == 1, "拾得では表示が増えない")
	hud.free()

# {
#   "責務": { "test_circle_points": "円の点列が中心と半径を満たすことを検査する" },
#   "処理": [
#     "分割数の数だけ点が出ることを検査する",
#     "全ての点が中心から半径の距離にあることを検査する",
#     "分割数が小さい時は 3 点に補正されることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_circle_points() -> void:
	var center := Vector2(10, -5)
	var pts: PackedVector2Array = MINIMAP_SCRIPT.circle_points(center, 100.0, 64)
	check(pts.size() == 64, "分割数の点が出る")
	var all_on_circle := true
	for p in pts:
		if not _near(p.distance_to(center), 100.0):
			all_on_circle = false
	check(all_on_circle, "全ての点が半径の上にある")
	check(MINIMAP_SCRIPT.circle_points(center, 1.0, 1).size() == 3, "分割数が小さい時は 3 点")

# {
#   "責務": { "test_world_to_minimap": "ワールド座標がミニマップの画素座標に正しく変換されることを検査する" },
#   "処理": [
#     "原点が画面の中心になることを検査する",
#     "島の半径の位置が画面の端になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_world_to_minimap() -> void:
	var map := Vector2(200, 200)
	var origin: Vector2 = MINIMAP_SCRIPT.world_to_minimap(Vector2.ZERO, 400.0, map)
	check(_near(origin.x, 100.0) and _near(origin.y, 100.0), "原点は中心")
	var edge: Vector2 = MINIMAP_SCRIPT.world_to_minimap(Vector2(400, 0), 400.0, map)
	check(_near(edge.x, 200.0) and _near(edge.y, 100.0), "島の半径の位置は右端")
