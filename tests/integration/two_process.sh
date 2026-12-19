#!/usr/bin/env bash
# 2 プロセス統合試験。br-server（release）を一時設定で起動し、headless Godot クライアント 2 つを参加・降下・戦闘・勝敗まで進めて、両者の結果（勝者・順位）が一致するかを検査する。
# 使い方: tests/integration/two_process.sh
# 環境変数: GODOT_BIN（Godot の実行ファイル）、BR_SERVER（br-server の実行ファイル。既定はリポジトリの release ビルド）、PORT（UDP の待受ポート。既定 17777）、TIMEOUT_S（クライアントの制限秒数。既定 120）
# 終了コード: 0 両者の結果が一致、1 いずれかの段階が失敗、2 結果が不一致
set -u

# {
#   "責務": { "cleanup": "起動したサーバーを止め、一時ディレクトリを消す" },
#   "処理": [
#     "サーバーが生きていれば SIGTERM で止めて終了を待つ",
#     "一時ディレクトリがあれば消す",
#     "元の終了コードをそのまま返す"
#   ],
#   "引数": {},
#   "戻り値": "元の終了コード",
#   "副作用": { "プロセス": "br-server を止める", "ファイル": "一時ディレクトリを消す" }
# }
cleanup() {
	local rc=$?
	if [[ -n "${SERVER_PID:-}" ]] && kill -0 "$SERVER_PID" 2>/dev/null; then
		kill "$SERVER_PID" 2>/dev/null
		wait "$SERVER_PID" 2>/dev/null
	fi
	if [[ -n "${WORK:-}" && -d "$WORK" ]]; then
		rm -rf "$WORK"
	fi
	exit "$rc"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

# {
#   "責務": { "fail": "失敗の理由を標準エラーに出し、終了コード 1 で終える" },
#   "処理": ["理由を標準エラーへ出す", "EXIT トラップ（cleanup）に任せて終了コード 1 で抜ける"],
#   "引数": { "$*": "失敗の理由" },
#   "戻り値": "終了コード 1",
#   "副作用": { "終了": "exit 1 で抜ける" }
# }
fail() {
	echo "FAIL: $*" >&2
	exit 1
}

# プロジェクトのルート（tests/integration の 2 つ上）
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# 既定の Godot 実行ファイル（tools/run_tests.sh と同じ）
DEFAULT_GODOT_BIN="/tmp/claude-0/s/800276337018/scratchpad/godot/Godot_v4.4.1-stable_linux.x86_64"
GODOT_BIN="${GODOT_BIN:-$DEFAULT_GODOT_BIN}"
BR_SERVER="${BR_SERVER:-$ROOT/target/release/br_server}"
PORT="${PORT:-17777}"
TIMEOUT_S="${TIMEOUT_S:-120}"

[[ -x "$BR_SERVER" ]] || fail "br-server が見つかりません: $BR_SERVER（cargo build --release -p br_server）"
[[ -x "$GODOT_BIN" ]] || fail "Godot が見つかりません: $GODOT_BIN（GODOT_BIN で指定）"

# 一時ディレクトリ（設定・鍵・トークン・ログをここに置く）
WORK="$(mktemp -d)"
SERVER_PID=""

# 鍵と設定を作る。2 人だけの試合（ボットなし）で、開始待ちは 0 秒にする。
"$BR_SERVER" keygen --out "$WORK/server.key" >/dev/null || fail "鍵の作成に失敗"
cat >"$WORK/server.toml" <<EOF
[server]
bind = "127.0.0.1:$PORT"
key_file = "$WORK/server.key"

[match]
players_per_match = 2
max_rooms = 1
fill_with_bots = false
start_delay_s = 0
min_humans = 2

[log]
level = "info"

[auth]
mode = "secure"
EOF

# 接続トークンを 2 つ発行する（標準出力がトークン本体）
"$BR_SERVER" token --config "$WORK/server.toml" --name A --ttl 1h >"$WORK/a.token" 2>"$WORK/token_a.err" || fail "トークン A の発行に失敗: $(cat "$WORK/token_a.err")"
"$BR_SERVER" token --config "$WORK/server.toml" --name B --ttl 1h >"$WORK/b.token" 2>"$WORK/token_b.err" || fail "トークン B の発行に失敗: $(cat "$WORK/token_b.err")"

# サーバーを起動し、すぐ落ちていないか確認する
"$BR_SERVER" --config "$WORK/server.toml" >"$WORK/server.out" 2>"$WORK/server.err" &
SERVER_PID=$!
sleep 1
kill -0 "$SERVER_PID" 2>/dev/null || fail "サーバーが起動直後に終了しました: $(tail -n 5 "$WORK/server.err" "$WORK/server.out" 2>/dev/null)"
echo "サーバーを起動しました（port $PORT, pid $SERVER_PID）"

# クライアント 2 つを並べて起動する（それぞれ制限秒数つき。外側の timeout は保険）
run_client() {
	local name="$1" token="$2" out="$3"
	timeout "$((TIMEOUT_S + 60))" "$GODOT_BIN" --headless --path "$ROOT" \
		--script scripts/net/headless_client.gd -- \
		--address "127.0.0.1:$PORT" --token-file "$token" --name "$name" --timeout-s "$TIMEOUT_S" \
		>"$out" 2>&1
}
run_client A "$WORK/a.token" "$WORK/a.out" &
PID_A=$!
run_client B "$WORK/b.token" "$WORK/b.out" &
PID_B=$!

wait "$PID_A"
RC_A=$?
wait "$PID_B"
RC_B=$?
echo "クライアント A の終了コード: $RC_A"
echo "クライアント B の終了コード: $RC_B"

# 失敗したクライアントの末尾だけを見せる
for who in a b; do
	if [[ "$who" == a && "$RC_A" -ne 0 ]] || [[ "$who" == b && "$RC_B" -ne 0 ]]; then
		echo "--- クライアント ${who^^} の末尾 ---"
		tail -n 8 "$WORK/$who.out"
	fi
done
if [[ "$RC_A" -ne 0 || "$RC_B" -ne 0 ]]; then
	echo "--- サーバーの末尾 ---"
	tail -n 8 "$WORK/server.out" 2>/dev/null
	fail "クライアントが結果まで進みませんでした（A=$RC_A, B=$RC_B）"
fi

# 結果行（RESULT）を取り出して表示し、一致を調べる
RES_A="$(grep '^RESULT ' "$WORK/a.out" | tail -n 1)"
RES_B="$(grep '^RESULT ' "$WORK/b.out" | tail -n 1)"
echo "A: ${RES_A:-（RESULT 行なし）}"
echo "B: ${RES_B:-（RESULT 行なし）}"
[[ -n "$RES_A" && -n "$RES_B" ]] || fail "RESULT 行が無い"

if [[ "$RES_A" == "$RES_B" ]]; then
	echo "一致: 両者の勝者・順位が同じです"
	exit 0
fi
echo "不一致: 両者の勝者・順位が違います" >&2
exit 2
