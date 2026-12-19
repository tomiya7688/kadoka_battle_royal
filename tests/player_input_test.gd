# {
#   "責務": { "PlayerInputTest": "入力の純粋な計算（角度制限・視点・移動方向・辞書化・反動）を検査する" },
#   "処理": ["static 関数を直接呼び、期待値と比べる"]
# }
extends "res://tests/test_case.gd"

# 検査対象のスクリプト（class_name を使わず、res:// パスで読む）
const PlayerInput := preload("res://scripts/game/player_input.gd")

# {
#   "責務": { "test_clamp_pitch": "視線の上下が -89〜89 度に制限されることを検査する" },
#   "処理": ["範囲内・上限超え・下限超えの3件を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_clamp_pitch() -> void:
	# 範囲内はそのまま通す
	check(PlayerInput.clamp_pitch(30.0) == 30.0, "範囲内の pitch はそのまま")
	# 上限を超えたら 89 に丸める
	check(PlayerInput.clamp_pitch(120.0) == 89.0, "上限は 89")
	# 下限を超えたら -89 に丸める
	check(PlayerInput.clamp_pitch(-120.0) == -89.0, "下限は -89")

# {
#   "責務": { "test_wrap_yaw": "向きが -180〜180 度に折り返されることを検査する" },
#   "処理": ["範囲内・360超え・負の大きな値の3件を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_wrap_yaw() -> void:
	# 範囲内はそのまま
	check(is_equal_approx(PlayerInput.wrap_yaw(90.0), 90.0), "範囲内の yaw はそのまま")
	# 360 度を足した値は元に戻る
	check(is_equal_approx(PlayerInput.wrap_yaw(370.0), 10.0), "370 度は 10 度に折り返す")
	# 負の大きな値も範囲に入る
	check(is_equal_approx(PlayerInput.wrap_yaw(-190.0), 170.0), "-190 度は 170 度に折り返す")

# {
#   "責務": { "test_look_step": "マウス移動から視点が正しい向きに動き、制限されることを検査する" },
#   "処理": ["右・上への移動で yaw・pitch が期待どおり動くか検査する", "大きな移動で pitch が制限されるか検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_look_step() -> void:
	# 右へ10px動かすと yaw は減る（右へ回る）
	var right := PlayerInput.look_step(0.0, 0.0, Vector2(10.0, 0.0), 1.0)
	check(is_equal_approx(right.x, -10.0), "右移動で yaw が減る")
	check(is_equal_approx(right.y, 0.0), "横移動で pitch は変わらない")
	# 上へ10px動かすと pitch は増える（上を向く）
	var up := PlayerInput.look_step(0.0, 0.0, Vector2(0.0, -10.0), 1.0)
	check(is_equal_approx(up.y, 10.0), "上移動で pitch が増える")
	# 大きく動かしても pitch は 89 でとどまる
	var far := PlayerInput.look_step(0.0, 80.0, Vector2(0.0, -100.0), 1.0)
	check(far.y == 89.0, "pitch は 89 で制限される")

# {
#   "責務": { "test_move_vector": "WASD の押下から移動方向が作られ、斜めでも長さが1を超えないことを検査する" },
#   "処理": ["前・右の単独押し、斜め、同時押しの相殺を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_move_vector() -> void:
	# 前だけ押すと y が +1
	check(PlayerInput.move_vector(true, false, false, false) == Vector2(0.0, 1.0), "W で前")
	# 右だけ押すと x が +1
	check(PlayerInput.move_vector(false, false, false, true) == Vector2(1.0, 0.0), "D で右")
	# 斜めは長さを1にとどめる
	var diag := PlayerInput.move_vector(true, false, false, true)
	check(is_equal_approx(diag.length(), 1.0), "斜めの長さは1")
	# 左右同時押しは相殺される
	check(PlayerInput.move_vector(false, false, true, true) == Vector2.ZERO, "A と D は相殺")

# {
#   "責務": { "test_make_input_keys": "入力辞書が design.md の全キーを持ち、値が規定の型と範囲に収まることを検査する" },
#   "処理": ["押していない状態で全キーの有無と既定値を検査する", "押した状態で値が反映されることを検査する", "武器番号とホイールの丸めを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_make_input_keys() -> void:
	# 何も押していない状態
	var empty := PlayerInput.make_input(Vector2.ZERO, 0.0, 0.0, {}, {}, 0, 0)
	var keys := ["move", "yaw", "pitch", "dash", "jump", "crouch", "fire", "ads", "reload", "interact", "heal", "weapon_slot", "wheel"]
	for key in keys:
		check(empty.has(key), "入力辞書に %s がある" % key)
	check(empty["dash"] == false and empty["fire"] == false, "未押下の bool は false")
	check(empty["weapon_slot"] == 0 and empty["wheel"] == 0, "既定の武器番号とホイールは 0")

	# 押した状態が値に反映される
	var full := PlayerInput.make_input(Vector2(0.0, 1.0), 45.0, 10.0, {"dash": true, "fire": true}, {"jump": true, "heal": true}, 1, 3)
	check(full["dash"] == true and full["fire"] == true, "押している間の状態が入る")
	check(full["jump"] == true and full["heal"] == true, "押した瞬間の状態が入る")
	check(full["weapon_slot"] == 3 and full["wheel"] == 1, "武器番号とホイールが入る")

	# 範囲外の値は丸める
	var clamped := PlayerInput.make_input(Vector2.ZERO, 0.0, 200.0, {}, {}, 5, 12)
	check(clamped["pitch"] == 89.0, "辞書の pitch も制限される")
	check(clamped["weapon_slot"] == 9 and clamped["wheel"] == 1, "武器番号は 9、ホイールは 1 に丸める")

# {
#   "責務": { "test_weapon_slot_from_code": "数字キー 1〜9 だけが武器番号になることを検査する" },
#   "処理": ["KEY_1・KEY_9 と、数字以外（Space）を検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_weapon_slot_from_code() -> void:
	# 数字キーは番号に直す
	check(PlayerInput.weapon_slot_from_code(KEY_1) == 1, "KEY_1 は 1")
	check(PlayerInput.weapon_slot_from_code(KEY_9) == 9, "KEY_9 は 9")
	# 数字以外は 0
	check(PlayerInput.weapon_slot_from_code(KEY_SPACE) == 0, "Space は武器番号ではない")

# {
#   "責務": { "test_recoil": "反動が加算で上限を超えず、時間で0へ戻ることを検査する" },
#   "処理": ["上限での丸め、加算、時間による回復、0で止まることを検査する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_recoil() -> void:
	# 加算は上限でとどまる
	check(PlayerInput.kick_recoil(0.0, 100.0) == PlayerInput.RECOIL_MAX_DEG, "反動は上限でとどまる")
	# 加算は通常どおり効く
	check(is_equal_approx(PlayerInput.kick_recoil(1.0, 2.0), 3.0), "反動が加算される")
	# 時間で0へ戻る
	check(is_equal_approx(PlayerInput.decay_recoil(3.0, 0.1), 3.0 - PlayerInput.RECOIL_RECOVER_DEG_PER_SEC * 0.1), "反動が時間で戻る")
	# 0を超えて戻らない
	check(PlayerInput.decay_recoil(0.01, 10.0) == 0.0, "反動は 0 で止まる")
