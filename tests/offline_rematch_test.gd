extends "res://tests/test_case.gd"

# {
#   "責務": { "OfflineRematchTest": "オフラインの結果画面から再戦すると、main.gd が新しい試合を作り直し、その試合も結果段階まで進むことを検査する" },
#   "処理": [
#     "GameFlow の表示を作り、main.gd のスクリプトから make_source で BrWorld を作って降下から始める",
#     "1 回目の試合を結果段階まで進める",
#     "main.gd の再戦の受け手を呼び、新しい BrWorld に入れ替わり、降下の段階へ戻ることを検査する",
#     "再戦の試合の tick が 0 から始まり、結果段階まで進み、結果画面が再び表示されることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "BrWorld が無い・結果に届かない・再戦で入れ替わらない時に記録される" },
#   "補足": [
#     "SKIP はしない。BrWorld が ClassDB に無い時は失敗にする（ビルド済みの前提）",
#     "main.gd は Node として追加せず、スクリプトから new して使う（_ready は呼ばない）"
#   ]
# }

# main.gd のスクリプト（再戦の受け手と make_source を使う）
const MAIN_SCRIPT := preload("res://scripts/main.gd")
# GameFlow のスクリプト
const FLOW_SCRIPT := preload("res://scripts/game/game_flow.gd")
# 結果段階に到達しない時に失敗とする上限 tick 数
const MAX_TICKS := 200000
# 検査に必要な GDExtension クラス名
const WORLD_CLASS := "BrWorld"

# {
#   "責務": { "_run_to_result": "GameFlow を毎フレーム進め、結果段階に入るまで回す" },
#   "処理": [
#     "1 フレーム 8 tick 分の時間を _process に渡して進める",
#     "結果段階に入るか、上限 tick・上限フレームに達したら止める"
#   ],
#   "引数": {
#     "flow": "毎フレームの処理を回す GameFlow",
#     "world": "試合の BrWorld（tick の確認に使う）"
#   },
#   "戻り値": { "reached": "結果段階に入れば真" },
#   "副作用": { "試合": "tick が進む" }
# }
func _run_to_result(flow, world) -> bool:
	# 1 フレームで 8 tick 進む量
	var delta: float = float(FLOW_SCRIPT.MAX_TICKS_PER_FRAME) * FLOW_SCRIPT.TICK_DT
	# 無限ループを防ぐためのフレーム上限
	var max_frames := MAX_TICKS / FLOW_SCRIPT.MAX_TICKS_PER_FRAME + 16
	var frames := 0
	while flow.get_phase() != FLOW_SCRIPT.PHASE_RESULT and frames < max_frames:
		if int(world.call("tick")) >= MAX_TICKS:
			break
		flow._process(delta)
		frames += 1
	return flow.get_phase() == FLOW_SCRIPT.PHASE_RESULT

# {
#   "責務": { "test_offline_rematch_reaches_result_again": "オフラインの再戦で新しい試合が作られ、その試合も結果画面まで進むことを検査する" },
#   "処理": [
#     "BrWorld が無ければ失敗にして戻る",
#     "GameFlow と main.gd を用意し、1 回目の試合を結果段階まで進める",
#     "main.gd の再戦の受け手を呼び、新しい BrWorld・降下の段階・tick 0 を検査する",
#     "再戦の試合を結果段階まで進め、結果画面が表示されていることを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "各検査が失敗すると記録される" }
# }
func test_offline_rematch_reaches_result_again() -> void:
	if not ClassDB.class_exists(WORLD_CLASS):
		check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
		return

	# main.gd と GameFlow を用意する（main.gd はシーンツリーに入れない）
	var main = MAIN_SCRIPT.new()
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	# 結果画面の表示欄は _ready で作られるため、ここで直接呼んで組み立てる
	flow._result_view._ready()

	# 1 回目の試合（起動時と同じ seed）
	var first_world = main.make_source("offline")
	flow.set_source(first_world, "offline")
	flow.start_match()
	main._flow = flow
	main._mode = "offline"
	main._source = first_world

	check(_run_to_result(flow, first_world), "1 回目の試合が結果段階に到達しない")
	if flow.get_phase() != FLOW_SCRIPT.PHASE_RESULT:
		flow.free()
		main.free()
		return

	# 再戦を受け取らせる（結果画面の再戦ボタンと同じ経路）
	main._on_rematch_requested()
	var second_world = main._source
	check(second_world != null and second_world != first_world, "再戦で新しい BrWorld に入れ替わっていない")
	check(flow._source == second_world, "GameFlow に新しい source が渡されていない")
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_DESCENT, "再戦後に降下の段階へ戻っていない（段階 %d）" % flow.get_phase())
	check(main._rematch_count == 1, "再戦の回数が 1 になっていない（%d）" % main._rematch_count)
	if second_world != null:
		check(int(second_world.call("tick")) == 0, "再戦の試合が tick 0 から始まっていない")

	# 再戦の試合も結果段階まで進むことを検査する
	if second_world != null:
		var reached := _run_to_result(flow, second_world)
		check(reached, "再戦の試合が結果段階に到達しない（tick %d）" % int(second_world.call("tick")))
		if reached:
			var screen = flow._result_view
			check(screen != null and screen.visible, "再戦の試合の結果画面が表示されていない")

	flow.free()
	main.free()

# {
#   "責務": { "test_request_rematch_starts_new_match": "結果が出た後に GameFlow の request_rematch を呼ぶと、main.gd が新しい試合を作り、段階が降下に戻ることを検査する" },
#   "処理": [
#     "BrWorld が無ければ失敗にして戻る",
#     "GameFlow と main.gd を用意し、main.gd の再戦の受け手を rematch_requested につなぐ",
#     "1 回目の試合を結果段階まで進め、再戦ボタンが有効になっていることを検査する",
#     "request_rematch を呼び、新しい BrWorld・降下の段階・tick 0 を検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "各検査が失敗すると記録される" },
#   "補足": ["結果画面の再戦ボタンの接続（_result_view の rematch_requested から request_rematch）も同時に検査する"]
# }
func test_request_rematch_starts_new_match() -> void:
	if not ClassDB.class_exists(WORLD_CLASS):
		check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
		return

	# main.gd と GameFlow を用意する（main.gd はシーンツリーに入れない）
	var main = MAIN_SCRIPT.new()
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	flow._result_view._ready()
	# 再戦の受け手を、起動時の _start_game と同じように接続する
	flow.rematch_requested.connect(main._on_rematch_requested)

	# 1 回目の試合を結果段階まで進める
	var first_world = main.make_source("offline")
	flow.set_source(first_world, "offline")
	flow.start_match()
	main._flow = flow
	main._mode = "offline"
	main._source = first_world

	check(_run_to_result(flow, first_world), "1 回目の試合が結果段階に到達しない")
	if flow.get_phase() != FLOW_SCRIPT.PHASE_RESULT:
		flow.free()
		main.free()
		return
	# offline の結果では再戦ボタンが有効になっている
	check(not flow._result_view._rematch_button.disabled, "offline の結果で再戦ボタンが無効のまま")

	# 結果画面の再戦の押下と同じ経路で request_rematch を呼ぶ
	flow.request_rematch()
	var second_world = main._source
	check(second_world != null and second_world != first_world, "request_rematch の後に新しい BrWorld に入れ替わっていない")
	check(flow.get_phase() == FLOW_SCRIPT.PHASE_DESCENT, "request_rematch の後に降下の段階へ戻っていない（段階 %d）" % flow.get_phase())
	if second_world != null:
		check(int(second_world.call("tick")) == 0, "再戦の試合が tick 0 から始まっていない")

	flow.free()
	main.free()
