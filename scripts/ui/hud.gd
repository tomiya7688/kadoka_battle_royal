# {
#   "責務": { "Hud": "自分の状態（HP・防具・弾・武器・生存者数・ストーム）と被弾方向マーカーを画面に描く" },
#   "処理": [
#     "apply_state で受け取った辞書から表示値を更新する",
#     "_draw で HP・防具・弾・武器・生存者数・ストーム・被弾マーカーを描く",
#     "被弾マーカーは一定時間で消える"
#   ],
#   "フィールド": {
#     "hp": "現在の HP",
#     "max_hp": "HP の上限",
#     "armor": "現在の防具値",
#     "max_armor": "防具の上限",
#     "ammo_mag": "弾倉の残弾",
#     "ammo_reserve": "予備弾",
#     "weapon_name": "装備中の武器名",
#     "alive_count": "生存者数",
#     "storm_stage": "現在のストーム段階（1〜6）",
#     "storm_next_sec": "次の縮小までの残り秒",
#     "_hits": "被弾マーカーの一覧（角度と残り秒。角度が NAN なら方向なしで、画面の縁の赤い枠を描く）"
#   },
#   "補足": [
#     "角度は自分の向きを 0 とし、時計回りが正（0 = 前方、PI/2 = 右）",
#     "描画だけを行い、ゲームの状態は変更しない",
#     "シーンに置かず、Control として直接生成しても動く"
#   ]
# }
extends Control

# 被弾マーカーの表示秒数（設計書 game-design.md の 0.8s に合わせる）
const HIT_MARKER_SECONDS := 0.8
# 方向が分からない被弾を出す時の、画面の縁の太さ（px）
const HIT_EDGE_PX := 24.0
# 画面端からマーカーまでの余白（px）
const EDGE_MARGIN := 48.0
# マーカーの大きさ（px）
const MARKER_SIZE := 14.0
# 撃破表示の表示秒数
const KILL_FEED_SECONDS := 4.0
# 撃破表示の同時表示件数（古いものから消す）
const KILL_FEED_MAX := 3

# 現在の HP
var hp := 0
# HP の上限
var max_hp := 100
# 現在の防具値
var armor := 0
# 防具の上限
var max_armor := 100
# 弾倉の残弾
var ammo_mag := 0
# 予備弾
var ammo_reserve := 0
# 装備中の武器名
var weapon_name := ""
# 生存者数
var alive_count := 0
# 現在のストーム段階（1〜6）
var storm_stage := 0
# 次の縮小までの残り秒
var storm_next_sec := 0.0
# 被弾マーカーの一覧。要素は {"angle": 角度, "left": 残り秒}
var _hits: Array[Dictionary] = []
# 撃破表示の一覧。要素は {"text": 表示文字列, "left": 残り秒}
var _feed: Array[Dictionary] = []

# {
#   "責務": { "apply_state": "自分の状態の辞書から表示値を更新する" },
#   "処理": [
#     "辞書に無いキーは現在の値を保つ",
#     "数値は int や float に変換して保持する",
#     "画面に出ている時だけ再描画を予約する"
#   ],
#   "引数": { "state": "get_self_state の形の辞書。キーは hp・max_hp・armor・max_armor・ammo_mag・ammo_reserve・weapon_name・alive_count・storm_stage・storm_next_sec" },
#   "戻り値": [],
#   "副作用": { "表示値": "フィールドを更新し、再描画を予約する" }
# }
func apply_state(state: Dictionary) -> void:
	# 辞書に無い項目は現在値を残す
	hp = int(state.get("hp", hp))
	max_hp = int(state.get("max_hp", max_hp))
	armor = int(state.get("armor", armor))
	max_armor = int(state.get("max_armor", max_armor))
	ammo_mag = int(state.get("ammo_mag", ammo_mag))
	ammo_reserve = int(state.get("ammo_reserve", ammo_reserve))
	weapon_name = str(state.get("weapon_name", weapon_name))
	alive_count = int(state.get("alive_count", alive_count))
	storm_stage = int(state.get("storm_stage", storm_stage))
	storm_next_sec = float(state.get("storm_next_sec", storm_next_sec))
	# 画面に入っている時だけ再描画する
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "format_storm_seconds": "次の縮小までの秒数を m:ss の文字列にする" },
#   "処理": [
#     "秒数を切り上げて整数にする",
#     "負の値は 0 とみなす",
#     "分と秒を m:ss の形にする"
#   ],
#   "引数": { "sec": "残り秒（小数可）" },
#   "戻り値": { "text": "例: 1:05、0:00" },
#   "副作用": {},
#   "エラー": { "負の値": "0:00 として扱う" }
# }
static func format_storm_seconds(sec: float) -> String:
	# 残り秒を切り上げ、負の値は 0 にする
	var total := maxi(0, ceili(sec))
	return "%d:%02d" % [total / 60, total % 60]

# {
#   "責務": { "edge_position": "被弾方向の角度から、画面端の表示位置を求める" },
#   "処理": [
#     "角度を向きのベクトルに変換する（0 = 画面の上）",
#     "中心から向きの方向へ伸ばし、余白を残した矩形の辺に当たる点を求める"
#   ],
#   "引数": {
#     "angle": "自分の向きを 0 とした被弾方向（ラジアン・時計回り）",
#     "screen_size": "画面（または Control）のサイズ",
#     "margin": "画面端からの余白（px）"
#   },
#   "戻り値": { "pos": "画面端上の点（px）" },
#   "副作用": {},
#   "補足": ["向きが 0 に近い軸は、その軸の制限を無視する"]
# }
static func edge_position(angle: float, screen_size: Vector2, margin: float) -> Vector2:
	var center := screen_size * 0.5
	var dir := Vector2(sin(angle), -cos(angle))
	# 余白を引いた半径の矩形
	var half := center - Vector2(margin, margin)
	# 軸ごとに、矩形の辺に届くまでの倍率を求める
	var tx := INF if absf(dir.x) < 0.000001 else half.x / absf(dir.x)
	var ty := INF if absf(dir.y) < 0.000001 else half.y / absf(dir.y)
	var t := minf(tx, ty)
	return center + dir * t

# {
#   "責務": { "show_hit_from": "被弾方向のマーカーを追加する" },
#   "処理": ["角度と表示秒数を一覧に追加する", "再描画を予約する"],
#   "引数": { "angle": "自分の向きを 0 とした被弾方向（ラジアン・時計回り）" },
#   "戻り値": [],
#   "副作用": { "_hits": "マーカーを1件追加する" }
# }
func show_hit_from(angle: float) -> void:
	_hits.append({"angle": angle, "left": HIT_MARKER_SECONDS})
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "show_hit_center": "方向が分からない被弾を、画面の縁の赤い枠として出す" },
#   "処理": ["角度に NAN を入れたマーカーを一覧に追加する（描画時に縁の枠として描く）", "再描画を予約する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_hits": "方向なしのマーカーを1件追加する" },
#   "補足": ["自分の yaw が取れない時や、被弾イベントに dir が無い時に使う"]
# }
func show_hit_center() -> void:
	_hits.append({"angle": NAN, "left": HIT_MARKER_SECONDS})
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "kill_feed_text": "撃破の表示文字列を組み立てる（純粋な計算）" },
#   "処理": [
#     "killer が 0 以上で 255 でなければ「P撃破者 → P被撃破者 撃破」、それ以外（-1 または 255 の撃破者なし）なら「P被撃破者 脱落（外部要因）」にする",
#     "placement が 1 以上なら末尾に「  N位」を付ける"
#   ],
#   "引数": {
#     "victim": "脱落した者の ID",
#     "killer": "撃破者の ID。撃破者なしは -1 または 255（サーバーの NO_KILLER）",
#     "placement": "順位（不明なら -1）"
#   },
#   "戻り値": { "text": "表示する 1 行の文字列" },
#   "副作用": {}
# }
static func kill_feed_text(victim: int, killer: int, placement: int) -> String:
	# 撃破者がいるか（255 はサーバーの撃破者なしの値）
	var has_killer := killer >= 0 and killer != 255
	# 撃破者の有無で文型を変える
	var text := "P%d → P%d 撃破" % [killer, victim] if has_killer else "P%d 脱落（外部要因）" % victim
	if placement >= 1:
		text += "  %d位" % placement
	return text

# {
#   "責務": { "show_kill": "撃破の表示を一覧に追加する" },
#   "処理": [
#     "kill_feed_text で文字列を作り、残り秒を付けて一覧の末尾に足す",
#     "件数が KILL_FEED_MAX を超えたら古い順に消す",
#     "再描画を予約する"
#   ],
#   "引数": {
#     "victim": "脱落した者の ID",
#     "killer": "撃破者の ID（外部要因なら -1）",
#     "placement": "順位（不明なら -1）"
#   },
#   "戻り値": [],
#   "副作用": { "_feed": "表示を1件追加し、超えた分の古いものを削除する" }
# }
func show_kill(victim: int, killer: int, placement: int = -1) -> void:
	_feed.append({"text": kill_feed_text(victim, killer, placement), "left": KILL_FEED_SECONDS})
	# 古い表示から消して上限に収める
	while _feed.size() > KILL_FEED_MAX:
		_feed.pop_front()
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "apply_event": "試合のイベント1件を HUD に反映し、自分が被弾したかを返す" },
#   "処理": [
#     "eliminated なら撃破の表示を出す（キーは victim・killer。順位は未接続のため渡さず、表示は空）",
#     "hit なら target が my_id と一致するかを返す（角度は呼び出し側が求めて show_hit_from に渡す）",
#     "それ以外（picked など）は何もしない"
#   ],
#   "引数": {
#     "ev": "World の take_events が返した辞書（type を持つ）",
#     "my_id": "自分のプレイヤー ID"
#   },
#   "戻り値": { "hit_on_me": "自分への被弾なら真" },
#   "副作用": { "_feed": "撃破なら表示を1件追加する" },
#   "補足": ["被弾の角度は撃った者の位置が必要なため、この関数では求めない", "撃破者が無い時の killer は -1（255 からの変換はブリッジ側で行う）"]
# }
func apply_event(ev: Dictionary, my_id: int) -> bool:
	match String(ev.get("type", "")):
		"eliminated":
			# 順位は未接続（後続）のため placement は渡さない。-1 のままなら順位の表示は付かない
			show_kill(int(ev.get("victim", -1)), int(ev.get("killer", -1)))
		"hit":
			return int(ev.get("target", -1)) == my_id
	return false

# {
#   "責務": { "_process": "被弾マーカーと撃破表示の残り秒を減らし、表示中は毎フレーム描き直す" },
#   "処理": [
#     "各マーカーと撃破表示の残り秒を減らす",
#     "残り秒が 0 以下のものを消す",
#     "残っていれば再描画する"
#   ],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": { "_hits": "期限切れのマーカーを削除する", "_feed": "期限切れの撃破表示を削除する" }
# }
func _process(delta: float) -> void:
	if _hits.is_empty() and _feed.is_empty():
		return
	# 後ろから消すと添字がずれないので逆順に回す
	for i in range(_hits.size() - 1, -1, -1):
		_hits[i]["left"] = float(_hits[i]["left"]) - delta
		if float(_hits[i]["left"]) <= 0.0:
			_hits.remove_at(i)
	for i in range(_feed.size() - 1, -1, -1):
		_feed[i]["left"] = float(_feed[i]["left"]) - delta
		if float(_feed[i]["left"]) <= 0.0:
			_feed.remove_at(i)
	if is_inside_tree():
		queue_redraw()

# {
#   "責務": { "_draw": "HP・防具・弾・武器・生存者数・ストーム・被弾マーカーを描く" },
#   "処理": [
#     "左下に HP と防具のバーを描く",
#     "右下に武器名と弾（弾倉/予備）を描く",
#     "右上に生存者数を描く",
#     "生存者数の下に撃破表示を新しい順に描く（残り秒に応じて透明にする）",
#     "上中央にストーム段階と次の縮小までの時間を描く",
#     "被弾マーカーを画面端に描く"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "描画": "Control の表示領域に描く" }
# }
func _draw() -> void:
	var font := get_theme_default_font()
	var w := size.x
	var h := size.y

	# 左下: HP と防具のバー
	var hp_ratio := clampf(float(hp) / maxf(float(max_hp), 1.0), 0.0, 1.0)
	var ar_ratio := clampf(float(armor) / maxf(float(max_armor), 1.0), 0.0, 1.0)
	draw_rect(Rect2(24, h - 64, 240, 18), Color(0, 0, 0, 0.5))
	draw_rect(Rect2(24, h - 64, 240 * hp_ratio, 18), Color(0.85, 0.2, 0.2))
	draw_rect(Rect2(24, h - 40, 240, 14), Color(0, 0, 0, 0.5))
	draw_rect(Rect2(24, h - 40, 240 * ar_ratio, 14), Color(0.3, 0.6, 1.0))
	draw_string(font, Vector2(24, h - 74), "HP %d/%d  防具 %d/%d" % [hp, max_hp, armor, max_armor], HORIZONTAL_ALIGNMENT_LEFT, -1, 16, Color.WHITE)

	# 右下: 武器と弾
	draw_string(font, Vector2(w - 260, h - 40), "%s  %d / %d" % [weapon_name, ammo_mag, ammo_reserve], HORIZONTAL_ALIGNMENT_RIGHT, 236, 20, Color.WHITE)

	# 右上: 生存者数
	draw_string(font, Vector2(w - 240, 36), "生存 %d 人" % alive_count, HORIZONTAL_ALIGNMENT_RIGHT, 216, 22, Color.WHITE)

	# 生存者数の下: 撃破表示（新しいものを上に、残り秒で透明にする）
	for i in range(_feed.size()):
		var entry := _feed[_feed.size() - 1 - i]
		var feed_alpha := clampf(float(entry["left"]) / KILL_FEED_SECONDS, 0.0, 1.0)
		draw_string(font, Vector2(w - 480, 68 + i * 24), str(entry["text"]), HORIZONTAL_ALIGNMENT_RIGHT, 456, 18, Color(1, 1, 1, feed_alpha))

	# 上中央: ストーム段階と次の縮小まで
	draw_string(font, Vector2(w * 0.5 - 200, 36), "ストーム %d段階  次の縮小まで %s" % [storm_stage, format_storm_seconds(storm_next_sec)], HORIZONTAL_ALIGNMENT_CENTER, 400, 20, Color(1, 0.9, 0.4))

	# 被弾マーカー: 方向があれば画面端に三角形、方向が無ければ画面の縁に赤い枠を描く
	for hit in _hits:
		var angle := float(hit["angle"])
		# 残り秒に応じて透明度を下げる
		var alpha := clampf(float(hit["left"]) / HIT_MARKER_SECONDS, 0.0, 1.0)
		if is_nan(angle):
			var frame := Color(1, 0.2, 0.2, alpha * 0.6)
			draw_rect(Rect2(0, 0, w, HIT_EDGE_PX), frame)
			draw_rect(Rect2(0, h - HIT_EDGE_PX, w, HIT_EDGE_PX), frame)
			draw_rect(Rect2(0, 0, HIT_EDGE_PX, h), frame)
			draw_rect(Rect2(w - HIT_EDGE_PX, 0, HIT_EDGE_PX, h), frame)
			continue
		var pos := edge_position(angle, size, EDGE_MARGIN)
		var dir := Vector2(sin(angle), -cos(angle))
		var side := Vector2(-dir.y, dir.x)
		var points := PackedVector2Array([
			pos + dir * MARKER_SIZE,
			pos - dir * MARKER_SIZE * 0.5 + side * MARKER_SIZE * 0.6,
			pos - dir * MARKER_SIZE * 0.5 - side * MARKER_SIZE * 0.6,
		])
		draw_colored_polygon(points, Color(1, 0.2, 0.2, alpha))
