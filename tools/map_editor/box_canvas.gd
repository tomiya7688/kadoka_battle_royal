# {
#   "責務": { "BoxCanvas": "戦場を真上から見た図に箱を描き、クリックで箱を選ぶ（表示と選択だけで、編集はしない）" },
#   "処理": [
#     "bounds を表示領域に収まるよう一様な倍率で縮尺する（表示のための倍率で、マップの値ではない）",
#     "箱を矩形として描き、選択中の箱を強調する",
#     "クリックされた点に含まれる箱を、描いた順の逆（手前側）から探して通知する"
#   ],
#   "フィールド": {
#     "boxes": "描く箱の辞書の配列（MapEditorModel の boxes と同じ）",
#     "bounds": "戦場の範囲（min_x・max_x・min_z・max_z の辞書）",
#     "selected": "選択中の箱の位置。無ければ -1"
#   },
#   "シグナル": { "box_picked": "箱がクリックされたとき、その位置を渡す" },
#   "補足": [
#     "座標の刻みは未決のため、クリックの位置を箱の座標にしない（配置はフォームの入力で行う）",
#     "class_name は付けない（--script 実行時に res:// パスで読み込むため）"
#   ]
# }
extends Control

# 箱を選んだことを知らせる信号（位置を渡す）
signal box_picked(index: int)

# 描く箱の辞書の配列
var boxes: Array[Dictionary] = []
# 戦場の範囲（cm）
var bounds: Dictionary = {}
# 選択中の箱の位置。無ければ -1
var selected: int = -1

# 背景と戦場の枠の色
const FRAME_COLOR := Color(0.2, 0.2, 0.2)
# 通常の箱の色
const BOX_COLOR := Color(0.55, 0.55, 0.6)
# 選択中の箱の色
const SELECTED_COLOR := Color(0.95, 0.6, 0.2)

# {
#   "責務": { "_gui_input": "マウスの左クリックを受け、クリックされた箱を選んで通知する" },
#   "処理": [
#     "左ボタンの押下だけを対象にする",
#     "pick_index で箱を探す",
#     "見つかったら selected を更新して box_picked を出し、再描画する"
#   ],
#   "引数": { "event": "入力イベント" },
#   "戻り値": [],
#   "副作用": { "状態": "selected を更新する", "信号": "box_picked を出す" }
# }
func _gui_input(event: InputEvent) -> void:
	var mouse := event as InputEventMouseButton
	if mouse == null or not mouse.pressed or mouse.button_index != MOUSE_BUTTON_LEFT:
		return
	var index := pick_index(boxes, bounds, size, mouse.position)
	if index < 0:
		return
	selected = index
	box_picked.emit(index)
	queue_redraw()

# {
#   "責務": { "_draw": "戦場の枠と箱を描く" },
#   "処理": [
#     "bounds から倍率と原点を求める",
#     "枠を描く",
#     "各箱を矩形で描き、選択中の箱は別の色にする"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "描画": "この Control の上に描く" }
# }
func _draw() -> void:
	var frame := Rect2(Vector2.ZERO, size)
	draw_rect(frame, FRAME_COLOR, false, 2.0)
	for i in boxes.size():
		var rect := box_rect_px(boxes[i], bounds, size)
		var color := SELECTED_COLOR if i == selected else BOX_COLOR
		draw_rect(rect, color, true)

# {
#   "責務": { "scale_for": "戦場の範囲を表示領域に収める一様な倍率（px / cm）を求める" },
#   "処理": ["横と縦の比の小さい方を採る", "範囲が空または領域が 0 なら 0 を返す"],
#   "引数": {
#     "area": "戦場の範囲（min_x・max_x・min_z・max_z）",
#     "view": "表示領域の大きさ（px）"
#   },
#   "戻り値": { "scale": "1 cm あたりの px。求められなければ 0" },
#   "副作用": {}
# }
static func scale_for(area: Dictionary, view: Vector2) -> float:
	var width := float(int(area.get("max_x", 0)) - int(area.get("min_x", 0)))
	var depth := float(int(area.get("max_z", 0)) - int(area.get("min_z", 0)))
	if width <= 0.0 or depth <= 0.0 or view.x <= 0.0 or view.y <= 0.0:
		return 0.0
	return minf(view.x / width, view.y / depth)

# {
#   "責務": { "box_rect_px": "箱を表示領域上の矩形（px）にする" },
#   "処理": [
#     "scale_for で倍率を求める",
#     "箱の中心と大きさを cm から px に直す（x は右へ、z は下へ）"
#   ],
#   "引数": {
#     "box": "箱の辞書（center_x・center_z・size_x・size_z を使う）",
#     "area": "戦場の範囲",
#     "view": "表示領域の大きさ（px）"
#   },
#   "戻り値": { "rect": "表示領域上の矩形（px）" },
#   "副作用": {}
# }
static func box_rect_px(box: Dictionary, area: Dictionary, view: Vector2) -> Rect2:
	var factor := scale_for(area, view)
	var origin_x := float(int(area.get("min_x", 0)))
	var origin_z := float(int(area.get("min_z", 0)))
	var width := float(int(box.get("size_x", 0))) * factor
	var depth := float(int(box.get("size_z", 0))) * factor
	var left := (float(int(box.get("center_x", 0))) - origin_x) * factor - width * 0.5
	var top := (float(int(box.get("center_z", 0))) - origin_z) * factor - depth * 0.5
	return Rect2(left, top, width, depth)

# {
#   "責務": { "pick_index": "表示上の点に含まれる箱の位置を、手前（後ろの箱）から探す" },
#   "処理": [
#     "箱を後ろから順に見て、矩形が点を含む最初のものを選ぶ",
#     "見つからなければ -1 を返す"
#   ],
#   "引数": {
#     "box_list": "箱の辞書の配列",
#     "area": "戦場の範囲",
#     "view": "表示領域の大きさ（px）",
#     "point": "クリックされた点（px）"
#   },
#   "戻り値": { "index": "見つかった箱の位置。無ければ -1" },
#   "副作用": {}
# }
static func pick_index(box_list: Array, area: Dictionary, view: Vector2, point: Vector2) -> int:
	for i in range(box_list.size() - 1, -1, -1):
		if box_rect_px(box_list[i], area, view).has_point(point):
			return i
	return -1
