# {
#   "責務": { "GameFlowTest": "GameFlow が試合イベントを HUD と LootView へ振り分ける配線を検査する" },
#   "処理": [
#     "build_views で HUD と LootView が作られることを検査する",
#     "eliminated のイベントが HUD の撃破表示を1件増やすことを検査する",
#     "offline の BrWorld を降下中に 3.5 tick 分進めると tick が 3 になることを検査する",
#     "結果段階に入った後は進めても tick が増えないことを検査する"
#   ],
#   "補足": ["シーンツリーに入れずに生成して検査する（_ready を通さず build_views を直接呼ぶ）"]
# }
extends "res://tests/test_case.gd"

# 検査で使う GameFlow のスクリプト
const FLOW_SCRIPT := preload("res://scripts/game/game_flow.gd")

# {
#   "責務": { "test_eliminated_reaches_hud": "eliminated のイベントが HUD の撃破表示に届くことを検査する" },
#   "処理": [
#     "GameFlow を生成し build_views で表示を作る",
#     "eliminated のイベントを dispatch_event に渡す",
#     "HUD の撃破表示が1件増え、文字列が一致することを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_eliminated_reaches_hud() -> void:
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	check(flow._hud != null and flow._loot_view != null, "build_views で HUD と LootView が作られる")
	flow.dispatch_event({"type": "eliminated", "victim": 3, "killer": 1})
	check(flow._hud._feed.size() == 1, "eliminated で撃破表示が1件増える")
	check(flow._hud._feed[0]["text"] == "P1 → P3 撃破", "撃破表示の文字列が HUD に渡る")
	flow.free()

# {
#   "責務": { "test_offline_ticks_advance_until_result": "offline の試合が降下中は蓄積分の tick だけ進み、結果段階に入ると進まないことを検査する" },
#   "処理": [
#     "BrWorld を作り、GameFlow に offline の source として登録して降下から始める",
#     "3.5 tick 分の時間を進め、tick が 3 になることを検査する（端数の 0.5 tick は次に持ち越す）",
#     "結果段階へ移し、1 秒進めても tick が 3 のままであることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "tick が期待と違う時に記録される" },
#   "補足": ["BrWorld が ClassDB に無い時は失敗にする（SKIP しない・ビルド済みの前提）"]
# }
func test_offline_ticks_advance_until_result() -> void:
	if not ClassDB.class_exists("BrWorld"):
		check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
		return
	var world = ClassDB.instantiate("BrWorld")
	world.call("start_offline", 12345, 0)
	var flow = FLOW_SCRIPT.new()
	flow.set_source(world, "offline")
	flow.start_match()
	flow.advance_ticks(3.5 / 60.0)
	check(int(world.call("tick")) == 3, "降下中に 3.5 tick 分進めても tick が 3 にならない")
	flow.show_result({})
	flow.advance_ticks(1.0)
	check(int(world.call("tick")) == 3, "結果段階に入った後も tick が進んでしまう")
	flow.free()

# {
#   "責務": { "test_make_source_matches_mode": "出どころの種類に応じて、main.gd が作る GameSource の型が正しいことを検査する" },
#   "処理": [
#     "main.gd を読み、make_source を offline と online で呼ぶ",
#     "offline は BrWorld、online は BrNetClient になることを検査する",
#     "不明な種類は null になることを検査する",
#     "作った source を GameFlow に set_source で登録し、_source に入ることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" },
#   "補足": ["BrWorld・BrNetClient は GDExtension の型のため、ClassDB が無い環境では失敗として出る"]
# }
func test_make_source_matches_mode() -> void:
	var main_script = load("res://scripts/main.gd")
	var main_node = main_script.new()
	var offline = main_node.make_source("offline")
	check(offline != null and offline.get_class() == "BrWorld", "offline の source は BrWorld になる")
	var online = main_node.make_source("online")
	check(online != null and online.get_class() == "BrNetClient", "online の source は BrNetClient になる")
	check(main_node.make_source("unknown") == null, "不明な mode の source は null になる")
	var flow = FLOW_SCRIPT.new()
	flow.set_source(offline, "offline")
	check(flow._source == offline and flow.get_mode() == "offline", "set_source で source と mode が登録される")
	flow.free()
	main_node.free()

# {
#   "責務": { "test_hud_receives_self_state": "offline の自分の状態（HP・最大 HP）が GameFlow の _refresh_hud で HUD の apply_state に届くことを検査する" },
#   "処理": [
#     "BrWorld を作り、GameFlow に offline の source として登録して降下から始める",
#     "_refresh_hud を呼び、HUD の hp・max_hp が get_self_state の値と一致することを検査する",
#     "hp が 0 より大きいことを検査する（既定値 0 のまま通らないようにする）"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "HUD の値が期待と違う時に記録される" },
#   "補足": ["BrWorld が ClassDB に無い時は失敗にする（SKIP しない・ビルド済みの前提）"]
# }
func test_hud_receives_self_state() -> void:
	if not ClassDB.class_exists("BrWorld"):
		check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
		return
	var world = ClassDB.instantiate("BrWorld")
	world.call("start_offline", 12345, 0)
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	flow.set_source(world, "offline")
	flow.start_match()
	flow._refresh_hud()
	var state: Dictionary = world.call("get_self_state")
	check(flow._hud.hp == int(state["hp"]), "HUD の HP が自分の状態と一致する")
	check(flow._hud.max_hp == int(state["max_hp"]), "HUD の最大 HP が自分の状態と一致する")
	check(flow._hud.hp > 0, "HUD の HP が 0 より大きい（初期値のまま通らない）")
	flow.free()

# {
#   "責務": { "test_confirmed_rank_follows_rust": "結果の順位が Rust の確定順位（get_self_rank・脱落イベントの placement）から取られ、取れない時は rank を入れないことを検査する" },
#   "処理": [
#     "get_self_rank が 4 を返す最小の source で、_confirmed_rank と結果の rank が 4 になることを検査する",
#     "get_self_rank が -1 を返し、脱落イベントの placement が 6 なら、順位は 6 になることを検査する",
#     "どちらも取れなければ、結果に rank のキーが入らないことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "順位が期待と違う時に記録される" }
# }
func test_confirmed_rank_follows_rust() -> void:
	# get_self_rank と生存者数を返す最小の source を GDScript で作る
	var src_script := GDScript.new()
	src_script.source_code = "extends RefCounted\nvar rank := 4\nfunc get_self_rank() -> int:\n\treturn rank\nfunc get_self_state() -> Dictionary:\n\treturn {\"alive\": false, \"alive_count\": 3}\nfunc tick() -> int:\n\treturn 0\n"
	src_script.reload()
	var src = src_script.new()
	var flow = FLOW_SCRIPT.new()
	flow._source = src
	check(flow._confirmed_rank() == 4, "get_self_rank が 4 なら確定順位は 4 になる")
	check(int(flow._build_result().get("rank", -1)) == 4, "確定順位が取れれば結果の rank は 4 になる")
	src.rank = -1
	flow._self_rank = 6
	check(flow._confirmed_rank() == 6, "get_self_rank が -1 なら脱落イベントの placement（6）を使う")
	check(int(flow._build_result().get("rank", -1)) == 6, "placement から取れた順位が結果の rank になる")
	flow._self_rank = -1
	check(flow._confirmed_rank() == 0, "どちらも無ければ確定順位は 0")
	check(not flow._build_result().has("rank"), "順位が取れなければ結果に rank のキーを入れない")
	flow.free()

# {
#   "責務": { "test_placement_from_match_result": "勝った時も負けた時も、結果の match イベントの自分の順位が結果の rank に入ることを検査する" },
#   "処理": [
#     "placement が 1 の match イベントを take_events で返す最小の source で pump_events を呼び、確定順位が 1 になることを検査する",
#     "placement が無い match イベントだけなら、確定順位は 0 で rank が入らないことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "順位が期待と違う時に記録される" }
# }
func test_placement_from_match_result() -> void:
	# 勝った時の結果イベント（placement 1）を返す最小の source を GDScript で作る
	var win_script := GDScript.new()
	win_script.source_code = "extends RefCounted\nfunc get_self_state() -> Dictionary:\n\treturn {\"alive\": true, \"alive_count\": 1}\nfunc tick() -> int:\n\treturn 0\nfunc take_events() -> Array:\n\treturn [{\"type\": \"match\", \"phase\": 2, \"winner\": 0, \"placement\": 1}]\n"
	win_script.reload()
	var flow = FLOW_SCRIPT.new()
	flow._source = win_script.new()
	flow.pump_events()
	check(flow._confirmed_rank() == 1, "勝った時は結果の match の自分の順位 1 が確定順位になる")
	flow.free()

	# 順位が無い結果イベントだけなら、確定順位は 0 で rank を入れない
	var none_script := GDScript.new()
	none_script.source_code = "extends RefCounted\nfunc get_self_state() -> Dictionary:\n\treturn {\"alive\": true, \"alive_count\": 1}\nfunc tick() -> int:\n\treturn 0\nfunc take_events() -> Array:\n\treturn [{\"type\": \"match\", \"phase\": 2, \"winner\": -1}]\n"
	none_script.reload()
	flow = FLOW_SCRIPT.new()
	flow._source = none_script.new()
	flow.pump_events()
	check(flow._confirmed_rank() == 0, "順位の無い結果イベントでは確定順位は 0")
	check(not flow._build_result().has("rank"), "順位が無ければ結果に rank のキーを入れない")
	flow.free()

# {
#   "責務": { "test_result_labels_follow_spec": "結果画面の勝利・順位の表示文字が設計どおりになることを検査する" },
#   "処理": [
#     "self_won が true なら勝利、false なら脱落になることを検査する",
#     "self_won が無く、勝者 ID が自分（0）なら勝利、他なら脱落、null と -1 なら不明（-）になることを検査する",
#     "順位と参加人数があれば「順位: N位/総数」、参加人数が無ければ「順位: N位」、順位が無ければ「順位: -」になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "表示文字が期待と違う時に記録される" }
# }
func test_result_labels_follow_spec() -> void:
	var result_script = load("res://scripts/ui/result.gd")
	check(result_script.outcome_text({"self_won": true}) == "勝利", "self_won が true なら勝利と表示する")
	check(result_script.outcome_text({"self_won": false}) == "脱落", "self_won が false なら脱落と表示する")
	check(result_script.outcome_text({"winner_id": 0}) == "勝利", "self_won が無く勝者が自分（0）なら勝利と表示する")
	check(result_script.outcome_text({"winner_id": 1}) == "脱落", "self_won が無く勝者が他（1）なら脱落と表示する")
	check(result_script.outcome_text({"winner_id": null, "eliminated": false}) == "-", "勝者が null で脱落していなければ不明（-）と表示する")
	check(result_script.outcome_text({"winner_id": -1, "eliminated": false}) == "-", "勝者が -1 で脱落していなければ不明（-）と表示する")
	check(result_script.outcome_text({"winner_id": null, "eliminated": true}) == "脱落", "勝者が null でも脱落していれば脱落と表示する")
	check(result_script.outcome_text({"winner_id": -1, "eliminated": true}) == "脱落", "勝者が -1 でも脱落していれば脱落と表示する")
	check(result_script.outcome_text({}) == "脱落", "勝敗と脱落の鍵が無ければ既定の脱落と表示する")
	check(result_script.outcome_text({"self_won": false, "eliminated": true}) == "脱落", "脱落していて負けなら脱落と表示する")
	check(result_script.outcome_text({"self_won": false, "eliminated": false}) == "-", "脱落していないのに勝者が無いなら不明（-）と表示する")
	check(result_script.rank_text(7, 20) == "順位: 7位/20", "順位と参加人数があれば N位/総数と表示する")
	check(result_script.rank_text(7, 0) == "順位: 7位", "参加人数が無ければ N位と表示する")
	check(result_script.rank_text(0, 20) == "順位: -", "順位が無ければ順位は未接続（-）と表示する")

# {
#   "責務": { "test_show_result_reaches_result_view": "結果段階の入口 show_result で、結果画面に結果が渡り表示されることを検査する" },
#   "処理": [
#     "GameFlow を生成し build_views で結果画面を作る",
#     "結果画面は最初は非表示であることを検査する",
#     "show_result に結果の辞書を渡し、段階が結果になり、結果画面が表示され、値が渡ることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "段階・表示・値のいずれかが期待と違う時に記録される" }
# }
func test_show_result_reaches_result_view() -> void:
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	check(flow._result_view != null and not flow._result_view.visible, "結果画面は作られるが最初は非表示")
	flow.show_result({"rank": 1, "kills": 2, "winner_id": 0})
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_RESULT, "show_result で結果段階に入る")
	check(flow._result_view.visible, "結果段階で結果画面が表示される")
	check(int(flow._result_view._result.get("kills", -1)) == 2, "結果画面に撃破数が渡る")
	flow.free()

# {
#   "責務": { "test_online_end_shows_result": "online で自分の脱落、または結果の match イベントを受けると結果段階に入ることを検査する" },
#   "処理": [
#     "player_id が 3 の最小の source を online として登録し、イベントが無ければ結果にならないことを検査する",
#     "他人の脱落では結果にならず、自分の脱落で結果になることを検査する",
#     "勝者が自分の match イベントで結果になり、勝利になることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "段階や勝敗が期待と違う時に記録される" }
# }
func test_online_end_shows_result() -> void:
	var src_script := GDScript.new()
	src_script.source_code = "extends RefCounted\nfunc get_self_state() -> Dictionary:\n\treturn {\"player_id\": 3, \"alive_count\": 5}\n"
	src_script.reload()
	var flow = FLOW_SCRIPT.new()
	flow.set_source(src_script.new(), "online")
	flow.start_match()
	flow._check_match_end()
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_DESCENT, "イベントが無ければ結果にならない")
	flow.dispatch_event({"type": "eliminated", "victim": 0, "killer": -1})
	flow._check_match_end()
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_DESCENT, "他人の脱落では結果にならない")
	flow.dispatch_event({"type": "eliminated", "victim": 3, "killer": -1})
	flow._check_match_end()
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_RESULT, "online の自分の脱落で結果になる")
	flow.free()

	flow = FLOW_SCRIPT.new()
	flow.set_source(src_script.new(), "online")
	flow.start_match()
	flow.dispatch_event({"type": "match", "phase": 2, "winner": 3})
	flow._check_match_end()
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_RESULT, "online の勝利で結果になる")
	check(bool(flow._build_result()["self_won"]), "勝者が自分なら勝利になる")
	flow.free()

# {
#   "責務": { "test_initial_loot_is_shown": "offline の試合開始で拾得物の箱が出ることを検査する" },
#   "処理": ["BrWorld を offline で始め、start_match の後の箱の数が loot_spots の件数と一致し 0 より大きいことを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "箱の数が期待と違う時に記録される" }
# }
func test_initial_loot_is_shown() -> void:
	if not ClassDB.class_exists("BrWorld"):
		check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
		return
	var world = ClassDB.instantiate("BrWorld")
	world.call("start_offline", 12345, 0)
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	flow.set_source(world, "offline")
	flow.start_match()
	var count: int = world.call("loot_spots").size()
	check(count > 0 and flow._loot_view._boxes.size() == count, "初期の拾得物が全て箱になる")
	flow.free()

# {
#   "責務": { "FakeNetSource": "send_input の呼び出しを記録する online の代わりの source" },
#   "フィールド": { "sent": "呼び出しの引数の配列" }
# }
class FakeNetSource extends RefCounted:
	var sent: Array = []

	# {
	#   "責務": { "get_self_state": "参加人数を読めるだけの空の状態を返す" },
	#   "引数": {},
	#   "戻り値": { "state": "空の辞書" }
	# }
	func get_self_state() -> Dictionary:
		return {}

	# {
	#   "責務": { "send_input": "呼び出しの引数を記録する" },
	#   "引数": { "fwd・side": "移動", "yaw・pitch": "視点（度）", "buttons": "ボタンのビット" },
	#   "戻り値": [],
	#   "副作用": { "sent": "引数を追加する" }
	# }
	func send_input(fwd: float, side: float, yaw: float, pitch: float, buttons: int) -> void:
		sent.append([fwd, side, yaw, pitch, buttons])

# {
#   "責務": { "FakeInput": "決まった入力辞書を返す PlayerInput の代わり" }
# }
class FakeInput extends Node:
	# {
	#   "責務": { "read_input": "前進・右・ダッシュ・射撃の入力を返す" },
	#   "引数": { "_delta": "未使用" },
	#   "戻り値": { "input": "入力辞書" }
	# }
	func read_input(_delta: float) -> Dictionary:
		return {"move": Vector2(0.5, 1.0), "yaw": 30.0, "pitch": -5.0, "dash": true, "fire": true}

# {
#   "責務": { "test_online_sends_input_per_tick": "online では 60Hz の tick ごとに入力が送られ、結果段階では送られないことを検査する" },
#   "処理": ["偽の source と入力を登録して 2.5 tick 分進め、2 回の引数を比べる", "結果段階へ移して進め、増えないことを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_online_sends_input_per_tick() -> void:
	var source := FakeNetSource.new()
	var input := FakeInput.new()
	var flow = FLOW_SCRIPT.new()
	flow.set_source(source, "online")
	flow._input_source = input
	flow.start_match()
	flow.advance_ticks(2.5 / 60.0)
	check(source.sent.size() == 2, "2.5 tick 分で send_input が 2 回呼ばれる")
	check(not source.sent.is_empty() and source.sent[0] == [1.0, 0.5, 30.0, -5.0, 9], "前後・左右・視点・ボタンのビットが渡る")
	flow.show_result({})
	flow.advance_ticks(1.0)
	check(source.sent.size() == 2, "結果段階では送らない")
	flow.free()
	input.free()

# {
#   "責務": { "test_online_join_before_start": "online は参加が受理されるまで試合を始めず、切断したら始めずにエラーを表示することを検査する" },
#   "処理": [
#     "接続状態・参加の受理を切り替えられる最小の source を main.gd に渡す",
#     "接続中は参加要求を送らず、接続済みで一度だけ送ることを検査する",
#     "受理前は入力を送らず試合が始まらないこと、受理後に始まり、切断中は送らないことを検査する",
#     "受理前に切断した場合は、試合を始めずにエラーを表示することを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_online_join_before_start() -> void:
	var src_script := GDScript.new()
	src_script.source_code = "extends RefCounted\nvar state := 1\nvar player_id := -1\nvar joins := 0\nvar sent := 0\nfunc connection_state() -> int:\n\treturn state\nfunc join_server(_name: String) -> bool:\n\tjoins += 1\n\treturn true\nfunc get_self_state() -> Dictionary:\n\treturn {\"player_id\": player_id}\nfunc send_input(_f: float, _s: float, _y: float, _p: float, _b: int) -> void:\n\tsent += 1\nfunc last_error() -> String:\n\treturn \"test\"\nfunc disconnect_server() -> void:\n\tstate = 0\nfunc map_info() -> Dictionary:\n\treturn {}\n"
	src_script.reload()
	var main_script = load("res://scripts/main.gd")
	var src = src_script.new()
	var main_node = main_script.new()
	var flow = FLOW_SCRIPT.new()
	flow.set_source(src, "online")
	main_node._source = src
	main_node._flow = flow
	main_node._waiting_join = true
	main_node._advance_join()
	check(src.joins == 0, "接続中は参加要求を送らない")
	src.state = 2
	main_node._advance_join()
	main_node._advance_join()
	check(src.joins == 1, "接続済みで参加要求を一度だけ送る")
	flow.advance_ticks(2.0 / 60.0)
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_NONE and src.sent == 0, "受理前は試合を始めず入力も送らない")
	src.player_id = 3
	main_node._advance_join()
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_DESCENT, "受理されたら降下から始まる")
	src.state = 1
	flow.advance_ticks(2.0 / 60.0)
	check(src.sent == 0, "未接続の間は入力を送らない")
	src.state = 2
	flow.advance_ticks(2.5 / 60.0)
	check(src.sent == 2, "接続済みなら入力を送る")
	flow.free()
	main_node.free()

	var failed_src = src_script.new()
	var failed_main = main_script.new()
	var failed_flow = FLOW_SCRIPT.new()
	failed_main._source = failed_src
	failed_main._flow = failed_flow
	failed_main._waiting_join = true
	failed_src.state = 0
	failed_main._advance_join()
	check(failed_flow.get_phase() == FLOW_SCRIPT.PHASE_NONE, "切断したら試合を始めない")
	check(failed_main._status_label != null and failed_main._status_label.visible, "切断したらエラーを表示する")
	check(not failed_main._waiting_join, "切断したら待ちをやめる")
	failed_flow.free()
	failed_main.free()
