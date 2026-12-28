# {
#   "責務": { "MapEditorModel": "開発者用エディターの編集中のマップ（ヘッダーと建物の箱の並び）を保持する" },
#   "処理": [
#     "ヘッダー（map_id・name・bounds・ground_y）と箱の配列を持つ",
#     "箱の追加・更新・削除は配列の順番を保ったまま行う",
#     "マップの辞書（JSON に書ける形）との相互変換を行う"
#   ],
#   "フィールド": {
#     "header": "map_id・name・bounds・ground_y を持つ辞書。UI が入力された整数だけを入れる",
#     "boxes": "箱の辞書の配列。並び順がそのまま配置の順番になる"
#   },
#   "補足": [
#     "寸法・上限・刻みは未決のため、既定値を持たない。値はすべて利用者の入力から入る",
#     "検証（範囲・重複・上限）は br_core が保存時に行う。ここでは形式を解釈しない",
#     "class_name は付けない（--script 実行時に res:// パスで読み込むため）"
#   ]
# }
extends RefCounted

# 箱の辞書が必ず持つ項目名（順番は JSON の書き出しと同じ）
const BOX_KEYS := ["id", "center_x", "center_z", "base_y", "size_x", "size_y", "size_z"]

# 形式の版（br_core の FORMAT_VERSION と同じ値。エディターが書く版）
const FORMAT_VERSION := 1

# マップのヘッダー（map_id・name・bounds・ground_y）
var header: Dictionary = {}
# 建物の箱の辞書の配列（並び順が配置の順番）
var boxes: Array[Dictionary] = []

# {
#   "責務": { "reset": "編集中の内容を空にする" },
#   "処理": ["header を空の辞書にする", "boxes を空の配列にする"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "状態": "header と boxes を空にする" }
# }
func reset() -> void:
	header = {}
	boxes = []

# {
#   "責務": { "set_header": "マップのヘッダーを設定する" },
#   "処理": ["map_id・name・bounds・ground_y を header に入れる"],
#   "引数": {
#     "map_id": "マップの識別子（文字列）",
#     "name": "表示名（文字列）",
#     "bounds": "min_x・max_x・min_z・max_z を持つ整数の辞書",
#     "ground_y": "平らな地面の高さ（整数のセンチメートル）"
#   },
#   "戻り値": [],
#   "副作用": { "状態": "header を置き換える" }
# }
func set_header(map_id: String, display_name: String, bounds: Dictionary, ground_y: int) -> void:
	header = {
		"map_id": map_id,
		"name": display_name,
		"bounds": bounds.duplicate(),
		"ground_y": ground_y,
	}

# {
#   "責務": { "box_count": "箱の数を返す" },
#   "処理": ["boxes の要素数を返す"],
#   "引数": {},
#   "戻り値": { "count": "箱の数" },
#   "副作用": {}
# }
func box_count() -> int:
	return boxes.size()

# {
#   "責務": { "get_box": "指定の位置の箱の辞書の複製を返す" },
#   "処理": ["範囲内なら複製を返す", "範囲外なら空の辞書を返す"],
#   "引数": { "index": "箱の位置（0 から）" },
#   "戻り値": { "box": "箱の辞書の複製。範囲外は空" },
#   "副作用": {}
# }
func get_box(index: int) -> Dictionary:
	if index < 0 or index >= boxes.size():
		return {}
	return boxes[index].duplicate()

# {
#   "責務": { "add_box": "箱を末尾に追加する" },
#   "処理": ["必要な項目が揃っているか確かめる", "揃っていれば末尾に追加する"],
#   "引数": { "box": "BOX_KEYS の項目を持つ整数の辞書" },
#   "戻り値": { "index": "追加した位置。項目が足りなければ -1" },
#   "副作用": { "状態": "boxes の末尾に箱を1つ足す" }
# }
func add_box(box: Dictionary) -> int:
	if not _has_box_keys(box):
		return -1
	boxes.append(box.duplicate())
	return boxes.size() - 1

# {
#   "責務": { "update_box": "指定の位置の箱を置き換える（位置は変えない）" },
#   "処理": ["範囲と項目を確かめる", "揃っていれば同じ位置に入れ替える"],
#   "引数": {
#     "index": "箱の位置（0 から）",
#     "box": "BOX_KEYS の項目を持つ整数の辞書"
#   },
#   "戻り値": { "ok": "置き換えたら真。範囲外や項目不足は偽" },
#   "副作用": { "状態": "boxes の該当要素を置き換える" }
# }
func update_box(index: int, box: Dictionary) -> bool:
	if index < 0 or index >= boxes.size() or not _has_box_keys(box):
		return false
	boxes[index] = box.duplicate()
	return true

# {
#   "責務": { "remove_box": "指定の位置の箱を削除する" },
#   "処理": ["範囲内なら削除する。残りの箱は順番を保つ"],
#   "引数": { "index": "箱の位置（0 から）" },
#   "戻り値": { "ok": "削除したら真。範囲外は偽" },
#   "副作用": { "状態": "boxes から1つ取り除く" }
# }
func remove_box(index: int) -> bool:
	if index < 0 or index >= boxes.size():
		return false
	boxes.remove_at(index)
	return true

# {
#   "責務": { "to_map_dict": "編集中の内容を、マップファイルの項目と同じ名前の辞書にする" },
#   "処理": [
#     "format_version・header の項目・boxes を1つの辞書にまとめる",
#     "箱は並び順のまま入れる"
#   ],
#   "引数": {},
#   "戻り値": { "map": "マップファイルの形の辞書（値は整数と文字列だけ）" },
#   "副作用": {}
# }
func to_map_dict() -> Dictionary:
	var map := {"format_version": FORMAT_VERSION}
	for key in ["map_id", "name", "bounds", "ground_y"]:
		map[key] = header.get(key)
	var box_list: Array = []
	for box in boxes:
		box_list.append(box.duplicate())
	map["boxes"] = box_list
	return map

# {
#   "責務": { "load_map_dict": "br_core が検証したマップの辞書を編集中の内容にする" },
#   "処理": [
#     "JSON の読み込みで小数になった整数（例: 200.0）を整数に直す",
#     "header と boxes を置き換える"
#   ],
#   "引数": { "map": "JSON.parse_string で得た辞書（検証済みのマップファイル）" },
#   "戻り値": [],
#   "副作用": { "状態": "header と boxes を置き換える" },
#   "補足": ["形式の検証は保存と読み込みの経路で br_core が済ませている前提"]
# }
func load_map_dict(map: Dictionary) -> void:
	var bounds_in: Dictionary = map.get("bounds", {})
	var bounds := {}
	for key in ["min_x", "max_x", "min_z", "max_z"]:
		bounds[key] = int(bounds_in.get(key, 0))
	set_header(
		str(map.get("map_id", "")),
		str(map.get("name", "")),
		bounds,
		int(map.get("ground_y", 0))
	)
	boxes = []
	for raw in map.get("boxes", []):
		var box := {}
		for key in BOX_KEYS:
			box[key] = raw.get(key) if key == "id" else int(raw.get(key, 0))
		boxes.append(box)

# {
#   "責務": { "_has_box_keys": "箱の辞書が BOX_KEYS の項目を全て持つかを確かめる" },
#   "処理": ["BOX_KEYS を順に has で確かめる", "1つでも無ければ偽を返す"],
#   "引数": { "box": "確かめる箱の辞書" },
#   "戻り値": { "ok": "全て揃っていれば真" },
#   "副作用": {}
# }
func _has_box_keys(box: Dictionary) -> bool:
	for key in BOX_KEYS:
		if not box.has(key):
			return false
	return true
