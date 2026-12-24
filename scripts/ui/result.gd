# {
#   "責務": { "Result": "結果画面。順位・撃破数・生存時間・与ダメージを表示し、再戦と終了の要求を外へ知らせる" },
#   "フィールド": {
#     "_result": "最後に受け取った結果の辞書",
#     "_rank_label": "順位の表示欄",
#     "_kills_label": "撃破数の表示欄",
#     "_survived_label": "生存時間の表示欄",
#     "_damage_label": "与ダメージの表示欄",
#     "_winner_label": "勝者の表示欄（自分・他・不明のいずれかを出す）",
#     "_outcome_label": "勝利・脱落・不明（-）を大きく出す表示欄",
#     "_built": "部品を組み立て済みかどうか",
#     "_rematch_button": "再戦のボタン（_build_ui で作る）",
#     "_rematch_enabled": "再戦を押せるかどうか（既定は無効。offline の試合だけ真にする）"
#   },
#   "処理": [
#     "_ready で部品を組み立て、受け取り済みの結果があれば表示する",
#     "show_result で結果を受け取り、表示を更新する",
#     "再戦のボタンで rematch_requested を発火する（set_rematch_enabled で有効・無効を決める。既定は無効）",
#     "終了のボタンで quit_requested を発火する"
#   ],
#   "補足": [
#     "結果辞書のキー: self_won（自分が勝ったか）、eliminated（自分が脱落したか。無ければ脱落とみなす）、rank（順位）、total（参加人数）、kills（撃破数）、survived_s（生存秒）、damage_dealt（与ダメージ）、winner_id（勝者）",
#     "勝敗は self_won を優先する（true は勝利、false は脱落）。self_won が無い時は winner_id で判断し、それも無ければ不明（-）",
#     "勝者 ID の未確定は null と -1 のどちらも「不明」（net_client は勝者なしを -1 で渡すため）",
#     "game_flow は show_result の時に set_rematch_enabled を呼ぶ（offline のみ有効）"
#   ]
# }
extends Control

# 再戦を希望されたことを外へ知らせる
signal rematch_requested
# 終了を希望されたことを外へ知らせる
signal quit_requested

# 最後に受け取った結果の辞書
var _result: Dictionary = {}
# 順位の表示欄
var _rank_label: Label = null
# 撃破数の表示欄
var _kills_label: Label = null
# 生存時間の表示欄
var _survived_label: Label = null
# 与ダメージの表示欄
var _damage_label: Label = null
# 勝者の表示欄
var _winner_label: Label = null
# 勝利・脱落・不明（-）を大きく出す表示欄
var _outcome_label: Label = null
# 部品を組み立て済みかどうか
var _built: bool = false
# 再戦のボタン（_build_ui で作る）
var _rematch_button: Button = null
# 再戦を押せるかどうか（既定は無効。offline の試合だけ game_flow が真にする）
var _rematch_enabled: bool = false
# 自分のプレイヤー ID（game_flow の SELF_ID と同じ 0）
const SELF_ID := 0

# {
#   "責務": { "_ready": "結果画面の部品を組み立て、受け取り済みの結果を表示する" },
#   "処理": ["全画面に広げる", "部品を作る", "受け取り済みの結果があれば表示を更新する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "表示欄とボタンを追加する" }
# }
func _ready() -> void:
	# 親いっぱいに広げる
	set_anchors_preset(Control.PRESET_FULL_RECT)
	_build_ui()
	_refresh()

# {
#   "責務": { "show_result": "試合の結果を受け取り、画面に表示する" },
#   "処理": ["結果を保持する", "部品があれば表示を更新する"],
#   "引数": {
#     "result": "キー self_won・rank・total・kills・survived_s・damage_dealt・winner_id を持つ辞書。無いキーは 0 または空として扱う"
#   },
#   "戻り値": [],
#   "副作用": { "_result": "受け取った結果を保持する", "表示欄": "部品があれば文字を更新する" }
# }
func show_result(result: Dictionary) -> void:
	# 結果を保持する
	_result = result.duplicate()
	# 部品ができていれば表示を更新する（未完成なら _ready で表示する）
	if _built:
		_refresh()

# {
#   "責務": { "set_rematch_enabled": "再戦ボタンを押せるかどうかを決める（offline の試合だけ真にする）" },
#   "処理": ["_rematch_enabled を保持する", "部品があれば再戦ボタンの無効を反映する"],
#   "引数": {
#     "enabled": "真なら再戦ボタンを押せる。偽なら無効のまま"
#   },
#   "戻り値": [],
#   "副作用": { "_rematch_enabled": "受け取った値を保持する", "_rematch_button": "部品があれば無効の状態を書き換える" }
# }
func set_rematch_enabled(enabled: bool) -> void:
	# 有効・無効の値を保持する
	_rematch_enabled = enabled
	# 部品ができていれば、ボタンの無効を反映する
	if _rematch_button != null:
		_rematch_button.disabled = not _rematch_enabled

# {
#   "責務": { "_build_ui": "結果画面の見た目（表示欄と再戦・終了ボタン）を組み立てる" },
#   "処理": ["縦に並べる箱を作る", "4項目と勝者の表示欄を置く", "再戦ボタンを置く（_rematch_enabled が偽なら無効）", "終了ボタンを置く"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "部品を追加し、_built を真にする" }
# }
func _build_ui() -> void:
	# 中央に縦に並べる箱
	var box := VBoxContainer.new()
	box.set_anchors_preset(Control.PRESET_CENTER)
	box.custom_minimum_size = Vector2(420, 0)
	box.add_theme_constant_override("separation", 10)
	add_child(box)

	# 題名
	var title := Label.new()
	title.text = "結果"
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(title)

	# 勝利・脱落の大表示
	_outcome_label = Label.new()
	_outcome_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	_outcome_label.add_theme_font_size_override("font_size", 48)
	box.add_child(_outcome_label)

	# 表示欄を順に作る
	_rank_label = Label.new()
	box.add_child(_rank_label)
	_kills_label = Label.new()
	box.add_child(_kills_label)
	_survived_label = Label.new()
	box.add_child(_survived_label)
	_damage_label = Label.new()
	box.add_child(_damage_label)
	_winner_label = Label.new()
	box.add_child(_winner_label)

	# 再戦と終了のボタン
	var buttons := HBoxContainer.new()
	buttons.add_theme_constant_override("separation", 12)
	box.add_child(buttons)
	_rematch_button = Button.new()
	_rematch_button.text = "再戦"
	# offline の試合だけ押せる（既定は無効。set_rematch_enabled で決まる）
	_rematch_button.disabled = not _rematch_enabled
	_rematch_button.pressed.connect(_on_rematch_pressed)
	buttons.add_child(_rematch_button)
	var quit_button := Button.new()
	quit_button.text = "終了"
	quit_button.pressed.connect(_on_quit_pressed)
	buttons.add_child(quit_button)

	_built = true

# {
#   "責務": { "_refresh": "保持している結果を表示欄に反映する" },
#   "処理": ["各表示欄の文字を、結果の値から作る"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "表示欄": "文字を書き換える" }
# }
func _refresh() -> void:
	# 部品がまだ無ければ何もしない
	if not _built:
		return
	var winner = _result.get("winner_id", null)
	_outcome_label.text = outcome_text(_result)
	_rank_label.text = rank_text(_result.get("rank", 0), _result.get("total", 0))
	_kills_label.text = "撃破数: %d" % int(_result.get("kills", 0))
	_survived_label.text = "生存時間: %s" % format_time(float(_result.get("survived_s", 0.0)))
	_damage_label.text = "与ダメージ: %d" % int(_result.get("damage_dealt", 0))
	_winner_label.text = "勝者: %s" % winner_name(winner)

# {
#   "責務": { "outcome_text": "結果辞書から勝利・脱落・不明（-）の表示文字を作る（純粋計算）" },
#   "処理": [
#     "self_won の鍵があれば、true なら「勝利」にする",
#     "self_won の鍵が無ければ winner_id を見る。null または負の値（-1）は不明として「-」にする。自分の ID なら「勝利」にする",
#     "負けの時は、eliminated が false（自分が脱落していない）なら未確定の「-」にする。true または鍵が無い時は「脱落」にする"
#   ],
#   "引数": { "result": "結果辞書（self_won・winner_id・eliminated を見る）" },
#   "戻り値": { "text": "勝利・脱落・- のいずれか" },
#   "副作用": {}
# }
static func outcome_text(result: Dictionary) -> String:
	if result.has("self_won"):
		if bool(result["self_won"]):
			return "勝利"
	else:
		var winner = result.get("winner_id", null)
		if winner == null or int(winner) < 0:
			return "-"
		if int(winner) == SELF_ID:
			return "勝利"
	# 負けの時は、自分が脱落していた時だけ「脱落」にする（脱落していなければ未確定）
	if not bool(result.get("eliminated", true)):
		return "-"
	return "脱落"

# {
#   "責務": { "winner_name": "勝者 ID から勝者欄に出す名前を作る（純粋計算）" },
#   "処理": ["不明（null・-1）は「-」にする", "自分の ID なら「自分」、他なら「他のプレイヤー」にする"],
#   "引数": { "winner": "勝者 ID。null または -1 は不明" },
#   "戻り値": { "name": "自分・他のプレイヤー・- のいずれか" },
#   "副作用": {}
# }
static func winner_name(winner: Variant) -> String:
	if winner == null or int(winner) < 0:
		return "-"
	return "自分" if int(winner) == SELF_ID else "他のプレイヤー"

# {
#   "責務": { "rank_text": "順位と参加人数から「N位/総数」の表示文字を作る（純粋計算）" },
#   "処理": ["順位が無い（0 以下）時は「順位: -」にする", "参加人数が 0 以下の時は「順位: N位」にする", "それ以外は「順位: N位/総数」にする（設計書 9 節の形式）"],
#   "引数": {
#     "rank": "順位。0 以下は未接続とみなす",
#     "total": "参加人数。0 以下は不明とみなす"
#   },
#   "戻り値": { "text": "表示する文字列" },
#   "副作用": {}
# }
static func rank_text(rank: Variant, total: Variant) -> String:
	var r := int(rank)
	if r <= 0:
		return "順位: -"
	var t := int(total)
	if t <= 0:
		return "順位: %d位" % r
	return "順位: %d位/%d" % [r, t]

# {
#   "責務": { "format_time": "秒数を m:ss の文字列にする（純粋計算）" },
#   "処理": ["負の値は 0 とする", "小数を切り捨てて分と秒に分ける", "秒は 2 桁の 0 埋めにする"],
#   "引数": { "seconds": "生存秒" },
#   "戻り値": { "text": "m:ss 形式の文字列" },
#   "副作用": {}
# }
static func format_time(seconds: float) -> String:
	var total := maxi(0, int(floor(seconds)))
	return "%d:%02d" % [total / 60, total % 60]

# {
#   "責務": { "_on_rematch_pressed": "再戦ボタンの押下を rematch_requested として知らせる" },
#   "処理": ["rematch_requested を発火する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "rematch_requested": "シグナルを発火する" }
# }
func _on_rematch_pressed() -> void:
	rematch_requested.emit()

# {
#   "責務": { "_on_quit_pressed": "終了ボタンの押下を quit_requested として知らせる" },
#   "処理": ["quit_requested を発火する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "quit_requested": "シグナルを発火する" }
# }
func _on_quit_pressed() -> void:
	quit_requested.emit()
