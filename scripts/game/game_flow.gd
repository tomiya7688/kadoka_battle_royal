# {
#   "責務": { "GameFlow": "試合の画面遷移（降下→探索→結果→再戦）と GameSource の受け渡しを担う。試合の画面（HUD・拾得物・入力）を作り、オフラインの試合を 60Hz の tick で進め、試合イベントを振り分ける" },
#   "フィールド": {
#     "_source": "試合に使う GameSource（BrWorld または BrNetClient）。未設定なら null",
#     "_phase": "現在の段階（PHASE_* の定数）",
#     "_mode": "起動時に決めた出どころの種類（offline / online）",
#     "_hud": "撃破表示などを出す HUD（build_views で作る）",
#     "_loot_view": "拾得物の箱の表示（build_views で作る）",
#     "_input": "自分の入力を集める PlayerInput（build_views で作る）",
#     "_tick_acc": "tick に変換しきれていないフレーム時間の蓄積（秒）"
#   },
#   "処理": [
#     "main.gd から GameSource と出どころの種類を受け取る",
#     "降下・探索・結果の段階を順に進める",
#     "結果の後に再戦、または終了を選べるようにする",
#     "HUD・LootView・PlayerInput を作って子ノードにする（build_views）",
#     "毎フレーム advance_ticks で、offline かつ降下・探索中だけ 60Hz の tick を蓄積分だけ進める",
#     "毎フレーム source の take_events を取り出し、eliminated は HUD へ、picked は LootView へ流す（pump_events・dispatch_event）"
#   ],
#   "補足": [
#     "online は BrNetClient の poll と take_events で進むため、ここでは tick を進めない（従来どおり）",
#     "結果段階（PHASE_RESULT）に入ったら tick を進めず、蓄積も捨てる",
#     "未接続: 試合の終了を検知して結果段階へ移す（現状は show_result を呼ぶ者が無い）",
#     "未接続: 自分の状態（apply_state）、被弾方向（hit）、初期の拾得物一覧（show_loot）、順位（placement）",
#     "class_name は付けない（テストや scene から res:// パスで読む）"
#   ]
# }
extends Node3D

# 段階の定数（降下中・探索中・結果表示）
const PHASE_NONE := 0
const PHASE_DESCENT := 1
const PHASE_SEARCH := 2
const PHASE_RESULT := 3
# HUD のスクリプト（撃破表示などを描く）
const HUD_SCRIPT := preload("res://scripts/ui/hud.gd")
# 拾得物の表示のスクリプト
const LOOT_VIEW_SCRIPT := preload("res://scripts/game/loot_view.gd")
# 自分の入力を集める PlayerInput のシーン（視点と入力辞書を作る）
const PLAYER_SCENE := preload("res://scenes/player.tscn")
# 入力の補助（make_input を静的に使う）
const PLAYER_INPUT_SCRIPT := preload("res://scripts/game/player_input.gd")
# 試合の tick の周波数（Hz）。gdext 側の 1 tick と合わせる
const TICK_HZ := 60
# 1 tick の長さ（秒）
const TICK_DT := 1.0 / TICK_HZ
# 1 フレームに進める tick の上限（重い時に追いつこうとして固まらないため）
const MAX_TICKS_PER_FRAME := 8

# 画面遷移の通知（描画・HUD・後続の試合本体が接続する）
signal phase_changed(phase: int)
signal rematch_requested
signal quit_requested

# 試合に使う GameSource（BrWorld または BrNetClient）。未接続の間は null
var _source: Object = null
# 現在の段階
var _phase: int = PHASE_NONE
# 出どころの種類（offline / online）
var _mode: String = "offline"
# 撃破表示などを出す HUD（build_views で作る）
var _hud: Control = null
# 拾得物の箱の表示（build_views で作る）
var _loot_view: Node3D = null
# 自分の入力を集める PlayerInput（build_views で作る）
var _input: Node = null
# tick に変換しきれていないフレーム時間の蓄積（秒）
var _tick_acc: float = 0.0

# {
#   "責務": { "set_source": "試合に使う GameSource と出どころの種類を登録する" },
#   "処理": ["source を保持する", "mode を保持する"],
#   "引数": {
#     "source": "BrWorld または BrNetClient。まだ無い場合は null",
#     "mode": "offline または online"
#   },
#   "戻り値": [],
#   "副作用": { "_source": "登録された source を保持する", "_mode": "mode を保持する" }
# }
func set_source(source: Object, mode: String) -> void:
	# 登録された GameSource を保持する
	_source = source
	# 出どころの種類を保持する
	_mode = mode

# {
#   "責務": { "start_match": "試合を降下の段階から始める" },
#   "処理": ["降下の段階へ進める", "段階変更を通知する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_phase": "PHASE_DESCENT に変わる", "phase_changed": "シグナルを発火する" }
# }
func start_match() -> void:
	# 降下の段階へ移す
	_set_phase(PHASE_DESCENT)

# {
#   "責務": { "begin_search": "降下の後、探索の段階へ進める" },
#   "処理": ["探索の段階へ移す"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_phase": "PHASE_SEARCH に変わる", "phase_changed": "シグナルを発火する" }
# }
func begin_search() -> void:
	# 探索の段階へ移す
	_set_phase(PHASE_SEARCH)

# {
#   "責務": { "show_result": "試合の結果を表示する段階へ進める" },
#   "処理": ["結果の段階へ移す"],
#   "引数": { "result": "勝敗や順位をまとめた辞書（後続の試合本体が作る。現在は未使用）" },
#   "戻り値": [],
#   "副作用": { "_phase": "PHASE_RESULT に変わる", "phase_changed": "シグナルを発火する" }
# }
func show_result(_result: Dictionary) -> void:
	# 結果の段階へ移す
	_set_phase(PHASE_RESULT)

# {
#   "責務": { "request_rematch": "結果画面から再戦を要求する" },
#   "処理": ["rematch_requested を発火する", "降下の段階から試合を始め直す"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "rematch_requested": "シグナルを発火する", "_phase": "PHASE_DESCENT に戻る" }
# }
func request_rematch() -> void:
	# 再戦の要求を外へ知らせる
	rematch_requested.emit()
	# 降下の段階から始め直す
	start_match()

# {
#   "責務": { "request_quit": "試合を終えてアプリを閉じる要求を外へ知らせる" },
#   "処理": ["quit_requested を発火する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "quit_requested": "シグナルを発火する" }
# }
func request_quit() -> void:
	# 終了の要求を外へ知らせる（実際の終了は main.gd が行う）
	quit_requested.emit()

# {
#   "責務": { "get_phase": "現在の段階を返す" },
#   "処理": ["_phase をそのまま返す"],
#   "引数": {},
#   "戻り値": { "phase": "PHASE_* の定数のいずれか" },
#   "副作用": {}
# }
func get_phase() -> int:
	# 現在の段階
	return _phase

# {
#   "責務": { "get_mode": "出どころの種類を返す" },
#   "処理": ["_mode をそのまま返す"],
#   "引数": {},
#   "戻り値": { "mode": "offline または online" },
#   "副作用": {}
# }
func get_mode() -> String:
	# 出どころの種類
	return _mode

# {
#   "責務": { "_set_phase": "段階を変更し、変更があった時だけ通知する" },
#   "処理": ["同じ段階なら何もしない", "_phase を書き換える", "phase_changed を発火する"],
#   "引数": { "phase": "新しい段階（PHASE_* の定数）" },
#   "戻り値": [],
#   "副作用": { "_phase": "変更する", "phase_changed": "変更時に発火する" }
# }
func _set_phase(phase: int) -> void:
	# 同じ段階への変更は通知しない
	if _phase == phase:
		return
	_phase = phase
	phase_changed.emit(phase)

# {
#   "責務": { "_ready": "試合の画面（HUD・拾得物）を作って子ノードにする" },
#   "処理": ["build_views を呼ぶ"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "HUD を入れた CanvasLayer と LootView を追加する" }
# }
func _ready() -> void:
	build_views()

# {
#   "責務": { "build_views": "試合の画面に HUD・LootView・PlayerInput を作って追加する（作成済みなら何もしない）" },
#   "処理": [
#     "_hud が既にあれば何もしない",
#     "CanvasLayer を作り、その下に画面全体の HUD を置く（マウス入力は通さない）",
#     "LootView を作って子ノードにする",
#     "player.tscn を読み、PlayerInput を子ノードにする（視点と入力の収集）"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": {
#     "_hud": "HUD を作って保持する",
#     "_loot_view": "LootView を作って保持する",
#     "_input": "PlayerInput を作って保持する",
#     "子ノード": "CanvasLayer・LootView・PlayerInput を追加する"
#   }
# }
func build_views() -> void:
	# 2回目以降は作り直さない
	if _hud != null:
		return
	var layer := CanvasLayer.new()
	add_child(layer)
	_hud = HUD_SCRIPT.new()
	# 画面全体を覆い、マウス操作は受け取らない
	_hud.set_anchors_preset(Control.PRESET_FULL_RECT)
	_hud.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_hud)
	_loot_view = LOOT_VIEW_SCRIPT.new()
	add_child(_loot_view)
	# 自分の入力と視点を作る（キー・マウスは PlayerInput が溜める）
	_input = PLAYER_SCENE.instantiate()
	add_child(_input)

# {
#   "責務": { "advance_ticks": "offline の試合を、フレーム時間の蓄積に応じた回数だけ 1 tick ずつ進める" },
#   "処理": [
#     "試合を進められない（online・source 無し・step 無し・結果段階など）なら蓄積を捨てて戻る",
#     "delta を蓄積に足し、TICK_DT 以上の間、1 tick ずつ step を呼ぶ（1 フレーム最大 MAX_TICKS_PER_FRAME 回）",
#     "1 tick ごとに _read_input で入力辞書を作り、source の step に渡す",
#     "上限で打ち切ったら、残った蓄積は捨てる（追いつき続けて固まらないため）"
#   ],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": {
#     "_tick_acc": "蓄積を増減する",
#     "source": "step により試合が tick 分だけ進む",
#     "_input": "read_input により視点と溜めた入力を消費する"
#   },
#   "補足": ["step の後のイベントは、同じフレームの pump_events で取り出す"]
# }
func advance_ticks(delta: float) -> void:
	if not _can_step():
		_tick_acc = 0.0
		return
	_tick_acc += delta
	var steps := 0
	while _tick_acc >= TICK_DT and steps < MAX_TICKS_PER_FRAME:
		var input: Dictionary = _read_input(TICK_DT)
		_source.call("step", input)
		_tick_acc -= TICK_DT
		steps += 1
	# 上限で止まった時は蓄積を捨てる
	if _tick_acc >= TICK_DT:
		_tick_acc = 0.0

# {
#   "責務": { "_can_step": "今のフレームで試合を 1 tick 進めてよいかを判定する" },
#   "処理": [
#     "出どころが offline で source があり、step を持つことを確かめる",
#     "段階が降下中または探索中であることを確かめる（結果段階では進めない）"
#   ],
#   "引数": {},
#   "戻り値": { "ok": "進めてよければ真" },
#   "副作用": {}
# }
func _can_step() -> bool:
	if _mode != "offline" or _source == null or not _source.has_method("step"):
		return false
	return _phase == PHASE_DESCENT or _phase == PHASE_SEARCH

# {
#   "責務": { "_read_input": "1 tick 分の入力辞書を作る（PlayerInput があれば視点と溜めた入力から、無ければ空の入力から）" },
#   "処理": [
#     "_input があれば read_input(delta) の結果を返す",
#     "無ければ PlayerInput.make_input で、移動・押下の無い入力を作って返す"
#   ],
#   "引数": { "delta": "この tick の長さ（秒）" },
#   "戻り値": { "input": "入力辞書（player_input.gd の make_input の形）" },
#   "副作用": { "_input": "あれば視点と溜めた入力を消費する" }
# }
func _read_input(delta: float) -> Dictionary:
	if _input != null and _input.has_method("read_input"):
		return _input.call("read_input", delta)
	return PLAYER_INPUT_SCRIPT.make_input(Vector2.ZERO, 0.0, 0.0, {}, {}, 0, 0)

# {
#   "責務": { "_process": "毎フレーム、試合を tick 分だけ進め、試合のイベントを取り出して表示へ振り分ける" },
#   "処理": ["advance_ticks で試合を進める", "pump_events で取り出したイベントを振り分ける"],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": { "試合": "offline の降下・探索中は tick が進む", "HUD・LootView": "振り分けたイベントの分だけ表示が変わる" }
# }
func _process(delta: float) -> void:
	advance_ticks(delta)
	pump_events()

# {
#   "責務": { "pump_events": "GameSource の take_events を1回呼び、取り出したイベントを順に振り分ける" },
#   "処理": [
#     "_source が無い、または take_events を持たないなら何もしない",
#     "取り出した各イベントを dispatch_event に渡す"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "HUD・LootView": "イベントに応じて表示を変える", "source": "take_events により取り出したイベントは source から消える" },
#   "補足": ["take_events は取り出すと消えるため、試合の中でこの関数だけが呼ぶ"]
# }
func pump_events() -> void:
	if _source == null or not _source.has_method("take_events"):
		return
	var events: Array = _source.call("take_events")
	for ev in events:
		dispatch_event(ev)

# {
#   "責務": { "dispatch_event": "試合のイベント1件を、担当の表示へ振り分ける" },
#   "処理": [
#     "eliminated は HUD の apply_event に渡す（撃破表示）",
#     "picked は LootView の remove_picked に渡す（拾得物の箱を消す）",
#     "それ以外（hit など）は何もしない"
#   ],
#   "引数": { "ev": "take_events が返したイベントの辞書（type を持つ）" },
#   "戻り値": [],
#   "副作用": { "HUD": "撃破なら撃破表示が1件増える", "LootView": "拾われた箱が消える" },
#   "補足": [
#     "被弾（hit）は撃った者の位置から方向を求める必要があるため、ここでは振り分けない（未接続）",
#     "HUD の apply_event に渡す自分の ID は未接続のため -1 とする（hit にしか使わない）"
#   ]
# }
func dispatch_event(ev: Dictionary) -> void:
	match String(ev.get("type", "")):
		"eliminated":
			if _hud != null:
				_hud.apply_event(ev, -1)
		"picked":
			if _loot_view != null:
				_loot_view.remove_picked(ev)
