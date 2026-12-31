extends "res://tests/test_case.gd"

# {
#   "責務": { "OfflineMatchTest": "BrWorld をオフラインで開始し、人間の入力なしで試合を終了まで進めて、勝者・順位の確定と同じシードでの再現性を検査する" },
#   "処理": [
#     "BrWorld が ClassDB に無ければ失敗にする（SKIP しない・ビルド済みの前提）",
#     "空の入力で試合を進め、生存者が1人になったら終了とする",
#     "上限 tick を超えても終わらなければ失敗にする",
#     "脱落イベントの順から順位を組み立て、勝者と合わせて全員分そろうかを見る",
#     "同じシードで2回走らせ、勝者・順位・tick ごとの状態の要約（state_hash の代わり）が一致するかを見る"
#   ],
#   "補足": [
#     "BrWorld の GDScript 側には勝者・順位・state_hash の読み出しが無い（world_bridge.rs の #[func] に無い）",
#     "そのため勝者は脱落イベントと生存数から、state_hash は tick ごとの状態を畳み込んだ hash で代用する",
#     "メソッド名（start_offline・step・tick・take_events・get_self_state）は gdext 側の #[func] と合わせている"
#   ]
# }

# 検査に使うシード値（同じ値で2回走らせる）
const TEST_SEED := 12345
# 試合が終わらない時に失敗とする上限 tick 数
const MAX_TICKS := 200000
# 試合の参加者数（gdext 側の PLAYER_COUNT と合わせる。自分 1 人とボット 19 体）
const PLAYER_COUNT := 20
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
#   "責務": { "_run_match": "同じシードの試合を空の入力で終了まで進め、勝者・順位・状態の要約を返す" },
#   "処理": [
#     "BrWorld を作り start_offline でシードを渡す",
#     "空の入力で step を呼び、毎 tick イベントを取り出す",
#     "eliminated の victim を脱落順に集める",
#     "tick ごとに生存数・自分の位置と HP・イベントを hash に畳み込む",
#     "生存数が1以下になったら終了、MAX_TICKS まで終わらなければ未終了とする",
#     "生存者（脱落していない ID）を勝者とし、勝者＋脱落の逆順を順位とする"
#   ],
#   "引数": { "seed": "試合のシード" },
#   "戻り値": {
#     "result": "finished（終了したか）・ticks（終了時の tick）・winner（勝者の ID。未確定は -1）・ranking（1位から順の ID 配列）・trace（状態の要約の hash）"
#   },
#   "副作用": { "状態": "BrWorld を1つ作って進める（呼び出し元の状態には影響しない）" },
#   "エラー": "BrWorld が無い時は呼ばないこと（呼び出し元で _world_ready を確かめる）"
# }
func _run_match(seed: int) -> Dictionary:
	var world = ClassDB.instantiate(WORLD_CLASS)
	world.call("start_offline", seed, 0)

	# 脱落した ID を脱落順に集める
	var victims: Array[int] = []
	# 状態の要約（state_hash の代わり）
	var trace := 0
	var finished := false

	while int(world.call("tick")) < MAX_TICKS:
		# 人間の入力は空（何も押さない）
		world.call("step", {})
		var events: Array = world.call("take_events")
		for e in events:
			if e["type"] == "eliminated":
				victims.append(int(e["victim"]))
		var state: Dictionary = world.call("get_self_state")
		trace = hash([trace, int(world.call("tick")), var_to_str(events),
			int(state["alive_count"]), float(state["pos_x"]), float(state["pos_y"]),
			float(state["pos_z"]), float(state["hp"])])
		if int(state["alive_count"]) <= 1:
			finished = true
			break

	# 脱落していない ID を生存者とみなす（終了時に1人なら勝者）
	var survivors: Array[int] = []
	for id in range(PLAYER_COUNT):
		if not victims.has(id):
			survivors.append(id)
	var winner := -1
	if finished and survivors.size() == 1:
		winner = survivors[0]

	# 順位は勝者を1位とし、脱落の逆順に並べる
	var ranking: Array = []
	if winner >= 0:
		ranking.append(winner)
	for i in range(victims.size() - 1, -1, -1):
		ranking.append(victims[i])

	return {
		"finished": finished,
		"ticks": int(world.call("tick")),
		"winner": winner,
		"ranking": ranking,
		"trace": trace,
	}

# {
#   "責務": { "test_offline_match_finishes_with_winner": "空の入力の試合が終了し、勝者と全員分の順位が確定することを検査する" },
#   "処理": [
#     "BrWorld が無ければ失敗にして戻る",
#     "TEST_SEED で試合を1回進める",
#     "終了していること・勝者が確定していること・順位が全員分あり重複が無いことを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "上限 tick 内に終わらない・勝者や順位が確定しない時に記録される" }
# }
func test_offline_match_finishes_with_winner() -> void:
	if not _world_ready():
		return
	var result := _run_match(TEST_SEED)
	check(result["finished"], "上限 %d tick 内に試合が終わらない" % MAX_TICKS)
	check(int(result["winner"]) >= 0, "勝者が確定しない")
	var ranking: Array = result["ranking"]
	check(ranking.size() == PLAYER_COUNT, "順位が全員分そろわない（%d 人）" % ranking.size())
	var seen := {}
	for id in ranking:
		seen[id] = true
	check(seen.size() == ranking.size(), "順位に重複した ID がある")

# {
#   "責務": { "test_offline_match_same_seed_is_repeatable": "同じシードの2回の試合で、勝者・順位・状態の要約が一致することを検査する" },
#   "処理": [
#     "BrWorld が無ければ失敗にして戻る",
#     "TEST_SEED で2回試合を進める",
#     "両方が終了していること、勝者・順位・tick・状態の要約が一致することを検査する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "終わらない・どれかが一致しない時に記録される" }
# }
func test_offline_match_same_seed_is_repeatable() -> void:
	if not _world_ready():
		return
	var first := _run_match(TEST_SEED)
	var second := _run_match(TEST_SEED)
	check(first["finished"] and second["finished"], "どちらかの試合が上限 %d tick 内に終わらない" % MAX_TICKS)
	check(first["winner"] == second["winner"], "同じシードで勝者が一致しない")
	check(first["ranking"] == second["ranking"], "同じシードで順位が一致しない")
	check(first["ticks"] == second["ticks"], "同じシードで終了 tick が一致しない")
	check(first["trace"] == second["trace"], "同じシードで状態の要約（hash）が一致しない")

# {
#   "責務": { "test_keys_move_along_screen_axes": "前進キーと右キーの入力で、自分が画面の前方・右へ進み、yaw が画面の向きのまま返ることを検査する" },
#   "処理": [
#     "PlayerInput の move_vector と make_input で入力辞書を作る",
#     "向きごとに試合を作り、30 tick 進めて水平の移動の向きを調べる",
#     "rotation.y=yaw の Basis から求めた画面の前方（-Z）・右（+X）と比べる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "向きが違う時に記録される" }
# }
func test_keys_move_along_screen_axes() -> void:
	if not _world_ready():
		return
	var player_input = load("res://scripts/game/player_input.gd")
	for yaw in [0.0, 90.0, -135.0]:
		var view := Basis(Vector3.UP, deg_to_rad(yaw))
		for is_forward in [true, false]:
			var world = ClassDB.instantiate(WORLD_CLASS)
			world.call("start_offline", TEST_SEED, 0)
			var move: Vector2 = player_input.move_vector(is_forward, false, false, not is_forward)
			var input: Dictionary = player_input.make_input(move, yaw, 0.0, {}, {}, 0, 0)
			var before: Dictionary = world.call("get_self_state")
			for i in 30:
				world.call("step", input)
			var after: Dictionary = world.call("get_self_state")
			var moved := Vector3(after["pos_x"] - before["pos_x"], 0.0, after["pos_z"] - before["pos_z"])
			var want: Vector3 = view * (Vector3.FORWARD if is_forward else Vector3.RIGHT)
			check(moved.length() > 0.5 and moved.normalized().dot(want) > 0.99, "画面の%sへ進む（yaw %s・移動 %s）" % ["前" if is_forward else "右", yaw, moved])
			check(absf(angle_difference(float(after["yaw"]), deg_to_rad(yaw))) < 0.001, "yaw は画面の向きのまま（%s）" % yaw)

