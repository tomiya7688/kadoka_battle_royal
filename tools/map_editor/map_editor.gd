# {
#   "責務": { "MapEditor": "開発者用マップエディターの画面を組み立て、箱の追加・更新・削除と、マップファイルの保存・読み込みを行う" },
#   "処理": [
#     "画面（入力欄・ボタン・箱の一覧・戦場の図）を _ready で作る",
#     "入力欄の整数を読み、MapEditorModel に入れる",
#     "保存は BrMapFile.normalize で検証と整形を済ませてから書く。エラーなら書かない",
#     "読み込みは BrMapFile.normalize を通したファイルだけを MapEditorModel に入れる"
#   ],
#   "フィールド": {
#     "model": "編集中の内容（MapEditorModel）",
#     "fields": "入力欄の名前と LineEdit の対応",
#     "selected": "選択中の箱の位置。無ければ -1"
#   },
#   "補足": [
#     "開発者用。配布ビルドには含めない（export_presets.cfg の exclude_filter で除外する）",
#     "寸法・上限・刻みは未決のため、入力欄に既定値を入れない。空や小数は保存前に止める",
#     "拡張（BrMapFile）が読み込まれていない時は、保存と読み込みを行わずに表示で知らせる"
#   ]
# }
extends Control

# 編集中の内容を持つモデル
const MapEditorModel := preload("res://tools/map_editor/map_editor_model.gd")
# 戦場の図のスクリプト
const BoxCanvas := preload("res://tools/map_editor/box_canvas.gd")

# 箱の入力欄の項目名（順番は画面の並び）
const BOX_FIELD_NAMES := ["id", "center_x", "center_z", "base_y", "size_x", "size_y", "size_z"]
# 戦場の範囲の入力欄の項目名
const BOUNDS_FIELD_NAMES := ["min_x", "max_x", "min_z", "max_z"]

# 編集中の内容
var model: MapEditorModel
# 入力欄の名前と LineEdit の対応
var fields: Dictionary = {}
# 選択中の箱の位置。無ければ -1
var selected: int = -1

# 戦場の図
var canvas
# 箱の一覧
var list: ItemList
# 表示欄（成功・失敗の説明）
var status: Label

# {
#   "責務": { "_ready": "モデルを作り、画面を組み立てて一覧を空の状態で表示する" },
#   "処理": ["MapEditorModel を作る", "_build_ui で画面を作る", "_refresh_views で表示を合わせる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "画面": "子ノードを作る" }
# }
func _ready() -> void:
	model = MapEditorModel.new()
	_build_ui()
	_refresh_views()

# {
#   "責務": { "_build_ui": "入力欄・ボタン・一覧・戦場の図を作って並べる" },
#   "処理": [
#     "左に入力欄と操作ボタン、右に戦場の図と一覧を置く",
#     "入力欄は fields に名前で登録する",
#     "ボタンの押下を各処理につなぐ"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "画面": "子ノードを追加する", "状態": "fields を作る" }
# }
func _build_ui() -> void:
	var root := HBoxContainer.new()
	root.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	add_child(root)

	var left := VBoxContainer.new()
	left.custom_minimum_size = Vector2(360, 0)
	root.add_child(left)

	_add_field_row(left, "path", "ファイルの場所（保存・読み込み）")
	_add_field_row(left, "map_id", "map_id")
	_add_field_row(left, "name", "name（表示名）")
	_add_field_row(left, "ground_y", "ground_y（cm）")
	for key in BOUNDS_FIELD_NAMES:
		_add_field_row(left, key, "bounds.%s（cm）" % key)

	left.add_child(HSeparator.new())
	for key in BOX_FIELD_NAMES:
		_add_field_row(left, key, "箱: %s" % key)

	var buttons := HBoxContainer.new()
	left.add_child(buttons)
	_add_button(buttons, "箱を置く", _on_add_pressed)
	_add_button(buttons, "選んだ箱を更新", _on_update_pressed)
	_add_button(buttons, "選んだ箱を消す", _on_remove_pressed)
	var file_buttons := HBoxContainer.new()
	left.add_child(file_buttons)
	_add_button(file_buttons, "保存", _on_save_pressed)
	_add_button(file_buttons, "読み込み", _on_load_pressed)

	status = Label.new()
	status.autowrap_mode = TextServer.AUTOWRAP_WORD
	left.add_child(status)

	var right := VBoxContainer.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	root.add_child(right)

	canvas = BoxCanvas.new()
	canvas.size_flags_vertical = Control.SIZE_EXPAND_FILL
	canvas.custom_minimum_size = Vector2(480, 360)
	canvas.box_picked.connect(_on_box_picked)
	right.add_child(canvas)

	list = ItemList.new()
	list.custom_minimum_size = Vector2(0, 160)
	list.item_selected.connect(_on_box_picked)
	right.add_child(list)

# {
#   "責務": { "_add_field_row": "名前つきの入力欄を1行（説明つき）で追加する" },
#   "処理": ["説明の Label と LineEdit を親に追加する", "LineEdit を fields に登録する"],
#   "引数": {
#     "parent": "追加先の親ノード",
#     "key": "入力欄の名前",
#     "caption": "画面に出す説明"
#   },
#   "戻り値": [],
#   "副作用": { "画面": "子ノードを追加する", "状態": "fields に登録する" }
# }
func _add_field_row(parent: Control, key: String, caption: String) -> void:
	var label := Label.new()
	label.text = caption
	parent.add_child(label)
	var edit := LineEdit.new()
	edit.placeholder_text = "（未入力）"
	parent.add_child(edit)
	fields[key] = edit

# {
#   "責務": { "_add_button": "ボタンを作って親に追加し、押下を処理につなぐ" },
#   "処理": ["Button を作り、ラベルを入れる", "pressed を callable につなぐ"],
#   "引数": {
#     "parent": "追加先の親ノード",
#     "caption": "ボタンの文字",
#     "callback": "押されたときに呼ぶ関数"
#   },
#   "戻り値": [],
#   "副作用": { "画面": "子ノードを追加する" }
# }
func _add_button(parent: Node, caption: String, callback: Callable) -> void:
	var button := Button.new()
	button.text = caption
	button.pressed.connect(callback)
	parent.add_child(button)

# {
#   "責務": { "_read_int": "入力欄の文字を整数として読む。整数でなければ null を返す" },
#   "処理": ["前後の空白を除く", "整数の形式か確かめる", "整数なら int を、違えば null を返す"],
#   "引数": { "key": "入力欄の名前" },
#   "戻り値": { "value": "読めた整数。空や小数などは null" },
#   "副作用": {}
# }
func _read_int(key: String) -> Variant:
	var text: String = fields[key].text.strip_edges()
	if not text.is_valid_int():
		return null
	return text.to_int()

# {
#   "責務": { "_read_text": "入力欄の文字を前後の空白を除いて返す" },
#   "処理": ["LineEdit の文字を strip_edges する"],
#   "引数": { "key": "入力欄の名前" },
#   "戻り値": { "text": "入力された文字" },
#   "副作用": {}
# }
func _read_text(key: String) -> String:
	return fields[key].text.strip_edges()

# {
#   "責務": { "_read_box": "箱の入力欄を読み、整数の箱の辞書にする" },
#   "処理": [
#     "id は空でない文字列として読む",
#     "他の項目は整数として読む。1つでも読めなければ説明を返す"
#   ],
#   "引数": {},
#   "戻り値": {
#     "box": "箱の辞書。失敗時は空",
#     "error": "失敗時の説明。成功時は空文字"
#   },
#   "副作用": {}
# }
func _read_box() -> Dictionary:
	var box := {}
	var id := _read_text("id")
	if id == "":
		return {"box": {}, "error": "id を入力してください"}
	box["id"] = id
	for key in BOX_FIELD_NAMES:
		if key == "id":
			continue
		var value = _read_int(key)
		if value == null:
			return {"box": {}, "error": "%s は整数で入力してください（小数は使えません）" % key}
		box[key] = value
	return {"box": box, "error": ""}

# {
#   "責務": { "_read_header": "マップのヘッダーの入力欄を読み、モデルに入れる" },
#   "処理": [
#     "map_id と name を文字列として読む",
#     "bounds の4項目と ground_y を整数として読む。1つでも読めなければ説明を返す",
#     "読めたら MapEditorModel.set_header で入れる"
#   ],
#   "引数": {},
#   "戻り値": { "error": "失敗時の説明。成功時は空文字" },
#   "副作用": { "状態": "成功時は model の header を置き換える" }
# }
func _read_header() -> String:
	var bounds := {}
	for key in BOUNDS_FIELD_NAMES:
		var value = _read_int(key)
		if value == null:
			return "bounds.%s は整数で入力してください" % key
		bounds[key] = value
	var ground_y = _read_int("ground_y")
	if ground_y == null:
		return "ground_y は整数で入力してください"
	model.set_header(_read_text("map_id"), _read_text("name"), bounds, ground_y)
	return ""

# {
#   "責務": { "_refresh_views": "モデルの内容を一覧と戦場の図に反映する" },
#   "処理": [
#     "一覧を空にして、箱の順に項目を入れる",
#     "戦場の図に箱の配列と範囲を渡して再描画する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "画面": "一覧と図を更新する" }
# }
func _refresh_views() -> void:
	list.clear()
	for i in model.box_count():
		var box: Dictionary = model.get_box(i)
		list.add_item("%s (x=%d, z=%d)" % [box["id"], box["center_x"], box["center_z"]])
	var bounds: Dictionary = model.header.get("bounds", {})
	canvas.boxes = model.boxes
	canvas.bounds = bounds
	canvas.selected = selected
	canvas.queue_redraw()

# {
#   "責務": { "_set_status": "表示欄に説明を出す" },
#   "処理": ["Label の文字を入れ替える"],
#   "引数": { "message": "表示する文字" },
#   "戻り値": [],
#   "副作用": { "画面": "表示欄の文字を変える" }
# }
func _set_status(message: String) -> void:
	status.text = message

# {
#   "責務": { "_fill_fields_from_box": "指定の箱の値を箱の入力欄に写す" },
#   "処理": ["箱の項目を入力欄の文字にする"],
#   "引数": { "index": "箱の位置" },
#   "戻り値": [],
#   "副作用": { "画面": "箱の入力欄の文字を変える" }
# }
func _fill_fields_from_box(index: int) -> void:
	var box: Dictionary = model.get_box(index)
	for key in BOX_FIELD_NAMES:
		fields[key].text = str(box.get(key, ""))

# {
#   "責務": { "_on_add_pressed": "箱の入力欄の値で箱を末尾に置く" },
#   "処理": ["入力を読む", "失敗なら説明を出して止める", "成功なら末尾に追加して表示を更新する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "状態": "model に箱を1つ足す", "画面": "一覧と図と表示欄を更新する" }
# }
func _on_add_pressed() -> void:
	var read := _read_box()
	if read["error"] != "":
		_set_status(read["error"])
		return
	selected = model.add_box(read["box"])
	_refresh_views()
	_set_status("箱を置きました（保存するまでファイルには書かれません）")

# {
#   "責務": { "_on_update_pressed": "選んでいる箱を入力欄の値で置き換える" },
#   "処理": ["箱が選ばれているか確かめる", "入力を読む", "成功なら同じ位置を置き換える"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "状態": "model の箱を1つ置き換える", "画面": "一覧と図と表示欄を更新する" }
# }
func _on_update_pressed() -> void:
	if selected < 0 or selected >= model.box_count():
		_set_status("先に箱を選んでください")
		return
	var read := _read_box()
	if read["error"] != "":
		_set_status(read["error"])
		return
	model.update_box(selected, read["box"])
	_refresh_views()
	_set_status("箱を更新しました")

# {
#   "責務": { "_on_remove_pressed": "選んでいる箱を消す" },
#   "処理": ["箱が選ばれているか確かめる", "削除して選択を外す", "表示を更新する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "状態": "model から箱を1つ取り除く", "画面": "一覧と図と表示欄を更新する" }
# }
func _on_remove_pressed() -> void:
	if selected < 0 or selected >= model.box_count():
		_set_status("先に箱を選んでください")
		return
	model.remove_box(selected)
	selected = -1
	_refresh_views()
	_set_status("箱を消しました")

# {
#   "責務": { "_on_box_picked": "一覧または図で選ばれた箱を選択中にし、入力欄に写す" },
#   "処理": ["位置が範囲内か確かめる", "選択を覚えて入力欄に写し、表示を更新する"],
#   "引数": { "index": "選ばれた箱の位置" },
#   "戻り値": [],
#   "副作用": { "状態": "selected を更新する", "画面": "入力欄と図と一覧を更新する" }
# }
func _on_box_picked(index: int) -> void:
	if index < 0 or index >= model.box_count():
		return
	selected = index
	_fill_fields_from_box(index)
	_refresh_views()

# {
#   "責務": { "_bridge": "BrMapFile を作る。拡張が無ければ空を返す" },
#   "処理": ["ClassDB に BrMapFile があるか確かめる", "あれば instantiate して返す", "無ければ表示で知らせて null を返す"],
#   "引数": {},
#   "戻り値": { "bridge": "BrMapFile の参照。拡張が無ければ null" },
#   "副作用": { "画面": "拡張が無いときは表示欄に説明を出す" }
# }
func _bridge() -> Object:
	if not ClassDB.class_exists("BrMapFile"):
		_set_status("拡張（br_gdext）が読み込まれていません。bash tools/build_ext.sh の後に起動してください")
		return null
	return ClassDB.instantiate("BrMapFile")

# {
#   "責務": { "_on_save_pressed": "編集中の内容を br_core で検証して整形し、ファイルに書く" },
#   "処理": [
#     "ヘッダーの入力を読み、失敗なら止める",
#     "保存先が空なら止める",
#     "モデルを JSON の文字列にして BrMapFile.normalize に渡す",
#     "検証に通ったら整形した文字列をファイルに書く。通らなければ書かない"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "ファイル": "成功時に保存先へ書く" },
#   "エラー": { "検証の失敗": "説明を表示欄に出し、ファイルは書かない", "書き込みの失敗": "説明を表示欄に出す" }
# }
func _on_save_pressed() -> void:
	var header_error := _read_header()
	if header_error != "":
		_set_status(header_error)
		return
	var path := _read_text("path")
	if path == "":
		_set_status("保存先のファイルの場所を入力してください")
		return
	var bridge := _bridge()
	if bridge == null:
		return
	var result: Dictionary = bridge.normalize(JSON.stringify(model.to_map_dict()))
	if not result["ok"]:
		_set_status(str(result["error"]))
		return
	var file := FileAccess.open(path, FileAccess.WRITE)
	if file == null:
		_set_status("保存できません（%s）" % error_string(FileAccess.get_open_error()))
		return
	file.store_string(str(result["text"]))
	file.close()
	_set_status("保存しました: %s" % path)

# {
#   "責務": { "_on_load_pressed": "ファイルを br_core で検証して読み、編集中の内容にする" },
#   "処理": [
#     "保存先の場所を確かめる",
#     "ファイルの文字列を BrMapFile.normalize に渡す",
#     "通ったら JSON として読み、モデルに入れて表示を更新する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "状態": "成功時は model を置き換える", "画面": "入力欄と図と一覧を更新する" },
#   "エラー": { "読めないファイル": "説明を表示欄に出し、編集中の内容は変えない" }
# }
func _on_load_pressed() -> void:
	var path := _read_text("path")
	if path == "" or not FileAccess.file_exists(path):
		_set_status("読み込めるファイルの場所を入力してください")
		return
	var bridge := _bridge()
	if bridge == null:
		return
	var result: Dictionary = bridge.normalize(FileAccess.get_file_as_string(path))
	if not result["ok"]:
		_set_status(str(result["error"]))
		return
	var parsed = JSON.parse_string(str(result["text"]))
	if typeof(parsed) != TYPE_DICTIONARY:
		_set_status("読み込めません: 辞書になっていません")
		return
	model.load_map_dict(parsed)
	selected = -1
	_show_header()
	_refresh_views()
	_set_status("読み込みました: %s" % path)

# {
#   "責務": { "_show_header": "モデルのヘッダーを入力欄に写す" },
#   "処理": ["map_id・name・ground_y・bounds の値を入力欄の文字にする"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "画面": "ヘッダーの入力欄の文字を変える" }
# }
func _show_header() -> void:
	var header: Dictionary = model.header
	fields["map_id"].text = str(header.get("map_id", ""))
	fields["name"].text = str(header.get("name", ""))
	fields["ground_y"].text = str(header.get("ground_y", ""))
	var bounds: Dictionary = header.get("bounds", {})
	for key in BOUNDS_FIELD_NAMES:
		fields[key].text = str(bounds.get(key, ""))
