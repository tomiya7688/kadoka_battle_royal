extends "res://tests/test_case.gd"

# {
#   "責務": { "OfflineResultFlowTest": "オフラインの試合を GameFlow の毎フレーム処理で脱落から結果画面まで進め、結果段階の表示と、結果後に tick が進まないことを検査する" },
#   "処理": [
#     "GameFlow を Node としてシーンツリーに入れ、_ready で表示部品（結果画面の表示欄を含む）を作らせる",
#     "BrWorld を offline の source として登録し、降下の段階から始める",
#     "1 フレーム 8 tick 分の時間を _process に渡して進める（1 フレームの step 上限は変えない）",
#     "結果段階（PHASE_RESULT）に入るまで進め、上限 MAX_TICKS を超えたら失敗にする",
#     "結果画面が表示されていること、順位の表示欄に数字があることを検査する（順位は必ず検査する）",
#     "自分が勝った時（self_won が true）は、勝利の表示であることを検査する。負けた時は脱落の表示であることを検査する",
#     "結果段階の後に _process を回しても tick が増えないことを検査する"
#   ],
#   "補足": [
#     "SKIP はしない。BrWorld が ClassDB に無い時は失敗にする（ビルド済みの前提）",
#     "_process を直接呼ぶのは、実フレームを回さずに毎フレームの処理（advance・pump・終了判定・HUD 更新）を同じ順で通すため"
#   ]
# }

# GameFlow のスクリプト
const FLOW_SCRIPT := preload("res://scripts/game/game_flow.gd")
# 検査に使うシード値（offline の試合を決まった形で進めるため）
const TEST_SEED := 12345
# 結果段階に到達しない時に失敗とする上限 tick 数
const MAX_TICKS := 200000
# 検査に必要な GDExtension クラス名
const WORLD_CLASS := "BrWorld"

# {
#   "責務": { "_world_ready": "BrWorld が登録されているかを判定し、無ければ失敗を記録する" },
#   "処理": ["ClassDB.class_exists で確かめる", "無ければ failures に記録する（スキップはしない）"],
#   "引数": {},
#   "戻り値": { "ready": "登録されていれば真" },
#   "副作用": { "failures": "未登録なら失敗を記録する" }
# }
func _world_ready() -> bool:
	if ClassDB.class_exists(WORLD_CLASS):
		return true
	check(false, "BrWorld が ClassDB に無い（ビルド済みの前提が満たされていない）")
	return false

# {
#   "責務": { "_has_shown_value": "表示欄の文字に、実際の値（数字）が入っているかを判定する" },
#   "処理": ["文字列に 0〜9 の数字が含まれるかを見る（『-』だけの未接続表示は空とみなす）"],
#   "引数": { "text": "表示欄の文字" },
#   "戻り値": { "shown": "数字を含めば真" },
#   "副作用": {}
# }
func _has_shown_value(text: String) -> bool:
	for c in text:
		if c >= "0" and c <= "9":
			return true
	return false

# {
#   "責務": { "test_offline_match_reaches_result_screen": "オフラインの試合が GameFlow の毎フレーム処理で結果段階まで進み、結果画面の表示と結果後の tick 停止を検査する" },
#   "処理": [
#     "BrWorld が無ければ失敗にして戻る",
#     "GameFlow の表示を作って降下から始め、1 フレーム 8 tick 分ずつ _process を回す",
#     "結果段階に入らず上限 tick に達したら、到達 tick と段階を失敗に記録して戻る",
#     "結果画面の表示・順位の表示欄の値（数字を含むこと）を必ず検査する",
#     "self_won が true なら勝利の表示を、false なら脱落の表示を検査する",
#     "結果後に _process を数フレーム回し、tick が増えないことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "到達しない・表示が空・結果後に tick が進むと記録される" }
# }
func test_offline_match_reaches_result_screen() -> void:
	if not _world_ready():
		return

	# シーンツリーは使わず（_init 中は無い）、表示部品を直接作る
	var flow = FLOW_SCRIPT.new()
	flow.build_views()
	# 結果画面の表示欄は _ready で作られるため、ここで直接呼んで組み立てる
	flow._result_view._ready()
	var world = ClassDB.instantiate(WORLD_CLASS)
	world.call("start_offline", TEST_SEED, 0)
	flow.set_source(world, "offline")
	flow.start_match()

	# 1 フレームで 8 tick 進む量（1 フレームの step 上限は game_flow.gd の値のまま）
	var delta: float = float(FLOW_SCRIPT.MAX_TICKS_PER_FRAME) * FLOW_SCRIPT.TICK_DT
	# 無限ループを防ぐためのフレーム上限（tick 上限を 8 で割った値に余裕を足す）
	var max_frames := MAX_TICKS / FLOW_SCRIPT.MAX_TICKS_PER_FRAME + 16
	var frames := 0
	while flow.get_phase() != FLOW_SCRIPT.PHASE_RESULT and frames < max_frames:
		if int(world.call("tick")) >= MAX_TICKS:
			break
		flow._process(delta)
		frames += 1

	var reached_tick := int(world.call("tick"))
	if flow.get_phase() != FLOW_SCRIPT.PHASE_RESULT:
		check(false, "上限 %d tick 内に結果段階へ到達しない（到達 tick %d・段階 %d）" % [MAX_TICKS, reached_tick, flow.get_phase()])
		flow.free()
		return

	# 結果画面の表示状態を検査する
	var screen = flow._result_view
	check(screen != null and screen.visible, "結果段階で結果画面が表示されていない")
	check(screen != null and screen._built, "結果画面の表示欄が作られていない（シーンツリーに入っていない）")
	if screen != null and screen._built:
		var rank_text: String = screen._rank_label.text
		var outcome_text: String = screen._outcome_label.text
		var winner_text: String = screen._winner_label.text
		var self_won := bool(screen._result.get("self_won", false))
		# 順位は必ず検査する（数字を含むこと。未接続の「-」だけでは不可）
		check(_has_shown_value(rank_text),
			"順位の表示が空（順位: 『%s』・到達 tick %d）" % [rank_text, reached_tick])
		if self_won:
			# 自分が勝った時だけ、勝者の表示が勝利であることを検査する
			check(outcome_text == "勝利",
				"勝った時に勝利と表示されない（結果: 『%s』・勝者: 『%s』・到達 tick %d）" % [outcome_text, winner_text, reached_tick])
		else:
			# 負けた時は脱落の表示であることを検査する
			check(outcome_text == "脱落",
				"負けた時に脱落と表示されない（結果: 『%s』・順位: 『%s』・到達 tick %d）" % [outcome_text, rank_text, reached_tick])

	# 結果段階の後は、フレームを回しても tick が増えないことを検査する
	var tick_at_result := int(world.call("tick"))
	for i in range(3):
		flow._process(delta)
	check(int(world.call("tick")) == tick_at_result,
		"結果段階の後に tick が進んでしまう（%d → %d）" % [tick_at_result, int(world.call("tick"))])

	flow.free()
