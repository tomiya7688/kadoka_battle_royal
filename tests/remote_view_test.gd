# {
#   "責務": { "RemoteViewTest": "他プレイヤーの補間（描画時刻・向きの最短角・前後補間・外挿の上限）を検査する" },
#   "処理": ["static 関数を直接呼び、期待値と比べる"]
# }
extends "res://tests/test_case.gd"

# 検査対象のスクリプト（class_name を使わず、res:// パスで読む）
const RemoteView := preload("res://scripts/game/remote_view.gd")

# {
#   "責務": { "_sample_at": "テスト用に、時刻と位置と向きの1枚を作る" },
#   "処理": ["辞書にまとめて返す"],
#   "引数": {
#     "t": "受信時刻（秒）",
#     "pos": "位置（m）",
#     "yaw": "向き（度）"
#   },
#   "戻り値": { "sample": "{ t, pos, yaw } の辞書" },
#   "副作用": {}
# }
static func _sample_at(t: float, pos: Vector3, yaw: float) -> Dictionary:
	return {"t": t, "pos": pos, "yaw": yaw}

# {
#   "責務": { "test_render_time": "描画時刻が受信最新から補間遅延の分だけ遅れることを検査する" },
#   "処理": ["遅延 0.1 秒で 1.0 秒から 0.9 秒になることを確かめる", "遅延 0 なら変わらないことを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_render_time() -> void:
	check(is_equal_approx(RemoteView.render_time(1.0, 0.1), 0.9), "描画時刻は受信最新の 100ms 前")
	check(is_equal_approx(RemoteView.render_time(1.0, 0.0), 1.0), "遅延 0 なら受信最新のまま")

# {
#   "責務": { "test_lerp_yaw_shortest": "向きの補間が最短角で行われることを検査する" },
#   "処理": [
#     "0 から 90 度への中間は 45 度",
#     "350 から 10 度への中間は 0 度（360 度の境目をまたぐ）",
#     "10 から -10 度への中間は 0 度"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_lerp_yaw_shortest() -> void:
	check(is_equal_approx(RemoteView.lerp_yaw(0.0, 90.0, 0.5), 45.0), "0 から 90 度の中間は 45 度")
	check(is_equal_approx(RemoteView.lerp_yaw(350.0, 10.0, 0.5), 360.0), "350 から 10 度の中間は 360 度（同じ向き）")
	check(is_equal_approx(RemoteView.lerp_yaw(10.0, -10.0, 0.5), 0.0), "10 から -10 度の中間は 0 度")

# {
#   "責務": { "test_sample_empty": "溜めていない時は無効を返すことを検査する" },
#   "処理": ["空の配列で valid が偽になることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_empty() -> void:
	var result := RemoteView.sample([], 1.0)
	check(result["valid"] == false, "空の配列は無効")

# {
#   "責務": { "test_sample_between": "前後2枚の間で位置と向きが線形補間されることを検査する" },
#   "処理": [
#     "時刻 0 の (0,0,0) と時刻 1 の (2,0,4) の中間（0.5秒）は (1,0,2)",
#     "向きは 0 度と 90 度の中間で 45 度"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_between() -> void:
	var buffer := [
		_sample_at(0.0, Vector3(0, 0, 0), 0.0),
		_sample_at(1.0, Vector3(2, 0, 4), 90.0),
	]
	var result := RemoteView.sample(buffer, 0.5)
	check(result["valid"] == true, "前後があれば有効")
	check((result["pos"] as Vector3).is_equal_approx(Vector3(1, 0, 2)), "位置は中間")
	check(is_equal_approx(result["yaw"], 45.0), "向きは中間の 45 度")

# {
#   "責務": { "test_sample_before_first": "描画時刻が最初より前なら最初の値をそのまま使うことを検査する" },
#   "処理": ["最初より前の時刻で最初の位置が返ることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_before_first() -> void:
	var buffer := [
		_sample_at(1.0, Vector3(5, 0, 0), 30.0),
		_sample_at(2.0, Vector3(6, 0, 0), 30.0),
	]
	var result := RemoteView.sample(buffer, 0.0)
	check((result["pos"] as Vector3).is_equal_approx(Vector3(5, 0, 0)), "最初より前は最初の位置")

# {
#   "責務": { "test_sample_extrapolate_limit": "最後より後は速度で外挿し、250ms で止まることを検査する" },
#   "処理": [
#     "1秒あたり 2m で x 方向に進む2枚から、0.1秒後は x が 0.2m 先",
#     "1秒後でも外挿は 0.25 秒分（x が 0.5m 先）で止まる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_extrapolate_limit() -> void:
	var buffer := [
		_sample_at(0.0, Vector3(0, 0, 0), 0.0),
		_sample_at(1.0, Vector3(2, 0, 0), 0.0),
	]
	var near := RemoteView.sample(buffer, 1.1)
	check((near["pos"] as Vector3).is_equal_approx(Vector3(2.2, 0, 0)), "0.1 秒後は速度分だけ先")
	var far := RemoteView.sample(buffer, 2.0)
	check((far["pos"] as Vector3).is_equal_approx(Vector3(2.5, 0, 0)), "外挿は 250ms で止まる")

# {
#   "責務": { "test_sample_single": "1枚だけの時は速度0で、そのまま位置を返すことを検査する" },
#   "処理": ["1枚のとき、後の時刻でも同じ位置になることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_sample_single() -> void:
	var buffer := [_sample_at(1.0, Vector3(3, 0, 1), 10.0)]
	var result := RemoteView.sample(buffer, 1.2)
	check(result["valid"] == true, "1枚でも有効")
	check((result["pos"] as Vector3).is_equal_approx(Vector3(3, 0, 1)), "速度0なので同じ位置")
