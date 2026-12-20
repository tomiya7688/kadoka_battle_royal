# {
#   "責務": { "Result": "結果画面。順位・撃破数・生存時間・与ダメージを表示し、再戦と終了の要求を外へ知らせる" },
#   "フィールド": {
#     "_result": "最後に受け取った結果の辞書",
#     "_rank_label": "順位の表示欄",
#     "_kills_label": "撃破数の表示欄",
#     "_survived_label": "生存時間の表示欄",
#     "_damage_label": "与ダメージの表示欄",
#     "_winner_label": "勝者の表示欄",
#     "_built": "部品を組み立て済みかどうか"
#   },
#   "処理": [
#     "_ready で部品を組み立て、受け取り済みの結果があれば表示する",
#     "show_result で結果を受け取り、表示を更新する",
#     "再戦・終了のボタンで rematch_requested・quit_requested を発火する"
#   ],
#   "補足": [
#     "結果辞書のキー: rank（順位）、kills（撃破数）、survived_s（生存秒）、damage_dealt（与ダメージ）、winner_id（勝者）",
#     "game_flow からの呼び出しは後の統合で行う（今は受け取って表示するだけ）"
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
# 部品を組み立て済みかどうか
var _built: bool = false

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
#     "result": "キー rank・kills・survived_s・damage_dealt・winner_id を持つ辞書。無いキーは 0 または空として扱う"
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
#   "責務": { "_build_ui": "結果画面の見た目（表示欄と再戦・終了ボタン）を組み立てる" },
#   "処理": ["縦に並べる箱を作る", "4項目と勝者の表示欄を置く", "再戦・終了ボタンを置く"],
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
	var rematch_button := Button.new()
	rematch_button.text = "再戦"
	rematch_button.pressed.connect(_on_rematch_pressed)
	buttons.add_child(rematch_button)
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
	# 順位は未接続の時（キーが無い時）は「-」にする（0 位と誤表示しないため）
	_rank_label.text = "順位: %d 位" % int(_result["rank"]) if _result.has("rank") else "順位: -"
	_kills_label.text = "撃破数: %d" % int(_result.get("kills", 0))
	_survived_label.text = "生存時間: %s" % format_time(float(_result.get("survived_s", 0.0)))
	_damage_label.text = "与ダメージ: %d" % int(_result.get("damage_dealt", 0))
	var winner = _result.get("winner_id", null)
	_winner_label.text = "勝者: %s" % ("-" if winner == null else str(winner))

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
