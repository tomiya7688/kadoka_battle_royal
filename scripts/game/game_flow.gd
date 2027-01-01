# {
#   "責務": { "GameFlow": "試合の画面遷移（降下→探索→結果→再戦）と GameSource の受け渡しを担う。試合の画面（HUD・拾得物・入力）を作り、オフラインの試合を 60Hz の tick で進め、試合イベントを振り分ける" },
#   "フィールド": {
#     "_source": "試合に使う GameSource（BrWorld または BrNetClient）。未設定なら null",
#     "_phase": "現在の段階（PHASE_* の定数）",
#     "_mode": "起動時に決めた出どころの種類（offline / online）",
#     "_hud": "撃破表示などを出す HUD（build_views で作る）",
#     "_loot_view": "拾得物の箱の表示（build_views で作る）",
#     "_input_source": "自分の入力を集める PlayerInput（build_views で作る）",
#     "_tick_acc": "tick に変換しきれていないフレーム時間の蓄積（秒）",
#     "_self_out_s": "自分が脱落した時点の試合経過秒（未脱落は -1）",
#     "_self_rank": "自分が脱落した時の順位（脱落イベントの placement。offline のイベントには無いため -1）",
#     "_online_over": "online の match イベントが結果（phase 2）を知らせたか",
#     "_match_winner": "online の結果の match イベントの勝者 ID（不明は -1）"
#   },
#   "処理": [
#     "main.gd から GameSource と出どころの種類を受け取る",
#     "降下・探索・結果の段階を順に進める",
#     "結果の後に再戦、または終了を選べるようにする",
#     "HUD・LootView・PlayerInput を作って子ノードにする（build_views）",
#     "毎フレーム advance_ticks で、降下・探索中だけ 60Hz の蓄積分を処理する（offline は tick を進め、online は入力を送る）",
#     "毎フレーム source の take_events を取り出し、eliminated は HUD へ、picked は LootView へ流す（pump_events・dispatch_event）",
#     "毎フレーム offline の試合の get_self_state を HUD の apply_state に渡す（_refresh_hud）",
#     "offline は自分の脱落か生存者1人以下、online は自分の脱落イベントか結果の match イベントで結果段階へ移し、ResultView の show_result に結果を渡す（_check_match_end）",
#     "start_match で source の loot_spots を LootView の show_loot に渡す（_show_initial_loot）",
#     "set_map で MapView に地形を読み込み、Minimap に環状道路の配置を渡す。毎フレーム _refresh_hud で Minimap に自分の状態を渡す"
#   ],
#   "補足": [
#     "online の接続と参加要求は main.gd が行い、参加の受理後に start_match が呼ばれる",
#     "online は BrNetClient の poll と take_events で進むため、ここでは tick を進めず、60Hz で入力を送る（advance_ticks）",
#     "結果段階（PHASE_RESULT）に入ったら tick を進めず、蓄積も捨てる",
#     "終了の判定は既存の値だけで行う。offline は get_self_state の alive・alive_count と tick、online は take_events の eliminated・match",
#     "被弾マーカー（hit で target が自分）は接続済み。dir と自分の yaw が取れた時は方向付き、取れない時は中央の赤い枠",
#     "未接続: online の初期の拾得物（BrNetClient に loot_spots もマップのシードの取得口も無い）、online の再戦（ボタンは無効のまま）",
#     "online の地形: main.gd が参加の受理後に map_info の seed と種類で set_map を呼ぶ（map_info が空なら呼ばない）",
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
# 地形の表示のスクリプト（BrMap から地形・建物・環状道路を作る）
const MAP_VIEW_SCRIPT := preload("res://scripts/game/map_view.gd")
# ミニマップのスクリプト（島の枠・安全地帯・自分・環状道路を描く）
const MINIMAP_SCRIPT := preload("res://scripts/ui/minimap.gd")
# ミニマップの一辺の大きさ（px）と画面の端からの余白（px）
const MINIMAP_SIZE := 200.0
const MINIMAP_MARGIN := 20.0
# 自分の入力を集める PlayerInput のシーン（視点と入力辞書を作る）
const PLAYER_SCENE := preload("res://scenes/player.tscn")
# 入力の補助（make_input を静的に使う）
const PLAYER_INPUT_SCRIPT := preload("res://scripts/game/player_input.gd")
# 結果画面のシーン（show_result で結果を出す）
const RESULT_SCENE := preload("res://scenes/result.tscn")
# 自分のプレイヤー ID（offline の BrWorld の SELF_ID＝world_bridge.rs の 0 と合わせる）
const SELF_ID := 0
# 入力フレームのボタンのビット（protocol.rs の Buttons と合わせる）。順に dash・jump・crouch・fire・ads
const INPUT_BUTTON_KEYS := ["dash", "jump", "crouch", "fire", "ads"]
# online の match イベントの phase のうち結果を表す値（net_client.rs の phase_index と合わせる）
const MATCH_PHASE_RESULT := 2
# BrNetClient の connection_state の接続済みの値（net_client.rs の STATE_CONNECTED と合わせる）
const NET_CONNECTED := 2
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
# 地形の表示（build_views で作る。set_map で読み込む）
var _map_view: Node3D = null
# ミニマップ（build_views で作る。set_map と _refresh_hud で値を渡す）
var _minimap: Control = null
# 自分の入力を集める PlayerInput（build_views で作る）
var _input_source: Node = null
# 結果画面（build_views で作る。result.gd の show_result で結果を出す）
var _result_view: Control = null
# tick に変換しきれていないフレーム時間の蓄積（秒）
var _tick_acc: float = 0.0
# 自分が撃破した人数（eliminated の killer が自分のもの）
var _kills: int = 0
# 自分が与えたダメージの合計（hit の shooter が自分のもの）
var _damage_dealt: float = 0.0
# 自分が脱落した時点の試合経過秒。脱落していなければ -1
var _self_out_s: float = -1.0
# 自分が脱落した時の順位（脱落イベントの placement。offline では入らない）。脱落していなければ -1
var _self_rank: int = -1
# online の match イベントが結果（phase 2）を知らせたか
var _online_over: bool = false
# online の結果の勝者 ID。不明は -1
var _match_winner: int = -1
# 試合開始時の参加人数（開始時の生存者数）。読めなければ 0 のまま
var _entrants: int = 0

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
#   "処理": ["前の試合の集計と終了の記録（撃破・与ダメ・脱落・順位・tick の蓄積・online の終了）を初期値に戻す", "参加人数を get_self_state の alive_count から控える（読めなければ 0）", "初期の拾得物を表示する", "降下の段階へ進める", "段階変更を通知する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_tick_acc": "0 に戻す", "_kills・_damage_dealt": "0 に戻す", "_self_out_s・_self_rank": "-1 に戻す", "_online_over・_match_winner": "初期値に戻す", "_entrants": "参加人数を控える", "LootView": "拾得物の箱を作る", "_phase": "PHASE_DESCENT に変わる", "phase_changed": "シグナルを発火する" }
# }
func start_match() -> void:
	# 前の試合の撃破数と与ダメージを消す
	_kills = 0
	_damage_dealt = 0.0
	# 前の試合の脱落時刻と順位を消す（未脱落の -1 に戻す）
	_self_out_s = -1.0
	_self_rank = -1
	# 前の試合の tick の蓄積を消す
	_tick_acc = 0.0
	# 前の試合の終了の記録を消す
	_online_over = false
	_match_winner = -1
	# 参加人数（開始時の生存者数）を控える。source が無ければ 0 のまま
	_entrants = 0
	if _source != null:
		var state: Dictionary = _source.call("get_self_state")
		_entrants = int(state.get("alive_count", 0))
	# 初期の拾得物を箱として出す
	_show_initial_loot()
	# 降下の段階へ移す
	_set_phase(PHASE_DESCENT)

# {
#   "責務": { "_show_initial_loot": "source の拾得物の一覧を LootView に渡して箱を出す" },
#   "処理": ["LootView があり source が loot_spots を持つ時だけ、その一覧を show_loot に渡す"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "LootView": "拾得物の箱を作り直す" },
#   "補足": ["offline（BrWorld）は loot_spots を持つ。online（BrNetClient）は持たないため、何も出さない"]
# }
func _show_initial_loot() -> void:
	if _loot_view == null or _source == null or not _source.has_method("loot_spots"):
		return
	_loot_view.show_loot(_source.call("loot_spots"))

# {
#   "責務": { "set_map": "指定のシードと地形の種類で地形を読み込み、ミニマップに環状道路の配置を渡す" },
#   "処理": [
#     "MapView が無ければ（build_views 前など）何もしない",
#     "MapView の load_map に seed と種類を渡して地形を作り直す",
#     "MapView の get_ring の結果を Minimap の set_ring に渡す（島では空で環状道路を消す）"
#   ],
#   "引数": {
#     "map_seed": "地形のシード（試合の seed と同じ値）",
#     "kind_code": "地形の種類の番号（0 は島、1 は環状道路）"
#   },
#   "戻り値": [],
#   "副作用": { "MapView": "地形の子ノードを作り直す", "Minimap": "環状道路の表示値を更新する" }
# }
func set_map(map_seed: int, kind_code: int) -> void:
	if _map_view == null:
		return
	_map_view.call("load_map", map_seed, kind_code)
	if _minimap != null:
		_minimap.call("set_ring", _map_view.call("get_ring"))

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
#   "責務": { "show_result": "試合の結果を表示する段階へ進め、結果画面に結果を渡す" },
#   "処理": [
#     "結果の段階へ移す（PHASE_RESULT。以後 tick は進まない）",
#     "結果画面があれば、結果を渡して表示する",
#     "再戦ボタンを、オフライン（_mode が offline）の時だけ有効にする"
#   ],
#   "引数": { "result": "result.gd の形の辞書（self_won・rank・total・kills・survived_s・damage_dealt・winner_id）。無いキーは結果画面が未接続として表示する" },
#   "戻り値": [],
#   "副作用": { "_phase": "PHASE_RESULT に変わる", "phase_changed": "シグナルを発火する", "_result_view": "表示させる・再戦ボタンの有効が変わる" }
# }
func show_result(result: Dictionary) -> void:
	# 結果の段階へ移す
	_set_phase(PHASE_RESULT)
	# 結果画面があれば結果を渡して表示する
	if _result_view != null:
		_result_view.call("show_result", result)
		# 再戦は offline の試合だけ有効にする（online の再戦は未対応）
		_result_view.call("set_rematch_enabled", _mode == "offline")
		_result_view.visible = true

# {
#   "責務": { "request_rematch": "結果画面から再戦を要求する（試合の作り直しは行わない）" },
#   "処理": ["rematch_requested を発火するだけにする", "start_match は呼ばない（終わった BrWorld のまま再開すると即終了するため）"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "rematch_requested": "シグナルを発火する" },
#   "補足": ["試合の作り直しの手順は main.gd の make_source にあり、固定シードのため GameFlow からは使えない。作り直しは main.gd 側の接続後の統合で行う"]
# }
func request_rematch() -> void:
	# 再戦の要求を外へ知らせる（作り直しは受け手が行う）
	rematch_requested.emit()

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
#   "責務": { "build_views": "試合の画面に HUD・MapView・Minimap・LootView・PlayerInput を作って追加する（作成済みなら何もしない）" },
#   "処理": [
#     "_hud が既にあれば何もしない",
#     "CanvasLayer を作り、その下に画面全体の HUD を置く（マウス入力は通さない）",
#     "MapView を作って子ノードにする（地形は set_map で読み込む）",
#     "Minimap を CanvasLayer の右下に置く（マウス入力は通さない）",
#     "LootView を作って子ノードにする",
#     "player.tscn を読み、PlayerInput を子ノードにする（視点と入力の収集）",
#     "result.tscn を読み、隠した状態で CanvasLayer に入れる（結果段階で表示する）"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": {
#     "_hud": "HUD を作って保持する",
#     "_loot_view": "LootView を作って保持する",
#     "_map_view": "MapView を作って保持する",
#     "_minimap": "Minimap を作って保持する",
#     "_input_source": "PlayerInput を作って保持する",
#     "_result_view": "結果画面を作って保持する（最初は非表示）",
#     "子ノード": "CanvasLayer・MapView・LootView・PlayerInput を追加する"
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
	# 地形の表示（地形の読み込みは set_map で行う）
	_map_view = MAP_VIEW_SCRIPT.new()
	add_child(_map_view)
	# ミニマップを右下に置く（マウス操作は受け取らない）
	_minimap = MINIMAP_SCRIPT.new()
	_minimap.set_anchors_preset(Control.PRESET_BOTTOM_RIGHT)
	_minimap.offset_left = -MINIMAP_SIZE - MINIMAP_MARGIN
	_minimap.offset_top = -MINIMAP_SIZE - MINIMAP_MARGIN
	_minimap.offset_right = -MINIMAP_MARGIN
	_minimap.offset_bottom = -MINIMAP_MARGIN
	_minimap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(_minimap)
	_loot_view = LOOT_VIEW_SCRIPT.new()
	add_child(_loot_view)
	# 自分の入力と視点を作る（キー・マウスは PlayerInput が溜める）
	_input_source = PLAYER_SCENE.instantiate()
	add_child(_input_source)
	# 結果画面は試合の結果段階まで隠しておく（HUD より前面に出す）
	_result_view = RESULT_SCENE.instantiate()
	_result_view.visible = false
	_result_view.quit_requested.connect(request_quit)
	# 結果画面の再戦の押下を、GameFlow の再戦の要求へつなぐ
	_result_view.rematch_requested.connect(request_rematch)
	layer.add_child(_result_view)

# {
#   "責務": { "advance_ticks": "フレーム時間の蓄積に応じた回数だけ、offline は試合を 1 tick 進め、online は 1 tick 分の入力を送る" },
#   "処理": [
#     "進めることも送ることもできない（source 無し・結果段階など）なら蓄積を捨てて戻る",
#     "delta を蓄積に足し、TICK_DT 以上の間、1 tick ずつ処理する（1 フレーム最大 MAX_TICKS_PER_FRAME 回）",
#     "1 tick ごとに _read_input で入力辞書を作り、offline は source の step に、online は _send_online_input に渡す",
#     "1 tick 処理するたびに pump_events で、その tick のイベントを振り分ける（生存時間を、脱落が起きた tick で求めるため）",
#     "1 tick 処理するたびに pump_events で、その tick のイベントを振り分ける（生存時間を、脱落が起きた tick で求めるため）",
#     "上限で打ち切ったら、残った蓄積は捨てる（追いつき続けて固まらないため）"
#   ],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": {
#     "_tick_acc": "蓄積を増減する",
#     "source": "offline は step で試合が進み、online は send_input で入力が送られる",
#     "_input_source": "read_input により視点と溜めた入力を消費する"
#   },
#   "補足": ["step の直後にその tick のイベントを pump_events で取り出す。フレーム末尾にまとめて取ると、同じフレームの別の tick の時刻になるため"]
# }
func advance_ticks(delta: float) -> void:
	var sending := _can_send_input()
	if not sending and not _can_step():
		_tick_acc = 0.0
		return
	_tick_acc += delta
	var steps := 0
	while _tick_acc >= TICK_DT and steps < MAX_TICKS_PER_FRAME:
		var input: Dictionary = _read_input(TICK_DT)
		if sending:
			_send_online_input(input)
		else:
			_source.call("step", input)
		# この tick で起きたイベントを、この tick の時刻で振り分ける
		pump_events()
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
#   "責務": { "_can_send_input": "今のフレームで online の入力を送ってよいかを判定する" },
#   "処理": [
#     "出どころが online で source が send_input を持つことを確かめる",
#     "source が connection_state を持つなら、接続済み（NET_CONNECTED）であることを確かめる",
#     "段階が降下中か探索中なら真"
#   ],
#   "引数": {},
#   "戻り値": { "ok": "送ってよければ真" },
#   "副作用": {},
#   "補足": ["参加の受理前は main.gd が start_match を呼ばないため、段階が PHASE_NONE で送らない"]
# }
func _can_send_input() -> bool:
	if _mode != "online" or _source == null or not _source.has_method("send_input"):
		return false
	# 未接続の間は送らない（入力も消費しない）
	if _source.has_method("connection_state") and int(_source.call("connection_state")) != NET_CONNECTED:
		return false
	return _phase == PHASE_DESCENT or _phase == PHASE_SEARCH

# {
#   "責務": { "_send_online_input": "入力辞書 1 tick 分を BrNetClient の send_input に渡す" },
#   "処理": [
#     "押されているボタンをビット（DASH=1, JUMP=2, CROUCH=4, FIRE=8, ADS=16）にまとめる",
#     "前後（move.y）・左右（move.x）・yaw・pitch とともに送る。座標系の変換は Rust 側が行う"
#   ],
#   "引数": { "input": "入力辞書（player_input.gd の make_input の形）" },
#   "戻り値": [],
#   "副作用": { "source": "入力が送られ、予測が進む" },
#   "補足": ["reload・interact・heal・weapon_slot・wheel は入力フレームに無いため送らない"]
# }
func _send_online_input(input: Dictionary) -> void:
	var buttons := 0
	for i in INPUT_BUTTON_KEYS.size():
		if bool(input.get(INPUT_BUTTON_KEYS[i], false)):
			buttons |= 1 << i
	var move: Vector2 = input.get("move", Vector2.ZERO)
	_source.call("send_input", move.y, move.x, float(input.get("yaw", 0.0)), float(input.get("pitch", 0.0)), buttons)

# {
#   "責務": { "_read_input": "1 tick 分の入力辞書を作る（PlayerInput があれば視点と溜めた入力から、無ければ空の入力から）" },
#   "処理": [
#     "_input_source があれば read_input(delta) の結果を返す",
#     "無ければ PlayerInput.make_input で、移動・押下の無い入力を作って返す"
#   ],
#   "引数": { "delta": "この tick の長さ（秒）" },
#   "戻り値": { "input": "入力辞書（player_input.gd の make_input の形）" },
#   "副作用": { "_input_source": "あれば視点と溜めた入力を消費する" }
# }
func _read_input(delta: float) -> Dictionary:
	if _input_source != null and _input_source.has_method("read_input"):
		return _input_source.call("read_input", delta)
	return PLAYER_INPUT_SCRIPT.make_input(Vector2.ZERO, 0.0, 0.0, {}, {}, 0, 0)

# {
#   "責務": { "_process": "毎フレーム、試合を tick 分だけ進め、イベントを振り分け、終了の検知と HUD の更新を行う" },
#   "処理": [
#     "advance_ticks で試合を進める",
#     "pump_events で取り出したイベントを振り分ける",
#     "_check_match_end で試合の終了を検知し、結果段階へ移す",
#     "_refresh_hud で自分の状態を HUD に渡す"
#   ],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": { "試合": "offline の降下・探索中は tick が進む", "HUD・LootView・結果画面": "振り分けたイベントや段階の分だけ表示が変わる" }
# }
func _process(delta: float) -> void:
	advance_ticks(delta)
	pump_events()
	_check_match_end()
	_refresh_hud()

# {
#   "責務": { "_check_match_end": "試合が終わったかを調べ、終わっていれば結果段階へ移して結果を渡す" },
#   "処理": [
#     "降下中・探索中でなければ何もしない",
#     "_match_over が真なら、結果の辞書を作って show_result に渡す"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_phase": "終わっていれば PHASE_RESULT に変わる", "結果画面": "表示される" }
# }
func _check_match_end() -> void:
	if _phase != PHASE_DESCENT and _phase != PHASE_SEARCH:
		return
	if _match_over():
		show_result(_build_result())

# {
#   "責務": { "_match_over": "自分が脱落した、または生存者が1人以下になったかを既存の状態から判定する" },
#   "処理": [
#     "online は、自分の脱落イベント（_self_out_s）か結果の match イベント（_online_over）を受けていれば真",
#     "offline は get_self_state の alive（自分の生存）と alive_count（生存者数）を読む",
#     "tick が 0 なら試合が始まっていないとみなして偽（開始失敗時の誤検知を防ぐ）",
#     "自分が脱落、または生存者数が 1 以下なら真"
#   ],
#   "引数": {},
#   "戻り値": { "over": "試合が終わっていれば真" },
#   "副作用": {},
#   "補足": ["勝敗判定は要件どおり『生存者が1人』または『プレイヤー脱落』", "online の get_self_state には alive が無いため、サーバーから届くイベントで判定する"]
# }
func _match_over() -> bool:
	if _mode == "online":
		return _online_over or _self_out_s >= 0.0
	if _source == null or not _source.has_method("get_self_state") or not _source.has_method("tick"):
		return false
	if int(_source.call("tick")) <= 0:
		return false
	var state: Dictionary = _source.call("get_self_state")
	var alive_count := int(state.get("alive_count", 0))
	return not bool(state.get("alive", false)) or alive_count <= 1

# {
#   "責務": { "_build_result": "自分の結果（勝者・脱落の有無・撃破数・生存時間・与ダメージ）を result.gd の形の辞書にする" },
#   "処理": [
#     "生存時間は、脱落していればその時点、生き残っていれば試合の経過秒にする",
#     "offline は生存者が1人で自分が生きていれば、online は結果の match の勝者が自分なら、勝ちにする",
#     "勝った時の winner_id は結果画面の「自分」を表す SELF_ID にする",
#     "確定した順位（_confirmed_rank。Rust の値）が取れた時だけ rank を入れる。取れなければ入れない"
#   ],
#   "引数": {},
#   "戻り値": { "result": "self_won（自分が勝った時 true、負けた時と不明な時 false）・eliminated（自分が脱落した時 true）・rank（Rust の確定順位が取れた時のみ）・total（参加人数が分かった時のみ）・kills・survived_s・damage_dealt・winner_id（勝った時のみ）を持つ辞書" },
#   "副作用": {},
#   "補足": ["順位は GDScript で推定せず、_confirmed_rank（Rust の placement）から取る", "勝者の ID は自分が勝った時だけ分かるため、負けた時は入れない", "総数は start_match で控えた参加人数を入れる", "勝敗は self_won で渡す（結果画面の「勝利」「脱落」の表示に使う）", "脱落したかは eliminated で渡す（脱落していない負けは結果画面で「-」にする）"]
# }
func _build_result() -> Dictionary:
	var state: Dictionary = _source.call("get_self_state")
	var won := bool(state.get("alive", false)) and int(state.get("alive_count", 0)) == 1
	# online は alive が無いため、サーバーが知らせた勝者と自分の ID を比べる
	if _mode == "online":
		won = _match_winner == _self_id()
	var survived := _self_out_s if _self_out_s >= 0.0 else _match_seconds()
	var result := {
		"self_won": won,
		"eliminated": _self_out_s >= 0.0,
		"kills": _kills,
		"survived_s": survived,
		"damage_dealt": int(round(_damage_dealt)),
	}
	# 参加人数が分かっていれば総数として入れる
	if _entrants > 0:
		result["total"] = _entrants
	if won:
		result["winner_id"] = SELF_ID
	# 確定した順位が取れた時だけ入れる（取れなければ結果画面は「順位: -」になる）
	var rank := _confirmed_rank()
	if rank > 0:
		result["rank"] = rank
	return result

# {
#   "責務": { "_match_seconds": "試合の経過秒を tick から求める" },
#   "処理": ["source の tick を 60Hz で割る（tick を持たない source は 0）"],
#   "引数": {},
#   "戻り値": { "seconds": "試合の経過秒" },
#   "副作用": {}
# }
func _match_seconds() -> float:
	if _source == null or not _source.has_method("tick"):
		return 0.0
	return float(int(_source.call("tick"))) * TICK_DT

# {
#   "責務": { "_refresh_hud": "自分の状態（HP・防具・位置・生存など）を HUD の apply_state に渡す" },
#   "処理": [
#     "HUD と source が揃い、段階が未開始でなければ get_self_state を読む",
#     "読んだ辞書を HUD の apply_state に渡す（HUD は無いキーの値を残す）"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "HUD": "表示する自分の状態が更新される", "Minimap": "自分の位置と向きが更新される" },
#   "補足": ["offline（BrWorld）も online（BrNetClient）も get_self_state を持つため、どちらの source でも渡す"]
# }
func _refresh_hud() -> void:
	if _hud == null or _source == null or _phase == PHASE_NONE:
		return
	if not _source.has_method("get_self_state"):
		return
	var state: Dictionary = _source.call("get_self_state")
	_hud.apply_state(state)
	# ミニマップにも自分の位置と向きを渡す（作られていれば）
	if _minimap != null:
		_minimap.call("apply_state", state)

# {
#   "責務": { "pump_events": "GameSource の take_events を1回呼び、取り出したイベントを順に振り分け、自分の脱落の順位を受け取る" },
#   "処理": [
#     "_source が無い、または take_events を持たないなら何もしない",
#     "取り出した各イベントを dispatch_event に渡す",
#     "自分が脱落したイベント、または結果の match イベントに placement（Rust が確定した順位）があれば、それを _self_rank に入れる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": {
#     "HUD・LootView": "イベントに応じて表示を変える",
#     "source": "take_events により取り出したイベントは source から消える",
#     "_self_rank": "自分が脱落、または結果になり placement があった時に順位を入れる（未確定の間は -1 のまま）"
#   },
#   "補足": ["take_events は取り出すと消えるため、試合の中でこの関数だけが呼ぶ", "順位は GDScript で推定しない（placement は BrNetClient の脱落イベントと結果の match イベントに入る。勝者は match の自分の行の placement で受け取る）"]
# }
func pump_events() -> void:
	if _source == null or not _source.has_method("take_events"):
		return
	var events: Array = _source.call("take_events")
	for ev in events:
		var item: Dictionary = ev
		dispatch_event(item)
		var kind := String(item.get("type", ""))
		var is_self_out := kind == "eliminated" and int(item.get("victim", -1)) == _self_id()
		var is_result := kind == "match"
		if _self_rank < 0 and (is_self_out or is_result):
			var placement := int(item.get("placement", -1))
			if placement > 0:
				_self_rank = placement

# {
#   "責務": { "_confirmed_rank": "自分の確定した順位を Rust の値から取る" },
#   "処理": [
#     "source が get_self_rank を持てば（offline の BrWorld）、その値を使う",
#     "その値が無い、または -1 なら、脱落イベントの placement（_self_rank）を使う",
#     "どちらも無ければ 0 を返す"
#   ],
#   "引数": {},
#   "戻り値": { "rank": "確定した順位（1 が優勝）。取れない時は 0" },
#   "副作用": {},
#   "補足": ["順位は GDScript で推定しない。取れない時は結果に rank を入れない（結果画面は「順位: -」）"]
# }
func _confirmed_rank() -> int:
	if _source != null and _source.has_method("get_self_rank"):
		var rank := int(_source.call("get_self_rank"))
		if rank > 0:
			return rank
	return _self_rank if _self_rank > 0 else 0

# {
#   "責務": { "dispatch_event": "試合のイベント1件を、担当の表示と結果の集計へ振り分ける" },
#   "処理": [
#     "eliminated は HUD の apply_event に渡す（撃破表示）。自分の撃破なら撃破数を増やし、自分の脱落なら経過秒を覚える",
#     "match は結果（phase 2）なら終了と勝者を覚える",
#     "hit は shooter が自分なら与ダメージに足す。target が自分なら被弾マーカーを出す（_show_hit_marker）",
#     "picked は LootView の remove_picked に渡す（拾得物の箱を消す）",
#     "それ以外は何もしない"
#   ],
#   "引数": { "ev": "take_events が返したイベントの辞書（type を持つ）" },
#   "戻り値": [],
#   "副作用": {
#     "HUD": "撃破なら撃破表示が1件増える。自分への被弾なら被弾マーカーが1件増える",
#     "LootView": "拾われた箱が消える",
#     "_kills": "自分の撃破なら増える",
#     "_damage_dealt": "自分の与ダメージなら増える",
#     "_self_out_s": "自分が脱落した時に経過秒を入れる",
#     "_self_rank": "自分が脱落し placement があった時に順位を入れる（pump_events）"
#   },
#   "補足": [
#     "hit イベントは dir（射手から被弾者へ向かう向き・8bit）を持つ。dir と自分の yaw が取れれば方向付きのマーカーになり、取れなければ中央の赤い枠になる",
#     "自分の ID は _self_id（offline は 0、online はサーバーが割り当てた player_id）"
#   ]
# }
func dispatch_event(ev: Dictionary) -> void:
	var self_id := _self_id()
	match String(ev.get("type", "")):
		"eliminated":
			if _hud != null:
				_hud.apply_event(ev, self_id)
			if int(ev.get("killer", -1)) == self_id:
				_kills += 1
			if int(ev.get("victim", -1)) == self_id and _self_out_s < 0.0:
				_self_out_s = _match_seconds()
		"hit":
			if int(ev.get("shooter", -1)) == self_id:
				_damage_dealt += float(ev.get("damage", 0.0))
			if int(ev.get("target", -1)) == self_id:
				_show_hit_marker(ev)
		"picked":
			if _loot_view != null:
				_loot_view.remove_picked(ev)
		"match":
			if int(ev.get("phase", -1)) == MATCH_PHASE_RESULT:
				_online_over = true
				_match_winner = int(ev.get("winner", -1))

# {
#   "責務": { "_self_id": "試合のイベントで自分を指す ID を返す" },
#   "処理": [
#     "online で get_self_state の player_id が 0 以上なら、その値",
#     "online で参加前は、どのイベントの ID とも一致しない -2（-1 は撃破者なしに使われるため避ける）",
#     "offline は SELF_ID"
#   ],
#   "引数": {},
#   "戻り値": { "id": "自分のプレイヤー ID" },
#   "副作用": {}
# }
func _self_id() -> int:
	if _mode != "online":
		return SELF_ID
	if _source == null or not _source.has_method("get_self_state"):
		return -2
	var state: Dictionary = _source.call("get_self_state")
	var id := int(state.get("player_id", -1))
	return id if id >= 0 else -2

# {
#   "責務": { "_show_hit_marker": "自分への被弾を HUD の被弾マーカーとして出す" },
#   "処理": [
#     "自分の yaw（ラジアン）と hit の dir から相対角度を求める（hit_relative_angle）",
#     "相対角度が求まれば show_hit_from に渡す",
#     "求まらなければ show_hit_center で中央の赤い枠を出す"
#   ],
#   "引数": { "ev": "target が自分の hit イベントの辞書" },
#   "戻り値": [],
#   "副作用": { "HUD": "被弾マーカーが1件増える" }
# }
func _show_hit_marker(ev: Dictionary) -> void:
	if _hud == null:
		return
	var rel := hit_relative_angle(ev, _self_yaw_rad())
	if is_nan(rel):
		_hud.show_hit_center()
	else:
		_hud.show_hit_from(rel)

# {
#   "責務": { "hit_relative_angle": "被弾者の視点から見た射手の方向の角度を求める（純粋な計算）" },
#   "処理": [
#     "ev に dir が無いか、自分の yaw が NAN なら NAN を返す",
#     "dir（8bit・射手から被弾者へ向かう水平の向き）をラジアンに戻し、被弾者から見た射手の向き off = -(sin aim, cos aim) を作る",
#     "自分の視点の前方 f = (-sin yaw, -cos yaw) と右 r = (cos yaw, -sin yaw) を作る",
#     "角度 = atan2(dot(off, r), dot(off, f))。時計回りが正・前方が 0・-PI〜PI"
#   ],
#   "引数": {
#     "ev": "hit イベントの辞書（dir は射手から被弾者へ向かう水平の向き・任意の 8bit 整数）",
#     "self_yaw_rad": "自分の向き（ラジアン）。PlayerInput が Node3D の rotation.y に入れる yaw。取れなければ NAN"
#   },
#   "戻り値": { "angle": "画面の前方を 0 とした射手の方向（ラジアン・時計回りが正・-PI〜PI）。求まらなければ NAN" },
#   "副作用": {},
#   "補足": [
#     "導出: dot(off,f)=cos(aim-yaw)、dot(off,r)=sin(yaw-aim) なので、結果は yaw - aim と一致する",
#     "検算: yaw 0 で dir 0 → 0、dir 64 → -PI/2、dir 192 → +PI/2。yaw PI/2 で dir 64 → 0",
#     "根拠1: get_self_state の yaw は画面の向き（player_input.gd と同じ系）で、br_core の向きとの変換は br_gdext が行う",
#     "根拠2: Rust の dir の向きは (x,z)=(sin dir, cos dir) なので、射手の向きはその逆",
#     "補足: br_core へ渡す向きは画面の向き＋180 度（flip_yaw_rad）で、dir は br_core の向きのまま届くため、この式は画面の向きを使う"
#   ]
# }
static func hit_relative_angle(ev: Dictionary, self_yaw_rad: float) -> float:
	if not ev.has("dir") or is_nan(self_yaw_rad):
		return NAN
	var aim_rad := float(int(ev["dir"])) * TAU / 256.0
	# 被弾者から見た射手の向き（世界座標）
	var off_x := -sin(aim_rad)
	var off_z := -cos(aim_rad)
	# 自分の視点の前方と右（世界座標）
	var fwd_x := -sin(self_yaw_rad)
	var fwd_z := -cos(self_yaw_rad)
	var right_x := cos(self_yaw_rad)
	var right_z := -sin(self_yaw_rad)
	return atan2(off_x * right_x + off_z * right_z, off_x * fwd_x + off_z * fwd_z)

# {
#   "責務": { "_self_yaw_rad": "source の get_self_state から自分の向きをラジアンで読む" },
#   "処理": [
#     "source が get_self_state を持ち、yaw キーがあれば読む",
#     "offline（BrWorld）の yaw はラジアン、online（BrNetClient）の yaw は度なので、度のときはラジアンに直す"
#   ],
#   "引数": {},
#   "戻り値": { "yaw": "自分の向き（ラジアン）。読めなければ NAN" },
#   "副作用": {}
# }
func _self_yaw_rad() -> float:
	if _source == null or not _source.has_method("get_self_state"):
		return NAN
	var state: Dictionary = _source.call("get_self_state")
	if not state.has("yaw"):
		return NAN
	var yaw := float(state["yaw"])
	return yaw if _mode == "offline" else deg_to_rad(yaw)
