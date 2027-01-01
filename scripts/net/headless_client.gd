# {
#   "責務": { "headless_client": "ヘッドレスの試験用クライアント。専用サーバーへ接続・参加し、降下から勝敗までを進めて結果を標準出力に出す" },
#   "処理": [
#     "ユーザー引数から接続先・トークンファイル・名前・制限秒数を読む",
#     "トークンを読み、BrNetClient で接続を始める",
#     "接続できたら参加要求を送る（送信口 join_server が無ければ終了コード 3）",
#     "毎フレーム poll し、参加後は入力（前進と射撃）を 60Hz で送る",
#     "イベントから撃破の順位と勝者を集め、試合の結果（phase が 2）を受けたら RESULT 行を出して終了する"
#   ],
#   "引数": "ユーザー引数: --address（host:port）、--token-file（トークンのパス）、--name（表示名）、--timeout-s（制限秒数）",
#   "戻り値": "終了コード: 0 結果を出した、1 接続・通信・トークンの失敗、2 制限時間切れ、3 参加の送信口が無い",
#   "副作用": { "標準出力": "RESULT 行（勝者と順位）と、参加・失敗の説明を出す" },
#   "補足": [
#     "RESULT 行の形式は `RESULT winner=<ID または -1> ranking=<ID:順位 を順位の昇順、カンマ区切り>`。二つのクライアントの行が一致すれば結果が一致している",
#     "順位は eliminated（撃破）の placement と、勝者の 1 位から求める。Match の results は GDScript 側の辞書に無いため使わない",
#     "実行: godot --headless --path <プロジェクト> --script scripts/net/headless_client.gd -- --address ... --token-file ..."
#   ]
# }
extends SceneTree

# トークン読み込みと接続状態の純粋計算（res:// から読む）
const Connect := preload("res://scripts/net/connect.gd")

# BrNetClient の接続状態: 切断（STATE_DISCONNECTED と同じ値）
const NET_DISCONNECTED := 0
# 終了コード: 結果を出した
const EXIT_OK := 0
# 終了コード: 接続・通信・トークンの失敗
const EXIT_FAIL := 1
# 終了コード: 制限時間切れ
const EXIT_TIMEOUT := 2
# 終了コード: 参加要求の送信口（join_server）が BrNetClient に無い
const EXIT_NO_JOIN_API := 3

# 入力を送る間隔（秒）。60Hz に合わせる
const SEND_INTERVAL := 1.0 / 60.0
# 試合の状態「結果」の番号（MatchPhase::Result）
const PHASE_RESULT := 2
# 射撃ボタンのビット（Buttons::FIRE）
const BUTTON_FIRE := 8
# 1 tick あたりに回す視点の角度（度）。ぐるぐる回って相手を探す
const YAW_STEP_DEG := 2.0
# 参加要求の表示名の既定値
const DEFAULT_NAME := "headless"
# 制限秒数の既定値
const DEFAULT_TIMEOUT_S := 120

# BrNetClient のインスタンス（GDExtension のため動的に扱う）
var _client = null
# 制限時間の開始（ミリ秒）
var _started_ms := 0
# 制限時間（ミリ秒）
var _timeout_ms := 0
# 表示名
var _name := DEFAULT_NAME
# 入力の送信までの蓄積時間（秒）
var _send_accum := 0.0
# 送る視点の向き（度）
var _yaw := 0.0
# 参加要求を送ったか
var _join_sent := false
# 参加が受理されたか（player_id が決まったか）
var _joined := false
# 直近の試合の状態（PHASE_*）
var _phase := 0
# 勝者の ID（まだ無ければ -1）
var _winner := -1
# 撃破で決まった順位（プレイヤー ID → 順位）
var _placements: Dictionary = {}
# 終了済みか（二重に終了しないため）
var _done := false

# {
#   "責務": { "_init": "引数を読み、トークンを読んで接続を始める（SceneTree の起動時に呼ばれる）" },
#   "処理": [
#     "ユーザー引数を解釈する",
#     "トークンを読む。失敗なら終了コード 1",
#     "BrNetClient を作る。拡張が読めなければ終了コード 1",
#     "connect_server で接続を始める。失敗なら説明を出して終了コード 1"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "終了": "失敗時は quit で終了する", "通信": "接続を始める" }
# }
func _init() -> void:
	var opts := parse_args(OS.get_cmdline_user_args())
	_name = opts["name"]
	_timeout_ms = int(opts["timeout_s"]) * 1000
	_started_ms = Time.get_ticks_msec()

	var read: Dictionary = Connect.read_token(opts["token_file"])
	if read["error"] != "":
		_finish(EXIT_FAIL, "トークンを読めません: %s" % read["error"])
		return
	_client = ClassDB.instantiate("BrNetClient")
	if _client == null:
		_finish(EXIT_FAIL, "BrNetClient が無い（GDExtension の読み込みに失敗した可能性）")
		return
	if not _client.connect_server(opts["address"], read["token"]):
		_finish(EXIT_FAIL, "接続を始められません: %s" % _client.last_error())
		return
	print("CLIENT name=%s address=%s" % [_name, opts["address"]])

# {
#   "責務": { "_process": "通信を 1 フレーム進め、参加・入力・イベントを処理して、結果か失敗で終了する" },
#   "処理": [
#     "poll で通信を進める",
#     "切断されていれば理由を出して終了コード 1",
#     "接続できたら一度だけ参加要求を送る。送信口が無ければ終了コード 3",
#     "参加後は入力を 60Hz で送る",
#     "イベントを読み、結果が出たら終了コード 0、制限時間を過ぎたら 2"
#   ],
#   "引数": { "delta": "前フレームからの秒数" },
#   "戻り値": "終了するなら true",
#   "副作用": { "通信": "poll・入力の送信・参加要求を行う", "終了": "quit で終了する" }
# }
func _process(delta: float) -> bool:
	if _done:
		return true
	_client.poll(delta)

	# 接続が切れたら（接続前でも）失敗として終える
	if _client.connection_state() == NET_DISCONNECTED:
		if _join_sent:
			return _finish(EXIT_FAIL, "切断されました: %s" % _client.last_error())
		return _finish(EXIT_FAIL, "接続できませんでした: %s" % _client.last_error())

	if _client.is_connected() and not _join_sent:
		# 送信口が無い BrNetClient では参加を送れないので、その旨を返して止まる
		if not _client.has_method("join_server"):
			return _finish(EXIT_NO_JOIN_API, "BrNetClient に参加要求の送信口（join_server）が無く、Join を送れません")
		_client.join_server(_name)
		_join_sent = true

	for ev in _client.take_events():
		_on_event(ev)
		if _done:
			return true

	if _join_sent and not _joined:
		_joined = int(_client.get_self_state()["player_id"]) != -1
		if _joined:
			print("JOINED name=%s player_id=%d" % [_name, int(_client.get_self_state()["player_id"])])
			# 参加後の地形の情報（seed と種類）を出す。空の辞書なら MAP none と出す
			var map_info: Dictionary = _client.map_info()
			if map_info.is_empty():
				print("MAP none")
			else:
				print("MAP seed=%d kind=%d" % [int(map_info["seed"]), int(map_info["kind"])])

	if _joined:
		_send_accum += delta
		while _send_accum >= SEND_INTERVAL:
			_send_accum -= SEND_INTERVAL
			_yaw = fposmod(_yaw + YAW_STEP_DEG, 360.0)
			_client.send_input(1.0, 0.0, _yaw, 0.0, BUTTON_FIRE)

	if Time.get_ticks_msec() - _started_ms > _timeout_ms:
		return _finish(EXIT_TIMEOUT, "制限時間を過ぎました（結果に進みませんでした）")
	return false

# {
#   "責務": { "_on_event": "1 件のイベントを読み、順位・勝者・試合の状態を更新する。結果なら RESULT 行を出して終える" },
#   "処理": [
#     "eliminated なら victim の順位を記録する",
#     "match なら phase と winner を記録し、phase が結果なら RESULT 行を出して終了コード 0 で終える",
#     "それ以外（hit・picked・storm）は無視する"
#   ],
#   "引数": { "ev": "take_events が返した辞書（type を持つ）" },
#   "戻り値": [],
#   "副作用": { "状態": "_placements・_winner・_phase が変わる。結果なら _done を立てて終える" }
# }
func _on_event(ev: Dictionary) -> void:
	match ev.get("type", ""):
		"eliminated":
			_placements[int(ev["victim"])] = int(ev["placement"])
		"match":
			_phase = int(ev["phase"])
			_winner = int(ev["winner"])
			if _phase == PHASE_RESULT:
				_finish_result()

# {
#   "責務": { "_finish_result": "集めた勝者と順位から RESULT 行を出し、終了コード 0 で終える" },
#   "処理": [
#     "勝者があれば 1 位として順位に加える",
#     "順位の昇順（同順位は ID 順）に並べる",
#     "RESULT 行を標準出力に出して終了する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "標準出力": "RESULT 行を出す", "終了": "quit で終了コード 0 にする" }
# }
func _finish_result() -> void:
	if _winner >= 0:
		_placements[_winner] = 1
	var ids: Array = _placements.keys()
	ids.sort_custom(func(a, b): return _placements[a] < _placements[b] or (_placements[a] == _placements[b] and a < b))
	var parts: PackedStringArray = []
	for id in ids:
		parts.append("%d:%d" % [int(id), int(_placements[id])])
	_finish(EXIT_OK, "RESULT winner=%d ranking=%s" % [_winner, ",".join(parts)])

# {
#   "責務": { "parse_args": "ユーザー引数（--key value の並び）を辞書にする" },
#   "処理": [
#     "既定値の辞書を作る（address・token_file・name・timeout_s）",
#     "--key の次の値で上書きする。値が無ければ既定値のまま"
#   ],
#   "引数": { "args": "OS.get_cmdline_user_args() の並び" },
#   "戻り値": { "opts": "address・token_file・name・timeout_s を持つ辞書" },
#   "副作用": {}
# }
static func parse_args(args: PackedStringArray) -> Dictionary:
	var opts := {
		"address": "127.0.0.1:7777",
		"token_file": "",
		"name": DEFAULT_NAME,
		"timeout_s": DEFAULT_TIMEOUT_S,
	}
	var i := 0
	while i < args.size():
		var key := args[i]
		var value := args[i + 1] if i + 1 < args.size() else ""
		match key:
			"--address":
				opts["address"] = value
			"--token-file":
				opts["token_file"] = value
			"--name":
				opts["name"] = value
			"--timeout-s":
				opts["timeout_s"] = int(value) if value.is_valid_int() else DEFAULT_TIMEOUT_S
		i += 2
	return opts

# {
#   "責務": { "_finish": "説明を出し、終了コードで Godot を終える" },
#   "処理": [
#     "説明が空でなければ標準出力（失敗は標準エラー）に出す",
#     "_done を立てて quit する"
#   ],
#   "引数": {
#     "code": "終了コード（EXIT_*）",
#     "message": "出す説明。空なら何も出さない"
#   },
#   "戻り値": "常に true（_process から返して終了させるため）",
#   "副作用": { "終了": "quit で終了する", "標準出力": "説明を出す" }
# }
func _finish(code: int, message: String) -> bool:
	if message != "":
		if code == EXIT_OK:
			print(message)
		else:
			printerr(message)
	_done = true
	quit(code)
	return true
