# 接続状態の遷移と表示、トークンファイルの読み込みを担当する（W4-8）。
#
# 補足: 接続そのもの（renet への接続）は後の BrNetClient（W4-7）で繋ぐ。ここは純粋なロジックだけを持つ。
# 補足: 接続状態は「接続中」「失敗」「切断」の3つ。開始で接続中になり、接続中からだけ失敗・切断へ移る。
# {
#   "責務": { "ConnectState": "オンライン接続の状態（接続中・失敗・切断）の列挙と、遷移・表示・トークン読込の純粋計算" },
#   "処理": ["状態と出来事から次の状態を求める", "状態を表示用の文字列にする", "トークンファイルを読んで検査する"],
#   "補足": ["class_name は付けない（テストで res:// パスから読むため）"]
# }
extends RefCounted

# 接続状態の列挙
enum State { CONNECTING, FAILED, DISCONNECTED }

# 状態を変える出来事の列挙
enum Event { START, FAILED, DISCONNECTED }

# {
#   "責務": { "next_state": "現在の状態と出来事から、次の状態を求める（純粋計算）" },
#   "処理": [
#     "START なら接続中へ移る（どの状態からでも再接続できる）",
#     "FAILED と DISCONNECTED は接続中の時だけ、失敗・切断へ移る",
#     "それ以外の組み合わせでは状態を変えない"
#   ],
#   "引数": {
#     "current": "現在の状態（State）",
#     "event": "起きた出来事（Event）"
#   },
#   "戻り値": { "state": "次の状態（State）" },
#   "副作用": {}
# }
static func next_state(current: int, event: int) -> int:
	# 開始はどの状態からでも接続中になる
	if event == Event.START:
		return State.CONNECTING
	# 接続中でない時の失敗・切断は無視する
	if current != State.CONNECTING:
		return current
	if event == Event.FAILED:
		return State.FAILED
	if event == Event.DISCONNECTED:
		return State.DISCONNECTED
	return current

# {
#   "責務": { "state_label": "接続状態を画面に出す日本語の文字列にする（純粋計算）" },
#   "処理": ["状態ごとの文字列を返す", "未知の値は空文字にする"],
#   "引数": { "state": "接続状態（State）" },
#   "戻り値": { "label": "表示用の文字列。未知の値は空文字" },
#   "副作用": {}
# }
static func state_label(state: int) -> String:
	# 状態ごとの表示を返す
	match state:
		State.CONNECTING:
			return "接続中"
		State.FAILED:
			return "接続に失敗しました"
		State.DISCONNECTED:
			return "切断されました"
	return ""

# {
#   "責務": { "read_token": "トークンファイルを読み、前後の空白を除いたトークン文字列を返す" },
#   "処理": [
#     "ファイルが存在しなければエラーを返す",
#     "ファイルを開けなければエラーを返す",
#     "テキストの前後の空白を除く",
#     "空ならエラーを返す",
#     "得たトークンを返す"
#   ],
#   "引数": { "path": "トークンファイルのパス（res:// か user:// か絶対パス）" },
#   "戻り値": {
#     "result": "{ token: トークン文字列, error: 問題の説明（無ければ空文字） }"
#   },
#   "副作用": { "ファイル": "読み込みのみ。書き換えない" },
#   "エラー": {
#     "存在しない": "error に説明を入れ、token は空文字",
#     "開けない": "error に説明を入れ、token は空文字",
#     "空": "error に説明を入れ、token は空文字"
#   }
# }
static func read_token(path: String) -> Dictionary:
	# 存在しないファイルはエラーにする
	if not FileAccess.file_exists(path):
		return {"token": "", "error": "トークンファイルが見つかりません"}
	var file := FileAccess.open(path, FileAccess.READ)
	if file == null:
		return {"token": "", "error": "トークンファイルを開けません"}
	# 前後の空白（改行を含む）を除く
	var text := file.get_as_text().strip_edges()
	file.close()
	if text == "":
		return {"token": "", "error": "トークンファイルが空です"}
	return {"token": text, "error": ""}
