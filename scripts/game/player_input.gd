# 入力の収集と一人称の視点を担当する（W3-5）。
#
# 入力辞書のキー一覧（design.md 6.3 の Input に対応。毎 tick に read_input が返す）:
#   "move"        : Vector2。x = 左右（D=+1, A=-1）、y = 前後（W=+1, S=-1）。斜めは長さ1に正規化
#   "yaw"         : float（度）。自分の向き（左右）。-180〜180 に折り返す
#   "pitch"       : float（度）。視線の上下。-89〜89 に制限。反動は含まない
#   "dash"        : bool。Shift を押している間
#   "jump"        : bool。Space を押した瞬間
#   "crouch"      : bool。Ctrl を押している間
#   "fire"        : bool。左クリックを押している間
#   "ads"         : bool。右クリックを押している間（design.md 6.3 の ADS）
#   "reload"      : bool。R を押した瞬間
#   "interact"    : bool。E を押した瞬間（拾得）
#   "heal"        : bool。Q を押した瞬間（回復使用。回復キーは Q とする）
#   "weapon_slot" : int。数字キー 1〜9 を押した瞬間の番号。無ければ 0
#   "wheel"       : int。マウスホイール上 +1、下 -1、無ければ 0
#
# 補足: 物理キー（physical keycode）で判定するので、キー配列が変わっても位置で決まる。
# 補足: マウスは既定で捕捉する。Esc で解放し、左クリックで再捕捉する。
# {
#   "責務": { "PlayerInput": "キー・マウスの状態を入力辞書にまとめ、一人称の視点（yaw・pitch・反動）を保持する" },
#   "フィールド": {
#     "_yaw": "自分の向き（度）",
#     "_pitch": "視線の上下（度、-89〜89）",
#     "_recoil": "反動による一時的な上向きのずれ（度）。時間とともに0に戻る",
#     "_mouse_delta": "前の tick から溜まったマウスの移動量（px）",
#     "_wheel_accum": "前の tick から溜まったホイールの回転数",
#     "_pressed_codes": "前の tick に押された物理キーコードの配列",
#     "_camera": "一人称カメラ（子の Camera3D）"
#   },
#   "処理": [
#     "マウス捕捉を開始する",
#     "イベントで移動量・ホイール・押下キーを溜める",
#     "read_input で溜めた値を消費し、入力辞書を作る",
#     "視点を Node3D（yaw）と Camera3D（pitch＋反動）に反映する"
#   ],
#   "補足": ["static 関数は純粋な計算だけを持ち、テストから直接呼べる"]
# }
extends Node3D

# 視線の上下の制限（度）
const PITCH_LIMIT_DEG := 89.0
# マウス1pxあたりの視点の回転量（度）
const MOUSE_SENSITIVITY_DEG_PER_PX := 0.1
# 反動が1秒あたりに戻る角度（度）
const RECOIL_RECOVER_DEG_PER_SEC := 12.0
# 反動の上限（度）
const RECOIL_MAX_DEG := 8.0
# 一人称カメラの高さ（m）。頭の高さ
const EYE_HEIGHT_M := 1.6

# 自分の向き（度）
var _yaw: float = 0.0
# 視線の上下（度）
var _pitch: float = 0.0
# 反動による一時的な上向きのずれ（度）
var _recoil: float = 0.0
# 前の tick から溜まったマウスの移動量（px）
var _mouse_delta: Vector2 = Vector2.ZERO
# 前の tick から溜まったホイールの回転数
var _wheel_accum: int = 0
# 前の tick に押された物理キーコード
var _pressed_codes: Array = []
# マウスを捕捉しているか
var _captured: bool = false
# 一人称カメラ
@onready var _camera: Camera3D = $Camera3D

# {
#   "責務": { "_ready": "起動時にマウスを捕捉し、視点を初期化する" },
#   "処理": ["マウスを捕捉する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "マウス": "表示を隠して捕捉する" }
# }
func _ready() -> void:
	# 起動直後はマウスを捕捉する
	set_captured(true)

# {
#   "責務": { "set_captured": "マウスの捕捉状態を切り替える" },
#   "処理": ["捕捉の有無に応じて Input.mouse_mode を変える", "内部の状態を保存する"],
#   "引数": { "on": "true なら捕捉する、false なら解放する" },
#   "戻り値": [],
#   "副作用": { "Input.mouse_mode": "捕捉・解放を切り替える" }
# }
func set_captured(on: bool) -> void:
	# 捕捉ならカーソルを隠して相対移動を受ける
	_captured = on
	if on:
		Input.mouse_mode = Input.MOUSE_MODE_CAPTURED
	else:
		Input.mouse_mode = Input.MOUSE_MODE_VISIBLE

# {
#   "責務": { "_unhandled_input": "マウス移動・ホイール・押下キーを次の read_input まで溜める" },
#   "処理": [
#     "Esc で捕捉を解放する",
#     "未捕捉時の左クリックで再捕捉する",
#     "捕捉中のマウス移動量を溜める",
#     "ホイールの回転を溜める",
#     "押した瞬間のキー（繰り返しを除く）を溜める"
#   ],
#   "引数": { "event": "Godot の入力イベント" },
#   "戻り値": [],
#   "副作用": { "_mouse_delta・_wheel_accum・_pressed_codes": "イベントに応じて溜める" }
# }
func _unhandled_input(event: InputEvent) -> void:
	# キーの押下（繰り返しを除く）
	if event is InputEventKey:
		var key_event := event as InputEventKey
		if key_event.pressed and not key_event.echo:
			# Esc は捕捉を解放する
			if key_event.keycode == KEY_ESCAPE:
				set_captured(false)
			else:
				_pressed_codes.append(key_event.physical_keycode)
	# マウスボタン（ホイールと再捕捉）
	elif event is InputEventMouseButton:
		var button_event := event as InputEventMouseButton
		if button_event.pressed:
			if button_event.button_index == MOUSE_BUTTON_WHEEL_UP:
				_wheel_accum += 1
			elif button_event.button_index == MOUSE_BUTTON_WHEEL_DOWN:
				_wheel_accum -= 1
			elif button_event.button_index == MOUSE_BUTTON_LEFT and not _captured:
				set_captured(true)
	# マウス移動は捕捉中だけ視点に使う
	elif event is InputEventMouseMotion and _captured:
		_mouse_delta += (event as InputEventMouseMotion).relative

# {
#   "責務": { "read_input": "現在の入力を入力辞書にまとめ、視点と反動を1 tick 分進める" },
#   "処理": [
#     "溜めたマウス移動量から視点（yaw・pitch）を更新する",
#     "WASD の押下から移動方向を作る",
#     "Shift・Ctrl・左右クリックの押下状態を読む",
#     "溜めたキー押下・ホイールを消費する",
#     "反動を時間で戻す",
#     "視点を Node3D と Camera3D に反映する",
#     "入力辞書を組み立てて返す"
#   ],
#   "引数": { "delta": "前回からの経過時間（秒）。反動の回復に使う" },
#   "戻り値": { "input": "design.md 6.3 の入力の形の辞書（キー一覧はファイル先頭を参照）" },
#   "副作用": {
#     "_yaw・_pitch・_recoil": "視点と反動を更新する",
#     "Node3D.rotation・Camera3D.rotation": "視点を反映する",
#     "溜めた入力": "消費してクリアする"
#   }
# }
func read_input(delta: float) -> Dictionary:
	# 溜めたマウス移動量で視点を進める
	var relative := _mouse_delta
	_mouse_delta = Vector2.ZERO
	var look := look_step(_yaw, _pitch, relative, MOUSE_SENSITIVITY_DEG_PER_PX)
	_yaw = look.x
	_pitch = look.y

	# 移動方向（WASD）
	var move := move_vector(
		Input.is_physical_key_pressed(KEY_W),
		Input.is_physical_key_pressed(KEY_S),
		Input.is_physical_key_pressed(KEY_A),
		Input.is_physical_key_pressed(KEY_D)
	)

	# 押している間の状態
	var held := {
		"dash": Input.is_physical_key_pressed(KEY_SHIFT),
		"crouch": Input.is_physical_key_pressed(KEY_CTRL),
		"fire": Input.is_mouse_button_pressed(MOUSE_BUTTON_LEFT),
		"ads": Input.is_mouse_button_pressed(MOUSE_BUTTON_RIGHT),
	}

	# 押した瞬間の状態は溜めたキーから作り、同時にクリアする
	var codes := _pressed_codes.duplicate()
	_pressed_codes.clear()
	var pressed := pressed_flags(codes)
	var weapon_slot := 0
	for code in codes:
		var slot := weapon_slot_from_code(code)
		if slot > 0:
			weapon_slot = slot

	# ホイールは溜めた分を消費する
	var wheel := _wheel_accum
	_wheel_accum = 0

	# 反動は時間で戻す
	_recoil = decay_recoil(_recoil, delta)
	_apply_view()

	return make_input(move, _yaw, _pitch, held, pressed, wheel, weapon_slot)

# {
#   "責務": { "kick": "撃った反動として視線を一時的に上へ跳ね上げる" },
#   "処理": ["反動の値を加算し、上限でとどめる"],
#   "引数": { "deg": "跳ね上げる角度（度）。正の値で上向き" },
#   "戻り値": [],
#   "副作用": { "_recoil": "反動を加算する" }
# }
func kick(deg: float) -> void:
	# 上限を超えないように加算する
	_recoil = kick_recoil(_recoil, deg)

# {
#   "責務": { "_apply_view": "保持している視点と反動を Node3D と Camera3D の回転に反映する" },
#   "処理": [
#     "自分の向きを Node3D の yaw に入れる",
#     "pitch に反動を足し、制限してからカメラに入れる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "Node3D.rotation・Camera3D.rotation": "回転を書き換える" }
# }
func _apply_view() -> void:
	# 向きは本体（Node3D）の Y 軸回転
	rotation.y = deg_to_rad(_yaw)
	# カメラが無いときは視点だけ保持する
	if _camera == null:
		return
	# 反動を足してから上下の制限をかける
	var view_pitch := clamp_pitch(_pitch + _recoil)
	_camera.rotation.x = deg_to_rad(view_pitch)

# {
#   "責務": { "clamp_pitch": "視線の上下を -89〜89 度に制限する" },
#   "処理": ["値を範囲内に丸める"],
#   "引数": { "pitch": "上下の角度（度）" },
#   "戻り値": { "pitch": "制限後の角度（度）" },
#   "エラー": { "NaN": "NaN は範囲内に丸められないため、呼び出し側で避ける" }
# }
static func clamp_pitch(pitch: float) -> float:
	# 上下の制限をかける
	return clampf(pitch, -PITCH_LIMIT_DEG, PITCH_LIMIT_DEG)

# {
#   "責務": { "wrap_yaw": "向きを -180〜180 度の範囲に折り返す" },
#   "処理": ["180 を足して 0〜360 に折り返し、180 を引く"],
#   "引数": { "yaw": "向き（度）。範囲外でもよい" },
#   "戻り値": { "yaw": "-180 以上 180 未満の角度（度）" }
# }
static func wrap_yaw(yaw: float) -> float:
	# 0〜360 の範囲に折り返してから中心を戻す
	return wrapf(yaw + 180.0, 0.0, 360.0) - 180.0

# {
#   "責務": { "look_step": "マウスの移動量から新しい yaw と pitch を計算する" },
#   "処理": [
#     "移動量に感度を掛け、右へ動かすと yaw が減るように加算する",
#     "上へ動かすと pitch が増えるように加算する",
#     "yaw を折り返し、pitch を制限する"
#   ],
#   "引数": {
#     "yaw": "現在の向き（度）",
#     "pitch": "現在の上下（度）",
#     "relative": "マウスの移動量（px）。x は右が正、y は下が正",
#     "sensitivity": "1px あたりの回転量（度）"
#   },
#   "戻り値": { "look": "Vector2。x に新しい yaw、y に新しい pitch（度）" }
# }
static func look_step(yaw: float, pitch: float, relative: Vector2, sensitivity: float) -> Vector2:
	# 右へ動かすと向きは右へ回る（yaw を減らす）
	var new_yaw := wrap_yaw(yaw - relative.x * sensitivity)
	# 上へ動かすと視線は上を向く（pitch を増やす）
	var new_pitch := clamp_pitch(pitch - relative.y * sensitivity)
	return Vector2(new_yaw, new_pitch)

# {
#   "責務": { "move_vector": "WASD の押下から移動方向を作る" },
#   "処理": [
#     "左右と前後の押下を -1・0・+1 にする",
#     "斜めは長さが1を超えるので正規化する"
#   ],
#   "引数": {
#     "forward": "W が押されているか",
#     "back": "S が押されているか",
#     "left": "A が押されているか",
#     "right": "D が押されているか"
#   },
#   "戻り値": { "move": "x は左右（右が+1）、y は前後（前が+1）の Vector2" }
# }
static func move_vector(forward: bool, back: bool, left: bool, right: bool) -> Vector2:
	# 押下を -1〜+1 の軸にする
	var x := (1.0 if right else 0.0) - (1.0 if left else 0.0)
	var y := (1.0 if forward else 0.0) - (1.0 if back else 0.0)
	var move := Vector2(x, y)
	# 斜めに押しても速くならないように長さを1にとどめる
	if move.length() > 1.0:
		move = move.normalized()
	return move

# {
#   "責務": { "make_input": "入力の値を design.md 6.3 の入力辞書にまとめる" },
#   "処理": [
#     "移動・視点をそのまま入れる",
#     "押している間の状態と押した瞬間の状態を、無い鍵は false として入れる",
#     "武器番号を 0〜9、ホイールを -1〜1 に丸める"
#   ],
#   "引数": {
#     "move": "移動方向（move_vector の戻り値）",
#     "yaw": "向き（度）",
#     "pitch": "上下（度）",
#     "held": "押している間の状態。キーは dash・crouch・fire・ads",
#     "pressed": "押した瞬間の状態。キーは jump・reload・interact・heal",
#     "wheel": "ホイールの回転数",
#     "weapon_slot": "押した数字キーの番号（無ければ 0）"
#   },
#   "戻り値": { "input": "入力辞書（キーはファイル先頭の一覧）" }
# }
static func make_input(move: Vector2, yaw: float, pitch: float, held: Dictionary, pressed: Dictionary, wheel: int, weapon_slot: int) -> Dictionary:
	# 無いキーは false として扱う
	return {
		"move": move,
		"yaw": yaw,
		"pitch": clamp_pitch(pitch),
		"dash": held.get("dash", false),
		"jump": pressed.get("jump", false),
		"crouch": held.get("crouch", false),
		"fire": held.get("fire", false),
		"ads": held.get("ads", false),
		"reload": pressed.get("reload", false),
		"interact": pressed.get("interact", false),
		"heal": pressed.get("heal", false),
		"weapon_slot": clampi(weapon_slot, 0, 9),
		"wheel": signi(wheel),
	}

# {
#   "責務": { "pressed_flags": "押した瞬間の物理キーコードから、押下フラグの辞書を作る" },
#   "処理": ["コードの配列に Space・R・E・Q が含まれるかを調べる"],
#   "引数": { "codes": "押した瞬間の物理キーコードの配列" },
#   "戻り値": { "flags": "jump・reload・interact・heal の bool 辞書" }
# }
static func pressed_flags(codes: Array) -> Dictionary:
	# 割り当てキーの有無を調べる
	return {
		"jump": codes.has(KEY_SPACE),
		"reload": codes.has(KEY_R),
		"interact": codes.has(KEY_E),
		"heal": codes.has(KEY_Q),
	}

# {
#   "責務": { "weapon_slot_from_code": "物理キーコードが数字キー 1〜9 なら番号を返す" },
#   "処理": ["KEY_1〜KEY_9 の範囲か調べ、番号に直す"],
#   "引数": { "code": "物理キーコード" },
#   "戻り値": { "slot": "1〜9。数字キーでなければ 0" }
# }
static func weapon_slot_from_code(code: int) -> int:
	# 数字キー以外は 0 を返す
	if code >= KEY_1 and code <= KEY_9:
		return code - KEY_1 + 1
	return 0

# {
#   "責務": { "decay_recoil": "反動を時間で0に向けて戻す" },
#   "処理": ["1秒あたりの回復量に経過時間を掛け、0 へ向けて移動する"],
#   "引数": {
#     "recoil": "現在の反動（度）",
#     "delta": "経過時間（秒）"
#   },
#   "戻り値": { "recoil": "回復後の反動（度）。0 を超えて戻らない" }
# }
static func decay_recoil(recoil: float, delta: float) -> float:
	# 0 へ向けて move_toward する
	return move_toward(recoil, 0.0, RECOIL_RECOVER_DEG_PER_SEC * delta)

# {
#   "責務": { "kick_recoil": "反動に角度を加え、上限でとどめる" },
#   "処理": ["加算し、0〜RECOIL_MAX_DEG の範囲に丸める"],
#   "引数": {
#     "recoil": "現在の反動（度）",
#     "deg": "加える角度（度）"
#   },
#   "戻り値": { "recoil": "加算後の反動（度）" }
# }
static func kick_recoil(recoil: float, deg: float) -> float:
	# 上限と下限で丸める
	return clampf(recoil + deg, 0.0, RECOIL_MAX_DEG)
