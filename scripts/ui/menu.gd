# {
#   "責務": { "Menu": "開始画面。オフラインかオンラインかを選び、オンラインなら接続先アドレスとトークンファイルを受けて start_requested で main.gd に渡す" },
#   "フィールド": {
#     "_mode_option": "出どころの選択（オフライン / オンライン）",
#     "_address_edit": "接続先アドレス（host:port）の入力欄。既定 127.0.0.1:7777",
#     "_token_edit": "トークンファイルのパスの入力欄",
#     "_online_box": "オンラインの入力欄をまとめた箱。オンライン選択時だけ表示する",
#     "_error_label": "入力の誤りを表示する欄"
#   },
#   "処理": [
#     "_ready で入力欄と開始ボタンを組み立てる",
#     "オフライン・オンラインの選択で入力欄の表示を切り替える",
#     "開始ボタンで入力を検査し、正しければ start_requested を発火する"
#   ],
#   "補足": [
#     "シーン（menu.tscn）はルートに本スクリプトを付けるだけで、画面は _ready で作る",
#     "main.gd への接続は後の統合で行う（今は発火するだけ）"
#   ]
# }
extends Control

# 開始画面の選択結果を main.gd へ知らせるシグナル
# mode は "offline" か "online"。オフラインでは address と token_file は空文字
signal start_requested(mode: String, connect_address: String, token_file: String)

# 既定の接続先アドレス
const DEFAULT_ADDRESS := "127.0.0.1:7777"
# 出どころの選択肢（並びと mode の対応）
const MODE_KEYS := ["offline", "online"]

# 出どころを選ぶ欄
var _mode_option: OptionButton = null
# 接続先アドレスの入力欄
var _address_edit: LineEdit = null
# トークンファイルのパスの入力欄
var _token_edit: LineEdit = null
# オンラインの入力欄をまとめた箱
var _online_box: VBoxContainer = null
# 入力の誤りを表示する欄
var _error_label: Label = null

# {
#   "責務": { "_ready": "開始画面の部品を組み立て、初期状態を表示する" },
#   "処理": ["全画面に広げる", "部品を作る", "既定の選択（オフライン）で表示を合わせる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "入力欄とボタンを追加する" }
# }
func _ready() -> void:
	# 親いっぱいに広げる
	set_anchors_preset(Control.PRESET_FULL_RECT)
	_build_ui()
	_on_mode_selected(0)

# {
#   "責務": { "_build_ui": "開始画面の見た目（選択・入力欄・開始ボタン）を組み立てる" },
#   "処理": [
#     "縦に並べる箱を作る",
#     "タイトル・出どころの選択を置く",
#     "オンラインの入力欄（アドレス・トークンファイル）を箱にまとめる",
#     "エラー欄と開始ボタンを置く"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "部品を追加し、各変数に参照を保持する" }
# }
func _build_ui() -> void:
	# 中央に縦に並べる箱
	var box := VBoxContainer.new()
	box.set_anchors_preset(Control.PRESET_CENTER)
	box.custom_minimum_size = Vector2(480, 0)
	box.add_theme_constant_override("separation", 12)
	add_child(box)

	# 題名
	var title := Label.new()
	title.text = "バトルロワイヤル"
	title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	box.add_child(title)

	# 出どころの選択（オフライン / オンライン）
	_mode_option = OptionButton.new()
	_mode_option.add_item("オフライン", 0)
	_mode_option.add_item("オンライン（アドレス・トークンファイル）", 1)
	_mode_option.item_selected.connect(_on_mode_selected)
	box.add_child(_mode_option)

	# オンラインの入力欄をまとめる箱
	_online_box = VBoxContainer.new()
	_online_box.add_theme_constant_override("separation", 6)
	box.add_child(_online_box)

	var address_label := Label.new()
	address_label.text = "接続先アドレス（host:port）"
	_online_box.add_child(address_label)
	_address_edit = LineEdit.new()
	_address_edit.text = DEFAULT_ADDRESS
	_address_edit.placeholder_text = DEFAULT_ADDRESS
	_online_box.add_child(_address_edit)

	var token_label := Label.new()
	token_label.text = "トークンファイルのパス"
	_online_box.add_child(token_label)
	_token_edit = LineEdit.new()
	_token_edit.placeholder_text = "例: ./token.txt"
	_online_box.add_child(_token_edit)

	# 入力の誤りを出す欄（最初は空）
	_error_label = Label.new()
	_error_label.modulate = Color(1.0, 0.45, 0.45)
	box.add_child(_error_label)

	# 開始ボタン
	var start_button := Button.new()
	start_button.text = "開始"
	start_button.pressed.connect(_on_start_pressed)
	box.add_child(start_button)

# {
#   "責務": { "_on_mode_selected": "出どころの選択が変わった時に、オンラインの入力欄の表示を切り替える" },
#   "処理": ["選択が オンライン なら入力欄を表示し、そうでなければ隠す", "誤り表示を消す"],
#   "引数": { "index": "選ばれた項目の番号（0 = オフライン、1 = オンライン）" },
#   "戻り値": [],
#   "副作用": { "_online_box": "表示を切り替える", "_error_label": "文字を消す" }
# }
func _on_mode_selected(index: int) -> void:
	# オンラインの時だけ接続情報の入力欄を出す
	_online_box.visible = (index == 1)
	# 前の誤り表示は消す
	_error_label.text = ""

# {
#   "責務": { "_on_start_pressed": "開始ボタンで入力を検査し、正しければ start_requested を発火する" },
#   "処理": [
#     "オフラインならそのまま発火する",
#     "オンラインならアドレスとトークンファイルを検査する",
#     "誤りがあれば表示して発火しない"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "start_requested": "検査が通った時に発火する", "_error_label": "誤りを表示する" }
# }
func _on_start_pressed() -> void:
	var mode: String = MODE_KEYS[_mode_option.selected]
	if mode == "offline":
		start_requested.emit("offline", "", "")
		return
	# オンラインの入力を検査する
	var address := _address_edit.text.strip_edges()
	var token_file := _token_edit.text.strip_edges()
	var message := validate_address(address)
	if message == "" and token_file == "":
		message = "トークンファイルのパスを入力してください"
	if message != "":
		_error_label.text = message
		return
	_error_label.text = ""
	start_requested.emit("online", address, token_file)

# {
#   "責務": { "validate_address": "接続先アドレスが host:port の形で、ポートが 1〜65535 かを検査する（純粋計算）" },
#   "処理": [
#     "前後の空白を除く",
#     "最後の ':' で host と port に分ける",
#     "host が空でなく、port が 1〜65535 の整数なら問題なしとする"
#   ],
#   "引数": { "address": "入力されたアドレス文字列" },
#   "戻り値": { "message": "問題があれば日本語の説明、無ければ空文字" },
#   "副作用": {}
# }
static func validate_address(address: String) -> String:
	var text := address.strip_edges()
	var colon := text.rfind(":")
	if colon <= 0:
		return "接続先は host:port の形で入力してください"
	var port_text := text.substr(colon + 1)
	if not port_text.is_valid_int():
		return "ポート番号は数字で入力してください"
	var port := port_text.to_int()
	if port < 1 or port > 65535:
		return "ポート番号は 1〜65535 で入力してください"
	return ""
