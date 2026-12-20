# {
#   "責務": { "Main": "起動引数を解釈して GameSource（オフライン/オンライン）を決め、試合の画面を開始する" },
#   "フィールド": {
#     "_flow": "試合の流れを管理する GameFlow ノード。開始後に作られる",
#     "_source": "試合に使う GameSource（BrWorld または BrNetClient）。開始前は null",
#     "_mode": "offline または online",
#     "_connect_address": "--connect= で渡された host:port。未指定なら空文字",
#     "_token_file": "--token-file= で渡された接続トークンのパス。未指定なら空文字"
#   },
#   "処理": [
#     "起動引数を読む（--offline、--connect=、--token-file=、--server は無視して報告）。engine 側と -- の後ろの両方を読む",
#     "GameSource の種類を決める",
#     "game.tscn を読み込み、GameFlow に GameSource を渡して試合を始める"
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
# 接続トークンを読む補助（scripts/net/connect.gd）
const Connect := preload("res://scripts/net/connect.gd")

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
#     "--server= は無視して表示する"
#   ],
#   "引数": { "args": "起動引数の配列（OS.get_cmdline_args() の結果）" },
#   "戻り値": [],
#   "副作用": { "_mode": "決めた種類を保持する", "_connect_address": "接続先を保持する", "_token_file": "トークンのパスを保持する" }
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
#     "GameFlow に出どころの種類を渡し、試合を降下から始める"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "子ノード": "試合の画面を追加する" },
#   "エラー": { "読み込み失敗": "game.tscn を読めない場合は表示して戻る" }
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
	# 出どころの種類に合わせて GameSource を作る（offline は BrWorld、online は BrNetClient）
	_source = make_source(_mode)
	# オンラインは専用サーバーへの接続を試合の開始前に始める
	if _mode == "online" and _source != null:
		_connect_online()
	_flow.set_source(_source, _mode)
	print("起動: mode=%s connect=%s" % [_mode, _connect_address])
	_flow.start_match()

# {
#   "責務": { "make_source": "出どころの種類から GameSource を作る" },
#   "処理": [
#     "offline なら BrWorld を作り、固定シードで試合を始める（start_offline）",
#     "online なら BrNetClient を作る（接続は _connect_online で行う）",
#     "それ以外、または拡張が読めなければ null を返す"
#   ],
#   "引数": { "mode": "offline または online" },
#   "戻り値": { "source": "BrWorld・BrNetClient のいずれか。作れなければ null" },
#   "副作用": { "状態": "offline では BrWorld の試合が作られる" },
#   "補足": [
#     "OFFLINE_SEED は既存テスト（bridge_test・offline_match_test）と同じ値。本番の seed 決定は未実装",
#     "BrWorld の step は GameFlow の advance_ticks が毎フレーム 60Hz の蓄積分だけ呼ぶ（offline のみ）"
#   ]
# }
func make_source(mode: String) -> Object:
	if mode == "online":
		return ClassDB.instantiate("BrNetClient") as Object
	if mode == "offline":
		var world = ClassDB.instantiate("BrWorld")
		if world == null:
			print("ERROR: BrWorld を作れません（GDExtension の読み込みに失敗した可能性）")
			return null
		world.call("start_offline", OFFLINE_SEED)
		return world
	return null

# {
#   "責務": { "_connect_online": "トークンを読み、BrNetClient で専用サーバーへの接続を始める" },
#   "処理": [
#     "トークンファイルを読む（Connect.read_token）",
#     "読めれば _source の connect_server に接続先とトークンを渡す",
#     "失敗したら理由を表示する（試合は GameSource 無しでは進まないため、表示だけ残す）"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "通信": "接続を始める", "標準出力": "失敗の理由を表示する" }
# }
func _connect_online() -> void:
	var read: Dictionary = Connect.read_token(_token_file)
	if read["error"] != "":
		print("ERROR: トークンを読めません: %s" % read["error"])
		return
	if not _source.call("connect_server", _connect_address, read["token"]):
		print("ERROR: 接続を始められません: %s" % _source.call("last_error"))

# {
#   "責務": { "_process": "オンラインの時だけ BrNetClient の poll を毎フレーム呼び、通信を進める" },
#   "処理": ["_mode が online で _source があれば poll(delta) を呼ぶ"],
#   "引数": { "delta": "前フレームからの経過秒" },
#   "戻り値": [],
#   "副作用": { "通信": "受信・送信を1フレーム分進める（イベントは GameFlow の take_events が取り出す）" },
#   "補足": ["オフラインでは何もしない。poll を呼ばないとイベントが届かないため、ここで呼ぶ"]
# }
func _process(delta: float) -> void:
	if _mode == "online" and _source != null:
		_source.call("poll", delta)
