# 他プレイヤーの人形の補間表示を担当する（W4-8）。
#
# 補間の方針（design.md 6.6）:
#   - スナップショットを受信時刻つきで溜め、描画時刻 = 受信最新時刻 − 補間遅延（既定 100ms）で前後2枚を線形補間する
#   - 受信時刻は本機の経過時間（_local_time）で記録する。受信側の時計で並ぶので、サーバーとの時刻差は扱わない
#   - 途切れた時は直近2枚の速度で最大 250ms まで外挿し、以降は停止する
#   - 向きは最短角で補間する（度）
#
# 補足: 静的関数（sample・lerp_yaw・render_time）は純粋な計算だけを持ち、テストから直接呼べる
# {
#   "責務": { "RemoteView": "他プレイヤーの人形（体と頭）を、溜めたスナップショットから補間して表示する" },
#   "フィールド": {
#     "_buffer": "受信したスナップショットの配列。各要素は { t: 受信時刻（秒）, pos: Vector3, yaw: 向き（度） }",
#     "_local_time": "本機の経過時間（秒）。_process で進める",
#     "_body": "体の MeshInstance3D（子ノード）",
#     "_head": "頭の MeshInstance3D（子ノード）"
#   },
#   "処理": [
#     "受信のたびにスナップショットを追加し、古いものを捨てる",
#     "毎フレーム経過時間を進め、描画時刻の位置と向きを求めて反映する"
#   ],
#   "補足": ["class_name は付けない（テストで res:// パスから読むため）"]
# }
extends Node3D

# 補間遅延（秒）。描画は受信最新より この分だけ遅れた時刻を表示する
const INTERP_DELAY_SEC := 0.1
# 外挿の上限（秒）。これを超えたら位置を止める
const EXTRAPOLATE_MAX_SEC := 0.25
# 溜めるスナップショットの最大数（古いものから捨てる）
const MAX_SAMPLES := 16

# 受信したスナップショットの配列（時刻の昇順）
var _buffer: Array = []
# 本機の経過時間（秒）
var _local_time: float = 0.0
# 体の表示
@onready var _body: MeshInstance3D = $Body
# 頭の表示
@onready var _head: MeshInstance3D = $Head

# {
#   "責務": { "push_snapshot": "受信したスナップショットを、本機の経過時間つきで溜める" },
#   "処理": [
#     "現在の経過時間を受信時刻として、位置と向きの組を追加する",
#     "溜めすぎたら古いものから捨てる"
#   ],
#   "引数": {
#     "pos": "受信した位置（m）",
#     "yaw_deg": "受信した向き（度）"
#   },
#   "戻り値": [],
#   "副作用": { "_buffer": "スナップショットを追加し、上限を超えた分を捨てる" }
# }
func push_snapshot(pos: Vector3, yaw_deg: float) -> void:
	# 受信時刻は本機の経過時間で記録する
	_buffer.append({"t": _local_time, "pos": pos, "yaw": yaw_deg})
	# 上限を超えた古い分から捨てる
	while _buffer.size() > MAX_SAMPLES:
		_buffer.pop_front()

# {
#   "責務": { "_process": "経過時間を進め、描画時刻の位置と向きを人形に反映する" },
#   "処理": [
#     "経過時間を delta だけ進める",
#     "描画時刻を求めて補間結果を得る",
#     "結果が有効なら位置と向きを反映する"
#   ],
#   "引数": { "delta": "前フレームからの経過時間（秒）" },
#   "戻り値": [],
#   "副作用": { "position・rotation": "補間結果で書き換える（有効な時のみ）" }
# }
func _process(delta: float) -> void:
	_local_time += delta
	var render_at := render_time(_local_time, INTERP_DELAY_SEC)
	var result := sample(_buffer, render_at)
	if not result["valid"]:
		return
	position = result["pos"]
	rotation.y = deg_to_rad(result["yaw"])

# {
#   "責務": { "render_time": "受信最新時刻から補間遅延を引き、描画時刻を求める（純粋計算）" },
#   "処理": ["受信最新時刻から遅延を引く"],
#   "引数": {
#     "latest": "受信最新時刻（秒）",
#     "delay": "補間遅延（秒）"
#   },
#   "戻り値": { "time": "描画時刻（秒）" },
#   "副作用": {}
# }
static func render_time(latest: float, delay: float) -> float:
	# 受信最新より遅延分だけ古い時刻を描く
	return latest - delay

# {
#   "責務": { "lerp_yaw": "2つの向き（度）を最短角で補間する（純粋計算）" },
#   "処理": [
#     "差を -180〜180 度に折り返す",
#     "差に比率を掛けて元の向きに足す"
#   ],
#   "引数": {
#     "from_deg": "始点の向き（度）",
#     "to_deg": "終点の向き（度）",
#     "weight": "0〜1 の比率。0 で始点、1 で終点"
#   },
#   "戻り値": { "yaw": "補間後の向き（度）。範囲は折り返さず from_deg 側から連続する" },
#   "副作用": {}
# }
static func lerp_yaw(from_deg: float, to_deg: float, weight: float) -> float:
	# 最短方向の差を求める
	var diff := wrapf(to_deg - from_deg, -180.0, 180.0)
	return from_deg + diff * weight

# {
#   "責務": { "sample": "溜めたスナップショットから、描画時刻の位置と向きを求める（純粋計算）" },
#   "処理": [
#     "溜めた数が0なら無効を返す",
#     "描画時刻が最初より前なら最初の値を返す",
#     "前後2枚の間なら線形補間する（位置は Vector3.lerp、向きは lerp_yaw）",
#     "最後より後なら、直近2枚の速度で最大 EXTRAPOLATE_MAX_SEC まで外挿する",
#     "外挿の上限を超えた分は、上限時点の位置で止める"
#   ],
#   "引数": {
#     "buffer": "時刻の昇順に並んだ { t, pos, yaw } の配列",
#     "at": "描画時刻（秒）"
#   },
#   "戻り値": {
#     "result": "{ valid: 有効か, pos: Vector3, yaw: 向き（度） }。無効なら pos と yaw は初期値"
#   },
#   "副作用": {},
#   "補足": ["速度は同時刻の2枚で割れない時は0とする（ゼロ除算を避ける）"]
# }
static func sample(buffer: Array, at: float) -> Dictionary:
	# 溜めていなければ無効
	if buffer.is_empty():
		return {"valid": false, "pos": Vector3.ZERO, "yaw": 0.0}

	var first: Dictionary = buffer[0]
	var last: Dictionary = buffer[buffer.size() - 1]

	# 最初より前は最初の値をそのまま使う
	if at <= first["t"]:
		return {"valid": true, "pos": first["pos"], "yaw": first["yaw"]}

	# 最後より後は外挿する
	if at >= last["t"]:
		return _extrapolate(buffer, at)

	# 前後2枚を探して補間する
	for i in range(buffer.size() - 1):
		var a: Dictionary = buffer[i]
		var b: Dictionary = buffer[i + 1]
		if at >= a["t"] and at <= b["t"]:
			var span: float = b["t"] - a["t"]
			var weight := 0.0
			if span > 0.0:
				weight = (at - a["t"]) / span
			return {
				"valid": true,
				"pos": (a["pos"] as Vector3).lerp(b["pos"] as Vector3, weight),
				"yaw": lerp_yaw(a["yaw"], b["yaw"], weight),
			}

	# ここには来ないが、念のため最後の値を返す
	return {"valid": true, "pos": last["pos"], "yaw": last["yaw"]}

# {
#   "責務": { "_extrapolate": "最後のスナップショットから、直近の速度で外挿した位置を求める（純粋計算）" },
#   "処理": [
#     "最後の2枚から速度を求める（同時刻なら速度は0）",
#     "最後からの経過を EXTRAPOLATE_MAX_SEC で頭打ちにする",
#     "速度に経過を掛けて最後の位置に足す"
#   ],
#   "引数": {
#     "buffer": "時刻の昇順に並んだ配列（1枚以上）",
#     "at": "描画時刻（秒）。最後の時刻以降である前提"
#   },
#   "戻り値": { "result": "{ valid: true, pos: 外挿後の位置, yaw: 最後の向き }" },
#   "副作用": {}
# }
static func _extrapolate(buffer: Array, at: float) -> Dictionary:
	var last: Dictionary = buffer[buffer.size() - 1]
	var velocity := Vector3.ZERO
	# 2枚あれば直近の速度を求める（同時刻なら0のまま）
	if buffer.size() >= 2:
		var prev: Dictionary = buffer[buffer.size() - 2]
		var span: float = last["t"] - prev["t"]
		if span > 0.0:
			velocity = ((last["pos"] as Vector3) - (prev["pos"] as Vector3)) / span
	# 外挿は上限までにとどめる
	var ahead := minf(at - last["t"], EXTRAPOLATE_MAX_SEC)
	return {
		"valid": true,
		"pos": (last["pos"] as Vector3) + velocity * ahead,
		"yaw": last["yaw"],
	}
