# {
#   "責務": { "OnlineMapTest": "オンラインで参加が受理された後に、map_info の値で GameFlow.set_map を start_match より先に1回呼ぶこと、空の時は呼ばないことを検査する" },
#   "処理": [
#     "main.gd のスクリプトから new して使う（_ready は呼ばない）",
#     "接続済み・参加済みの代役の source と、呼び出しを記録する代役の flow を使って _advance_join を呼ぶ",
#     "map_info の値の時は set_map が受け取った値で1回、start_match より前に呼ばれることを検査する",
#     "map_info が空の時は set_map を呼ばず、start_match は呼ばれることを検査する",
#     "参加が受理されていない時は set_map も start_match も呼ばれないことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "各検査が失敗すると記録される" }
# }
extends "res://tests/test_case.gd"

# 検査対象の main.gd のスクリプト（res:// パスで読む）
const MAIN_SCRIPT := preload("res://scripts/main.gd")

# 接続済みの状態の値（main.gd の NET_CONNECTED と同じ）
const NET_CONNECTED_VALUE := 2

# {
#   "責務": { "FakeSource": "BrNetClient の代役。接続済み・参加済みの状態と、地形の情報を返す" },
#   "処理": ["connection_state・get_self_state・map_info などを固定の値で返す"],
#   "引数": {},
#   "戻り値": [],
#   "フィールド": { "map": "map_info が返す辞書", "player_id": "get_self_state が返す参加 ID" }
# }
class FakeSource extends RefCounted:
	var map: Dictionary = {}
	var player_id: int = 3

	# {
	#   "責務": { "connection_state": "接続済みの状態の値を返す" },
	#   "処理": ["NET_CONNECTED_VALUE を返す"],
	#   "引数": {},
	#   "戻り値": "接続済みの値"
	# }
	func connection_state() -> int:
		return NET_CONNECTED_VALUE

	# {
	#   "責務": { "join_server": "参加要求の代役。送れたことにする" },
	#   "処理": ["true を返す"],
	#   "引数": { "name": "表示名" },
	#   "戻り値": "常に true"
	# }
	func join_server(_name: String) -> bool:
		return true

	# {
	#   "責務": { "get_self_state": "自分の状態の代役を返す" },
	#   "処理": ["player_id だけを持つ辞書を返す"],
	#   "引数": {},
	#   "戻り値": "player_id を持つ辞書"
	# }
	func get_self_state() -> Dictionary:
		return {"player_id": player_id}

	# {
	#   "責務": { "map_info": "地形の情報の代役を返す" },
	#   "処理": ["フィールドの map を返す"],
	#   "引数": {},
	#   "戻り値": "map の辞書"
	# }
	func map_info() -> Dictionary:
		return map

	# {
	#   "責務": { "last_error": "エラーの文字列の代役を返す" },
	#   "処理": ["空の文字列を返す"],
	#   "引数": {},
	#   "戻り値": "空の文字列"
	# }
	func last_error() -> String:
		return ""

	# {
	#   "責務": { "disconnect_server": "切断の代役。何もしない" },
	#   "処理": ["何もしない"],
	#   "引数": {},
	#   "戻り値": []
	# }
	func disconnect_server() -> void:
		pass

# {
#   "責務": { "FakeFlow": "GameFlow の代役。set_map と start_match の呼び出しを順に記録する" },
#   "処理": ["呼ばれた順の名前を calls に追加する"],
#   "引数": {},
#   "戻り値": [],
#   "フィールド": { "calls": "呼ばれた順の名前の配列", "map_args": "set_map に渡された引数の配列" }
# }
class FakeFlow extends RefCounted:
	var calls: Array[String] = []
	var map_args: Array = []

	# {
	#   "責務": { "set_map": "地形の読み込みの呼び出しを記録する" },
	#   "処理": ["set_map と引数を記録する"],
	#   "引数": { "map_seed": "地形の seed", "kind_code": "地形の種類の番号" },
	#   "戻り値": [],
	#   "副作用": { "calls・map_args": "記録を追加する" }
	# }
	func set_map(map_seed: int, kind_code: int) -> void:
		calls.append("set_map")
		map_args.append([map_seed, kind_code])

	# {
	#   "責務": { "start_match": "試合開始の呼び出しを記録する" },
	#   "処理": ["start_match を記録する"],
	#   "引数": {},
	#   "戻り値": [],
	#   "副作用": { "calls": "記録を追加する" }
	# }
	func start_match() -> void:
		calls.append("start_match")

# {
#   "責務": { "_make_main": "参加の完了待ちの状態の main.gd の代役を、指定の source と flow で作る" },
#   "処理": ["main.gd を new し、_source・_flow・_waiting_join・_join_sent を設定する"],
#   "引数": { "source": "代役の source", "flow": "代役の flow" },
#   "戻り値": "main.gd のインスタンス",
#   "副作用": { "インスタンス": "呼び出し側が free する" }
# }
func _make_main(source: FakeSource, flow: FakeFlow) -> Object:
	var main = MAIN_SCRIPT.new()
	main._source = source
	main._flow = flow
	main._waiting_join = true
	main._join_sent = true
	return main

# {
#   "責務": { "test_map_info_sets_map_before_start": "map_info が空でない時、set_map が受け取った値で1回、start_match より前に呼ばれることを検査する" },
#   "処理": ["seed と kind を持つ map_info の代役で _advance_join を呼ぶ", "呼び出しの順と set_map の引数を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_map_info_sets_map_before_start() -> void:
	var source := FakeSource.new()
	source.map = {"seed": 12345, "kind": 1}
	var flow := FakeFlow.new()
	var main = _make_main(source, flow)
	main._advance_join()
	check(flow.calls == ["set_map", "start_match"], "set_map が start_match より先に1回呼ばれない: %s" % str(flow.calls))
	check(flow.map_args == [[12345, 1]], "set_map に map_info の値が渡らない: %s" % str(flow.map_args))
	main.free()

# {
#   "責務": { "test_empty_map_info_skips_set_map": "map_info が空の時、set_map は呼ばれず start_match は呼ばれることを検査する" },
#   "処理": ["空の map_info の代役で _advance_join を呼ぶ", "呼び出しに set_map が無く start_match があることを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_empty_map_info_skips_set_map() -> void:
	var source := FakeSource.new()
	var flow := FakeFlow.new()
	var main = _make_main(source, flow)
	main._advance_join()
	check(flow.calls == ["start_match"], "空の map_info で set_map が呼ばれている、または start_match が無い: %s" % str(flow.calls))
	main.free()

# {
#   "責務": { "test_not_joined_does_not_load_map": "参加が受理されていない（player_id が -1）時は、set_map も start_match も呼ばれないことを検査する" },
#   "処理": ["player_id が -1 の代役で _advance_join を呼ぶ", "flow の呼び出しが無いことを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_not_joined_does_not_load_map() -> void:
	var source := FakeSource.new()
	source.map = {"seed": 7, "kind": 1}
	source.player_id = -1
	var flow := FakeFlow.new()
	var main = _make_main(source, flow)
	main._advance_join()
	check(flow.calls.is_empty(), "参加前に flow が呼ばれている: %s" % str(flow.calls))
	main.free()
