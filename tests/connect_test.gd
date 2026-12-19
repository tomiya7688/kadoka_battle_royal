# {
#   "責務": { "ConnectTest": "接続状態の遷移・表示文字列・トークンファイルの読み込みを検査する" },
#   "処理": ["static 関数を直接呼び、期待値と比べる", "トークンは user:// に一時ファイルを作って読ませ、後で消す"]
# }
extends "res://tests/test_case.gd"

# 検査対象のスクリプト（class_name を使わず、res:// パスで読む）
const Connect := preload("res://scripts/net/connect.gd")

# テストで使う一時ファイルのパス
const TMP_TOKEN_PATH := "user://connect_test_token.txt"

# {
#   "責務": { "_write_tmp": "テスト用のトークンファイルを、指定の中身で作る" },
#   "処理": ["user:// に書き込む"],
#   "引数": { "text": "書き込む中身" },
#   "戻り値": [],
#   "副作用": { "ファイル": "user://connect_test_token.txt を作る" }
# }
static func _write_tmp(text: String) -> void:
	var file := FileAccess.open(TMP_TOKEN_PATH, FileAccess.WRITE)
	file.store_string(text)
	file.close()

# {
#   "責務": { "_remove_tmp": "テスト用の一時ファイルを消す" },
#   "処理": ["user:// の一時ファイルを削除する（無ければ何もしない）"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "ファイル": "user://connect_test_token.txt を消す" }
# }
static func _remove_tmp() -> void:
	if FileAccess.file_exists(TMP_TOKEN_PATH):
		DirAccess.remove_absolute(ProjectSettings.globalize_path(TMP_TOKEN_PATH))

# {
#   "責務": { "test_next_state_start": "開始でどの状態からも接続中になることを検査する" },
#   "処理": ["接続中・失敗・切断の各状態から START で接続中になることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_next_state_start() -> void:
	for current in [Connect.State.CONNECTING, Connect.State.FAILED, Connect.State.DISCONNECTED]:
		check(Connect.next_state(current, Connect.Event.START) == Connect.State.CONNECTING, "START は接続中へ")

# {
#   "責務": { "test_next_state_failure": "接続中からの失敗は失敗へ移り、他の状態からは変わらないことを検査する" },
#   "処理": [
#     "接続中で FAILED なら失敗になる",
#     "失敗や切断の状態では FAILED の出来事を無視する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_next_state_failure() -> void:
	check(Connect.next_state(Connect.State.CONNECTING, Connect.Event.FAILED) == Connect.State.FAILED, "接続中の失敗は失敗へ")
	check(Connect.next_state(Connect.State.DISCONNECTED, Connect.Event.FAILED) == Connect.State.DISCONNECTED, "切断中の失敗は無視")
	check(Connect.next_state(Connect.State.FAILED, Connect.Event.FAILED) == Connect.State.FAILED, "失敗中の失敗は変わらない")

# {
#   "責務": { "test_next_state_disconnect": "接続中からの切断は切断へ移り、他の状態からは変わらないことを検査する" },
#   "処理": [
#     "接続中で DISCONNECTED なら切断になる",
#     "失敗の状態では DISCONNECTED の出来事を無視する"
#   ],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_next_state_disconnect() -> void:
	check(Connect.next_state(Connect.State.CONNECTING, Connect.Event.DISCONNECTED) == Connect.State.DISCONNECTED, "接続中の切断は切断へ")
	check(Connect.next_state(Connect.State.FAILED, Connect.Event.DISCONNECTED) == Connect.State.FAILED, "失敗中の切断は無視")

# {
#   "責務": { "test_state_label": "状態ごとの表示文字列を検査する" },
#   "処理": ["3つの状態の文字列が空でないこと、互いに違うことを確かめる", "未知の値は空文字になることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_state_label() -> void:
	var connecting: String = Connect.state_label(Connect.State.CONNECTING)
	var failed: String = Connect.state_label(Connect.State.FAILED)
	var disconnected: String = Connect.state_label(Connect.State.DISCONNECTED)
	check(connecting == "接続中", "接続中の表示")
	check(failed != "" and failed != connecting, "失敗の表示は別の文字列")
	check(disconnected != "" and disconnected != connecting and disconnected != failed, "切断の表示は別の文字列")
	check(Connect.state_label(99) == "", "未知の値は空文字")

# {
#   "責務": { "test_read_token_trims": "トークンファイルの前後の空白と改行が除かれることを検査する" },
#   "処理": ["前後に空白と改行のあるテキストを書き、読んだ結果が中身だけになることを確かめる", "後始末で一時ファイルを消す"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される", "ファイル": "一時ファイルを作って消す" }
# }
func test_read_token_trims() -> void:
	_write_tmp("  abc.DEF-123  \n")
	var result: Dictionary = Connect.read_token(TMP_TOKEN_PATH)
	check(result["error"] == "", "読めた時はエラーなし")
	check(result["token"] == "abc.DEF-123", "前後の空白と改行を除いたトークン")
	_remove_tmp()

# {
#   "責務": { "test_read_token_missing": "存在しないファイルはエラーになることを検査する" },
#   "処理": ["存在しないパスを読み、error が空でなく token が空であることを確かめる"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される" }
# }
func test_read_token_missing() -> void:
	_remove_tmp()
	var result: Dictionary = Connect.read_token(TMP_TOKEN_PATH)
	check(result["error"] != "", "存在しない時はエラー")
	check(result["token"] == "", "存在しない時はトークンが空")

# {
#   "責務": { "test_read_token_blank": "空白だけのファイルはエラーになることを検査する" },
#   "処理": ["空白と改行だけを書き、読むとエラーになることを確かめる", "後始末で一時ファイルを消す"],
#   "引数": {},
#   "戻り値": [],
#   "副作用": { "failures": "検査が失敗すると記録される", "ファイル": "一時ファイルを作って消す" }
# }
func test_read_token_blank() -> void:
	_write_tmp(" \n\t ")
	var result: Dictionary = Connect.read_token(TMP_TOKEN_PATH)
	check(result["error"] != "", "空白だけはエラー")
	check(result["token"] == "", "空白だけならトークンは空")
	_remove_tmp()
