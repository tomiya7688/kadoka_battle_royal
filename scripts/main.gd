# {
#   "責務": { "Main": "起動引数を解釈して GameSource（オフライン/オンライン）を決め、試合の画面を開始する" },
#   "フィールド": {
#     "_flow": "試合の流れを管理する GameFlow ノード。開始後に作られる",
#     "_source": "試合に使う GameSource（BrWorld または BrNetClient）。開始前は null",
#     "_mode": "offline または online",
#     "_connect_address": "--connect= で渡された host:port。未指定なら空文字",
#     "_token_file": "--token-file= で渡された接続トークンのパス。未指定なら空文字",
#     "_player_name": "--name= で渡された表示名。未指定なら DEFAULT_PLAYER_NAME",
#     "_waiting_join": "online の接続と参加の完了を待っている間は真",
#     "_join_sent": "参加要求を送った後は真",
#     "_status_label": "接続の状況とエラーを画面に出す表示欄。最初に使う時に作る",
#     "_rematch_count": "オフラインの再戦を行った回数。新しい試合の seed を OFFLINE_SEED から1つずつずらすために使う"
#   },
#   "処理": [
#     "起動引数を読む（--offline、--connect=、--token-file=、--name=、--server は無視して報告）。engine 側と -- の後ろの両方を読む",
#     "GameSource の種類を決める",
#     "game.tscn を読み込み、GameFlow に GameSource を渡して試合を始める",
#     "online は接続し、参加が受理されてから試合を始める。失敗したら画面にエラーを出し、試合を始めない",
#     "offline は地形（MapView）とミニマップを、試合の seed と地形の種類で GameFlow の set_map から作る",
#     "online は参加が受理された後に map_info を読み、空でなければ set_map で地形を作る（空なら地形を作らず、警告を出して試合は始める）"
#   ],
#   "補足": [
#     "開始画面（menu.tscn、W3-8）は未実装。引数が無い時は暫定でオフライン開始する",
#     "--server は W4 以降の接続先指定。今は値を見ず、無視したと表示する"
#   ]
# }
extends Node3D

# 試合の画面シーン
const GAME_SCENE := "res://scenes/game.tscn"
# オフラインの試合のシード（bridge_test・offline_match_test と同じ値）
const OFFLINE_SEED := 12345
# 地形の種類の番号: 島（br_gdext の map_kind_from_code の 0 と揃える）
const MAP_KIND_ISLAND := 0
# 地形の種類の番号: 環状道路（br_gdext の map_kind_from_code の 1 と揃える）
const MAP_KIND_RING := 1
# 接続トークンを読む補助（scripts/net/connect.gd）
const Connect := preload("res://scripts/net/connect.gd")

# --name= が無い時の表示名
const DEFAULT_PLAYER_NAME := "player"
# BrNetClient の connection_state の値: 切断（net_client.rs の STATE_DISCONNECTED と同じ）
const NET_DISCONNECTED := 0
# BrNetClient の connection_state の値: 接続済み（net_client.rs の STATE_CONNECTED と同じ）
const NET_CONNECTED := 2

# 試合の流れを管理するノード（開始後に作る）
var _flow = null
# 試合に使う GameSource（BrWorld または BrNetClient）。開始前は null
var _source: Object = null
# 出どころの種類（offline / online）
var _mode: String = "offline"
# --connect= で渡された接続先（host:port）
var _connect_address: String = ""
# --token-file= で渡された接続トークンのパス
var _token_file: String = ""
# --name= で渡された表示名
var _player_name: String = DEFAULT_PLAYER_NAME
# --map= で決めた地形の種類の番号（既定は島）
var _map_kind_code: int = MAP_KIND_ISLAND
# online の接続と参加の完了を待っているか
var _waiting_join: bool = false
# 参加要求を送ったか
var _join_sent: bool = false
# 接続の状況とエラーの表示欄
var _status_label: Label = null
# オフラインの再戦を行った回数（新しい試合の seed をずらすために数える）
var _rematch_count: int = 0

# {
#   "責務": { "_ready": "起動引数を解釈し、試合の画面を開始する" },
#   "処理": ["起動引数を読む", "GameSource の種類を決める", "試合を開始する"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "試合の画面（GameFlow を含む）を追加する" }
# }
func _ready() -> void:
	# 起動引数を読み、出どころを決める
	# `--` の後ろの引数は get_cmdline_user_args() にしか入らないため、両方を結合して読む
	var args := OS.get_cmdline_args()
	args.append_array(OS.get_cmdline_user_args())
	_parse_args(args)
	# 決めた出どころで試合を開始する
	_start_game()

# {
#   "責務": { "_parse_args": "起動引数を読み、出どころの種類と接続情報を決める" },
#   "処理": [
#     "--offline があれば offline にする",
#     "--connect= があれば online にし、接続先を保持する",
#     "--token-file= があれば接続トークンのパスを保持する",
#     "--name= があれば表示名を保持する",
#     "--map=island または --map=ring があれば地形の種類の番号を保持する（それ以外の値は無視して表示する）",
#     "--server= は無視して表示する"
#   ],
#   "引数": { "args": "起動引数の配列（OS.get_cmdline_args() の結果）" },
#   "戻り値": [],
#   "副作用": { "_mode": "決めた種類を保持する", "_connect_address": "接続先を保持する", "_token_file": "トークンのパスを保持する", "_player_name": "表示名を保持する", "_map_kind_code": "地形の種類の番号を保持する" }
# }
func _parse_args(args: PackedStringArray) -> void:
	# 引数を1つずつ見る
	for arg in args:
		if arg == "--offline":
			_mode = "offline"
		elif arg.begins_with("--connect="):
			_mode = "online"
			_connect_address = arg.substr("--connect=".length())
		elif arg.begins_with("--token-file="):
			_token_file = arg.substr("--token-file=".length())
		elif arg.begins_with("--name="):
			_player_name = arg.substr("--name=".length())
		elif arg == "--map=ring":
			_map_kind_code = MAP_KIND_RING
		elif arg == "--map=island":
			_map_kind_code = MAP_KIND_ISLAND
		elif arg.begins_with("--map="):
			print("注意: --map は island か ring を指定します（引数: %s）" % arg)
		elif arg.begins_with("--server"):
			# 今は値を使わない。無視したことを残す
			print("注意: --server は今は無視します（引数: %s）" % arg)
	# 接続の指定が無い時は暫定でオフラインにする（開始画面は未実装）
	if _mode == "online" and (_connect_address == "" or _token_file == ""):
		print("注意: --connect と --token-file の両方が必要です。オフラインで開始します")
		_mode = "offline"

# {
#   "責務": { "_start_game": "game.tscn を読み込み、GameFlow に GameSource を渡して試合を始める" },
#   "処理": [
#     "game.tscn を読み込む",
#     "試合の画面を子ノードとして追加する",
#     "GameFlow に出どころの種類を渡す",
#     "offline はすぐ試合を降下から始める",
#     "online は接続を始め、試合の開始は _advance_join に任せる"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "試合の画面（地形・ミニマップを含む）を追加する", "_waiting_join": "online で接続を始めたら真にする" },
#   "エラー": { "読み込み失敗": "game.tscn を読めない場合は表示して戻る", "online の失敗": "BrNetClient の作成・接続の開始に失敗したら画面に出し、試合を始めない" }
# }
func _start_game() -> void:
	# 試合の画面を読み込む
	var packed: PackedScene = load(GAME_SCENE)
	if packed == null:
		print("ERROR: 試合画面を読み込めません: %s" % GAME_SCENE)
		return
	var game := packed.instantiate()
	add_child(game)
	# 試合の流れを管理するノードを取り出す（game.tscn のルートが GameFlow）
	_flow = game
	# 想定したスクリプトが付いていなければ、ここで止めて報告する
	if not _flow.has_method("set_source"):
		print("ERROR: game.tscn のルートに game_flow.gd が付いていません")
		return
	# 結果画面の「再戦」を受け取れるよう接続する（受け手は _on_rematch_requested）
	_flow.rematch_requested.connect(_on_rematch_requested)
	# 出どころの種類に合わせて GameSource を作る（offline は BrWorld、online は BrNetClient）
	_source = make_source(_mode, OFFLINE_SEED, _map_kind_code)
	_flow.set_source(_source, _mode)
	print("起動: mode=%s connect=%s" % [_mode, _connect_address])
	# オンラインは参加が受理されるまで試合を始めない
	if _mode == "online":
		_connect_online()
		return
	# オフラインは試合と同じ seed・地形の種類で地形とミニマップを作る（online は seed が取れないため作らない）
	_flow.set_map(OFFLINE_SEED, _map_kind_code)
	_flow.start_match()

# {
#   "責務": { "make_source": "出どころの種類と seed と地形の種類から GameSource を作る" },
#   "処理": [
#     "offline なら BrWorld を作り、seed と地形の種類の番号を渡して試合を始める（start_offline）",
#     "online なら BrNetClient を作る（接続は _connect_online で行う）",
#     "それ以外、または拡張が読めなければ null を返す"
#   ],
#   "引数": {
#     "mode": "offline または online",
#     "seed_value": "offline の試合の seed。省略時は OFFLINE_SEED（online では使わない）",
#     "kind_code": "offline の試合の地形の種類の番号（MAP_KIND_ISLAND・MAP_KIND_RING）。省略時は島（online では使わない）"
#   },
#   "戻り値": { "source": "BrWorld・BrNetClient のいずれか。作れなければ null" },
#   "副作用": { "状態": "offline では BrWorld の試合が作られる" },
#   "補足": [
#     "OFFLINE_SEED は既存テスト（bridge_test・offline_match_test）と同じ値。起動時の既定の seed",
#     "BrWorld の step は GameFlow の advance_ticks が毎フレーム 60Hz の蓄積分だけ呼ぶ（offline のみ）"
#   ]
# }
func make_source(mode: String, seed_value: int = OFFLINE_SEED, kind_code: int = MAP_KIND_ISLAND) -> Object:
	if mode == "online":
		return ClassDB.instantiate("BrNetClient") as Object
	if mode == "offline":
		var world = ClassDB.instantiate("BrWorld")
		if world == null:
			print("ERROR: BrWorld を作れません（GDExtension の読み込みに失敗した可能性）")
			return null
		world.call("start_offline", seed_value, kind_code)
		return world
	return null

# {
#   "責務": { "_on_rematch_requested": "オフラインの結果画面で再戦が押された時、新しい seed の試合を作り直して降下から始める" },
#   "処理": [
#     "_mode が offline でなければ何もしない（オンラインの再戦は未対応）",
#     "再戦の回数を1つ増やし、OFFLINE_SEED にその回数を足した seed を作る（毎回違う配置になる）",
#     "make_source で新しい BrWorld を作り、_source に入れ替える",
#     "_flow に新しい source を set_source で渡し直し、新しい seed の地形を set_map で作り直す",
#     "start_match で降下から始める"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "_source": "新しい BrWorld に入れ替わる", "_rematch_count": "1 増える", "_flow": "試合が初期化され降下の段階に戻る" },
#   "エラー": { "作成失敗": "BrWorld を作れない時は表示し、試合を始めない" },
#   "補足": ["結果画面は GameFlow の _set_phase が降下の段階への移行時に隠す"]
# }
func _on_rematch_requested() -> void:
	# オンラインの再戦は今回は扱わない（ボタンも無効のまま）
	if _mode != "offline" or _flow == null:
		return
	# 再戦の回数を増やし、起動時の seed からずらした新しい seed を作る
	_rematch_count += 1
	var seed_value := OFFLINE_SEED + _rematch_count
	# 起動時と同じ手順で、新しい seed の BrWorld を作る
	_source = make_source("offline", seed_value, _map_kind_code)
	if _source == null:
		print("ERROR: 再戦の試合を作れません")
		return
	# 新しい source を渡し直し、降下の段階から始める
	_flow.set_source(_source, _mode)
	# 新しい seed の地形に作り直す（試合と同じ seed）
	_flow.set_map(seed_value, _map_kind_code)
	_flow.start_match()

# {
#   "責務": { "_connect_online": "トークンを読み、BrNetClient で専用サーバーへの接続を始める" },
#   "処理": [
#     "トークンファイルを読む（Connect.read_token）",
#     "読めれば _source の connect_server に接続先とトークンを渡し、参加の完了待ちにする",
#     "失敗したら _fail_online で画面に出す"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "通信": "接続を始める", "画面": "接続中かエラーを表示する", "_waiting_join": "接続を始められたら真にする" }
# }
func _connect_online() -> void:
	if _source == null:
		_fail_online("BrNetClient を作れません（GDExtension の読み込みに失敗した可能性）")
		return
	var read: Dictionary = Connect.read_token(_token_file)
	if read["error"] != "":
		_fail_online("トークンを読めません: %s" % read["error"])
		return
	if not _source.call("connect_server", _connect_address, read["token"]):
		_fail_online(String(_source.call("last_error")))
		return
	_waiting_join = true
	_join_sent = false
	_show_status(Connect.state_label(Connect.State.CONNECTING))

# {
#   "責務": { "_advance_join": "接続状態を見て参加要求を一度送り、参加が受理されたら試合を始める" },
#   "処理": [
#     "切断されていれば _fail_online で終える",
#     "接続済みでなければ待つ",
#     "接続済みで未送信なら join_server に表示名を渡す。送れなければ _fail_online で終える",
#     "get_self_state の player_id が 0 以上（参加応答を受けた）になったら表示を消し、_load_online_map で地形を読み込み、start_match を呼ぶ"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "通信": "参加要求を送る", "試合": "受理されたら地形を読み込んでから降下から始まる", "_waiting_join・_join_sent": "進み具合を保持する" },
#   "補足": ["サーバーは満員などで参加を断る時に切断するため、切断として扱う"]
# }
func _advance_join() -> void:
	var state := int(_source.call("connection_state"))
	if state == NET_DISCONNECTED:
		_fail_online(String(_source.call("last_error")))
		return
	if state != NET_CONNECTED:
		return
	if not _join_sent:
		if not _source.call("join_server", _player_name):
			_fail_online(String(_source.call("last_error")))
			return
		_join_sent = true
	var self_state: Dictionary = _source.call("get_self_state")
	if int(self_state.get("player_id", -1)) < 0:
		return
	_waiting_join = false
	_show_status("")
	print("参加: name=%s player_id=%d" % [_player_name, int(self_state["player_id"])])
	_load_online_map()
	_flow.start_match()

# {
#   "責務": { "_load_online_map": "参加が受理された後のオンラインの試合の地形を、map_info の seed と種類で読み込む" },
#   "処理": [
#     "map_info を読む。空の辞書（参加前・未接続）なら警告を出して戻る（地形は読み込まず、Island の既存の挙動のまま）",
#     "空でなければ seed と kind を _flow.set_map に渡して地形を作る"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "画面": "set_map により地形と環状道路の表示が作られる（空の時は作られない）", "標準出力": "空の時に警告を出す" }
# }
func _load_online_map() -> void:
	var map_info: Dictionary = _source.call("map_info")
	if map_info.is_empty():
		print("警告: 地形の情報（map_info）が空のため、地形を読み込まずに試合を始めます")
		return
	_flow.set_map(int(map_info["seed"]), int(map_info["kind"]))

# {
#   "責務": { "_fail_online": "online の接続・参加の失敗を画面と標準出力に出し、待ちをやめる" },
#   "処理": ["参加の完了待ちをやめる", "source があれば切断する", "失敗の表示と理由を画面に出す"],
#   "引数": { "reason": "失敗の理由" },
#   "戻り値": [],
#   "副作用": { "通信": "切断する", "画面": "エラーを表示する", "_waiting_join": "偽にする" }
# }
func _fail_online(reason: String) -> void:
	_waiting_join = false
	if _source != null:
		_source.call("disconnect_server")
	var message := "%s: %s" % [Connect.state_label(Connect.State.FAILED), reason]
	print(message)
	_show_status(message)

# {
#   "責務": { "_show_status": "接続の状況かエラーを画面の中央に出す（空文字なら隠す）" },
#   "処理": ["表示欄が無ければ、試合の画面より前面の CanvasLayer に作る", "文字を入れ、空なら隠す"],
#   "引数": { "text": "表示する文字列" },
#   "戻り値": [],
#   "副作用": { "子ノード": "初回に CanvasLayer と Label を追加する", "_status_label": "文字と表示の有無を変える" }
# }
func _show_status(text: String) -> void:
	if _status_label == null:
		var layer := CanvasLayer.new()
		layer.layer = 10
		add_child(layer)
		_status_label = Label.new()
		_status_label.set_anchors_preset(Control.PRESET_FULL_RECT)
		_status_label.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
		_status_label.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		_status_label.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		_status_label.mouse_filter = Control.MOUSE_FILTER_IGNORE
		layer.add_child(_status_label)
	_status_label.text = text
	_status_label.visible = text != ""

# {
#   "責務": { "_process": "オンラインの時だけ BrNetClient の poll を毎フレーム呼び、参加の完了待ちを進める" },
#   "処理": ["_mode が online で _source があれば poll(delta) を呼ぶ", "参加の完了待ちなら _advance_join を呼ぶ"],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": { "通信": "受信・送信を1フレーム分進める（イベントは GameFlow の take_events が取り出す）" },
#   "補足": ["オフラインでは何もしない。poll を呼ばないとイベントが届かないため、ここで呼ぶ"]
# }
func _process(delta: float) -> void:
	if _mode == "online" and _source != null:
		_source.call("poll", delta)
		if _waiting_join:
			_advance_join()
