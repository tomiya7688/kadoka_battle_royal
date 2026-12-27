# {
#   "責務": { "MapEditorTest": "開発者用マップエディターのモデルと戦場の図の計算、保存と読み直しの往復を検査する" },
#   "処理": [
#     "MapEditorModel の追加・更新・削除と、マップの辞書との相互変換を検査する",
#     "BoxCanvas の縮尺・矩形・選択の計算を検査する",
#     "BrMapFile がある時だけ、保存の整形と読み直しの往復を検査する（無ければスキップ）"
#   ],
#   "補足": [
#     "テスト専用の値を使う。寸法・上限・刻みは未決のため、既定値として扱わない",
#     "BrMapFile が登録されていない環境（拡張が未読込み）ではその検査をスキップする"
#   ]
# }
extends "res://tests/test_case.gd"

# 編集モデルのスクリプト
const MapEditorModel := preload("res://tools/map_editor/map_editor_model.gd")
# 戦場の図のスクリプト
const BoxCanvas := preload("res://tools/map_editor/box_canvas.gd")
# 開発者用エディターの画面
const MAP_EDITOR_SCENE := "res://tools/map_editor/map_editor.tscn"

# {
#   "責務": { "_sample_box": "テスト専用の箱の辞書を作る" },
#   "処理": ["引数の値を項目に入れた辞書を返す"],
#   "引数": {
#     "id": "箱の識別子",
#     "x": "中心の x（cm）",
#     "z": "中心の z（cm）"
#   },
#   "戻り値": { "box": "BOX_KEYS の項目を持つ辞書" },
#   "副作用": {}
# }
func _sample_box(id: String, x: int, z: int) -> Dictionary:
	return {
		"id": id,
		"center_x": x,
		"center_z": z,
		"base_y": 0,
		"size_x": 200,
		"size_y": 300,
		"size_z": 100,
	}

# {
#   "責務": { "_sample_model": "テスト専用のヘッダーと箱を2つ入れたモデルを作る" },
#   "処理": ["ヘッダーを入れる", "箱「テスト箱A」「テスト箱B」を順に追加する"],
#   "引数": {},
#   "戻り値": { "model": "編集モデル" },
#   "副作用": {}
# }
func _sample_model() -> MapEditorModel:
	var model := MapEditorModel.new()
	model.set_header("test_map", "テスト用", {"min_x": -1000, "max_x": 1000, "min_z": -1000, "max_z": 1000}, 0)
	model.add_box(_sample_box("テスト箱A", 0, 0))
	model.add_box(_sample_box("テスト箱B", 500, -500))
	return model

# {
#   "責務": { "test_model_add_update_remove": "箱の追加・更新・削除が位置と順番を保つことを検査する" },
#   "処理": [
#     "2つ追加して順番を確かめる",
#     "先頭を更新し、位置が変わらないことを確かめる",
#     "先頭を消し、残りの順番を確かめる",
#     "範囲外や項目不足は失敗になることを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_model_add_update_remove() -> void:
	var model := _sample_model()
	check(model.box_count() == 2, "箱は2つ")
	check(model.get_box(0)["id"] == "テスト箱A", "先頭は箱A")
	check(model.update_box(0, _sample_box("更新箱", 10, 20)), "先頭は更新できる")
	check(model.get_box(0)["id"] == "更新箱", "更新後の先頭は更新箱")
	check(not model.update_box(5, _sample_box("範囲外", 0, 0)), "範囲外は更新できない")
	check(model.add_box({"id": "項目不足"}) == -1, "項目が足りない箱は追加されない")
	check(model.remove_box(0), "先頭は削除できる")
	check(model.box_count() == 1, "削除後は1つ")
	check(model.get_box(0)["id"] == "テスト箱B", "残りの順番は保たれる")
	check(not model.remove_box(3), "範囲外は削除できない")

# {
#   "責務": { "test_model_dict_round_trip": "マップの辞書への書き出しと、読み込みが同じ内容になることを検査する" },
#   "処理": [
#     "to_map_dict の項目名がマップファイルと同じことを確かめる",
#     "辞書を load_map_dict で読み直し、再び書き出すと同じになることを確かめる",
#     "読み込みで小数になった整数（200.0）も整数として扱うことを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_model_dict_round_trip() -> void:
	var model := _sample_model()
	var map: Dictionary = model.to_map_dict()
	check(map["format_version"] == 1, "形式の版は1")
	check(map["map_id"] == "test_map", "map_id が入る")
	check(map["boxes"].size() == 2, "箱の数が入る")

	var loaded := MapEditorModel.new()
	var as_float = JSON.parse_string(JSON.stringify(map))
	loaded.load_map_dict(as_float)
	check(loaded.to_map_dict() == map, "読み直すと同じ内容になる")
	check(typeof(loaded.get_box(0)["size_x"]) == TYPE_INT, "箱の寸法は整数になる")

# {
#   "責務": { "test_canvas_scale_and_pick": "戦場の図の縮尺と、クリックされた箱の選び方を検査する" },
#   "処理": [
#     "縦横の比の小さい方で縮尺が決まることを確かめる",
#     "範囲が空なら縮尺は 0 になることを確かめる",
#     "重なった箱は後ろに追加された方が選ばれることを確かめる",
#     "箱の外の点は -1 になることを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_canvas_scale_and_pick() -> void:
	var area := {"min_x": 0, "max_x": 1000, "min_z": 0, "max_z": 500}
	check(is_equal_approx(BoxCanvas.scale_for(area, Vector2(500, 500)), 0.5), "横に合わせた縮尺は 0.5")
	check(BoxCanvas.scale_for({}, Vector2(500, 500)) == 0.0, "範囲が無ければ縮尺は 0")

	var low := _sample_box("下の箱", 500, 250)
	var high := _sample_box("上の箱", 500, 250)
	var boxes: Array = [low, high]
	var view := Vector2(1000, 500)
	check(BoxCanvas.pick_index(boxes, area, view, Vector2(500, 250)) == 1, "重なりは後ろの箱（上に描いた方）が選ばれる")
	check(BoxCanvas.pick_index(boxes, area, view, Vector2(0, 0)) == -1, "箱の外は -1")

# {
#   "責務": { "test_save_and_reload_round_trip": "拡張がある時、保存の整形と読み直しが同じ内容になることを検査する" },
#   "処理": [
#     "BrMapFile が無ければスキップと表示する",
#     "モデルを JSON にして normalize し、ok であることを確かめる",
#     "整形した文字列を再び normalize しても同じ文字列になることを確かめる",
#     "不正な内容（箱の大きさが 0）は保存を拒否することを確かめる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される", "標準出力": "スキップ時に表示する" }
# }
func test_save_and_reload_round_trip() -> void:
	if not ClassDB.class_exists("BrMapFile"):
		print("skip map_editor_test: BrMapFile が無いため保存の往復は検査しない")
		return
	var bridge: Object = ClassDB.instantiate("BrMapFile")
	var model := _sample_model()
	var first: Dictionary = bridge.normalize(JSON.stringify(model.to_map_dict()))
	check(first["ok"] == true, "テスト箱は保存の検証を通る: %s" % first["error"])
	if first["ok"] != true:
		return
	var second: Dictionary = bridge.normalize(str(first["text"]))
	check(second["text"] == first["text"], "整形した文字列を読み直しても同じになる")

	var bad := _sample_model()
	var broken := _sample_box("寸法なし", 0, 0)
	broken["size_x"] = 0
	bad.update_box(0, broken)
	var rejected: Dictionary = bridge.normalize(JSON.stringify(bad.to_map_dict()))
	check(rejected["ok"] == false, "寸法が 0 の箱は保存を拒否する")
	check(str(rejected["error"]).begins_with("内容エラー"), "拒否の理由は内容エラー")

# {
#   "責務": { "test_editor_scene_builds": "開発者用エディターの画面が組み立てられ、読み込みに失敗しないことを検査する" },
#   "処理": [
#     "シーンを読み、インスタンスを作る",
#     "画面を組み立てる処理（_ready）を木に入れずに1度呼ぶ",
#     "作ったノードを解放する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_editor_scene_builds() -> void:
	var packed: PackedScene = load(MAP_EDITOR_SCENE)
	check(packed != null, "開発者用エディターのシーンが読める")
	if packed == null:
		return
	var editor = packed.instantiate()
	check(editor != null, "シーンからインスタンスを作れる")
	if editor == null:
		return
	editor._ready()
	check(editor.model != null, "モデルが作られる")
	editor.free()
