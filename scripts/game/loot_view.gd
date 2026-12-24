# {
#   "責務": { "LootView": "拾得物を種類別の色の小箱として表示する（表示のみで衝突は持たない。Godot の物理は使わない）" },
#   "処理": [
#     "拾得物の一覧を受け取り、1件ごとに小さな箱を作る",
#     "箱の色はアイテムIDから決める（color_for_item）"
#   ],
#   "フィールド": {
#     "ITEM_COLORS": "アイテムIDと表示色の対応（固定）",
#     "FALLBACK_COLOR": "未知のアイテムIDに使う色",
#     "MARKER_SIZE": "拾得物の箱の一辺の長さ（メートル）",
#     "_boxes": "拾得物の番号（id）から箱のノードへの対応。picked で該当の箱を消すのに使う"
#   },
#   "補足": [
#     "アイテムIDは文字列で固定（pistol・assault_rifle・shotgun・sniper、ammo_pistol・ammo_rifle・ammo_shotgun・ammo_sniper、bandage・medkit・shield_drink・booster、armor_light・armor_heavy）",
#     "class_name は付けない（--script 実行時に res:// パスで読み込むため）"
#   ]
# }
extends Node3D

# 拾得物の箱の一辺の長さ（メートル）
const MARKER_SIZE := 0.6
# 未知のアイテムIDに使う色（灰色）
const FALLBACK_COLOR := Color(0.5, 0.5, 0.5)
# アイテムIDと表示色の対応（種類ごとに色相をそろえる）
const ITEM_COLORS := {
	# 武器は暖色系
	"pistol": Color(0.95, 0.8, 0.3),
	"assault_rifle": Color(0.95, 0.55, 0.15),
	"shotgun": Color(0.9, 0.25, 0.2),
	"sniper": Color(0.7, 0.3, 0.9),
	# 弾薬は黄色系（明るさで区別）
	"ammo_pistol": Color(1.0, 0.95, 0.6),
	"ammo_rifle": Color(1.0, 0.9, 0.45),
	"ammo_shotgun": Color(1.0, 0.85, 0.3),
	"ammo_sniper": Color(0.95, 0.9, 0.75),
	# 回復は緑と青
	"bandage": Color(0.6, 0.95, 0.6),
	"medkit": Color(0.2, 0.8, 0.3),
	"shield_drink": Color(0.3, 0.6, 1.0),
	"booster": Color(0.3, 0.9, 0.95),
	# 防具は灰色系
	"armor_light": Color(0.75, 0.8, 0.85),
	"armor_heavy": Color(0.35, 0.4, 0.5),
}

# 表示中の拾得物の箱をまとめる親ノード
var _markers: Node3D = null
# 拾得物の番号（id）から箱のノードへの対応
var _boxes: Dictionary = {}

# {
#   "責務": { "show_loot": "拾得物の一覧を表示し直す" },
#   "処理": [
#     "前回の箱と対応表を消す",
#     "各拾得物の位置に、種類の色の箱を置く",
#     "拾得物に id があれば、その番号で箱を引けるように対応表に入れる"
#   ],
#   "引数": {
#     "spots": "拾得物の配列。各要素は { \"id\": int（任意）, \"item_id\": String, \"position\": Vector3 } の辞書（BrWorld.loot_spots の形）"
#   },
#   "戻り値": [],
#   "副作用": { "シーン": "子ノードを作り直す", "_boxes": "対応表を作り直す" }
# }
func show_loot(spots: Array) -> void:
	# 前回の表示を消す
	if _markers != null:
		_markers.queue_free()
	_markers = Node3D.new()
	add_child(_markers)
	_boxes.clear()

	for spot in spots:
		var item_id: String = spot["item_id"]
		var spot_position: Vector3 = spot["position"]
		var box := BoxMesh.new()
		box.size = Vector3.ONE * MARKER_SIZE
		var material := StandardMaterial3D.new()
		material.albedo_color = color_for_item(item_id)
		var instance := MeshInstance3D.new()
		instance.mesh = box
		instance.material_override = material
		# 箱の底が地面に触れるように、高さの半分だけ上げる
		instance.position = spot_position + Vector3(0, MARKER_SIZE * 0.5, 0)
		_markers.add_child(instance)
		if spot.has("id"):
			_boxes[int(spot["id"])] = instance

# {
#   "責務": { "remove_picked": "picked イベントの拾得物の箱を表示から消す" },
#   "処理": [
#     "種類が picked で pickup_id を持つ時だけ、その番号の箱を探す",
#     "箱があれば消して対応表から外す"
#   ],
#   "引数": {
#     "ev": "World の take_events が返した辞書（type・pickup_id を見る）"
#   },
#   "戻り値": { "removed": "箱を消した時は真" },
#   "副作用": { "シーン": "該当の箱を queue_free する", "_boxes": "該当の番号を外す" },
#   "エラー": { "pickup_id 無し": "何もせず偽を返す。呼び出し側は show_loot(loot_spots()) で表示を作り直す" },
#   "補足": ["現在の Rust 側の picked 辞書には pickup_id が無いため、実際に消えるのは pickup_id を足した後"]
# }
func remove_picked(ev: Dictionary) -> bool:
	if String(ev.get("type", "")) != "picked" or not ev.has("pickup_id"):
		return false
	var pickup_id := int(ev["pickup_id"])
	if not _boxes.has(pickup_id):
		return false
	var box: Node = _boxes[pickup_id]
	_boxes.erase(pickup_id)
	box.queue_free()
	return true

# {
#   "責務": { "color_for_item": "アイテムIDから表示色を返す（純粋な計算）" },
#   "処理": ["ITEM_COLORS にあればその色を返す", "無ければ FALLBACK_COLOR を返す"],
#   "引数": { "item_id": "アイテムID（文字列）" },
#   "戻り値": { "color": "表示色" },
#   "副作用": {}
# }
static func color_for_item(item_id: String) -> Color:
	# 固定表にあれば対応する色、無ければ灰色
	if ITEM_COLORS.has(item_id):
		return ITEM_COLORS[item_id]
	return FALLBACK_COLOR
