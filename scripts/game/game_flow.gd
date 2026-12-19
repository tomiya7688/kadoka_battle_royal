# {
#   "責務": { "GameFlow": "試合の画面遷移（降下→探索→結果→再戦）と GameSource の受け渡しを担う。試合の中身は持たない" },
#   "フィールド": {
#     "_source": "試合に使う GameSource（BrWorld または BrNetClient）。未設定なら null",
#     "_phase": "現在の段階（PHASE_* の定数）",
#     "_mode": "起動時に決めた出どころの種類（offline / online）"
#   },
#   "処理": [
#     "main.gd から GameSource と出どころの種類を受け取る",
#     "降下・探索・結果の段階を順に進める",
#     "結果の後に再戦、または終了を選べるようにする",
#     "試合の中身（BrWorld の進行）は後の作業で接続する"
#   ],
#   "補足": [
#     "インターフェースの穴: BrWorld（W3-3）と BrNetClient（W4-8）は未実装のため、_source は null のまま動く",
#     "インターフェースの穴: 降下・探索の終了条件は BrWorld の結果シグナルで決める予定（未接続）",
#     "class_name は付けない（テストや scene から res:// パスで読む）"
#   ]
# }
extends Node3D

# 段階の定数（降下中・探索中・結果表示）
const PHASE_NONE := 0
const PHASE_DESCENT := 1
const PHASE_SEARCH := 2
const PHASE_RESULT := 3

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
