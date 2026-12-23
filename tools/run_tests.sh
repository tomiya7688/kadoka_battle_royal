#!/usr/bin/env bash
# Godot のヘッドレステストを実行し、終了コードを決める。
# 目的: ng=0 でも Godot 側のエラー（SCRIPT ERROR・ERROR:・Parse Error・Failed to load）が出ていれば失敗にする。
# GODOT_BIN が無ければ既定の実行ファイルを使う。
set -u

# 既定の Godot 実行ファイル（scratchpad 配置）
DEFAULT_GODOT_BIN="/tmp/claude-0/s/800276337018/scratchpad/godot/Godot_v4.4.1-stable_linux.x86_64"
GODOT_BIN="${GODOT_BIN:-$DEFAULT_GODOT_BIN}"

# 失敗扱いにするエラー行のパターン（ERE）
# 既知の無害な行は現状ないため除外は設けない。除外が必要になったら、ここに理由を書いて grep -v で外す。
ERROR_PATTERN='SCRIPT ERROR|ERROR:|Parse Error|Failed to load'

# プロジェクトのルート（このスクリプトの1つ上）
PROJECT_DIR="$(cd "$(dirname "$0")/.." && pwd)"

# Godot の標準出力と標準エラーを一時ファイルに保存する（画面にも流す）
LOG_FILE="$(mktemp)"
trap 'rm -f "$LOG_FILE"' EXIT

"$GODOT_BIN" --headless --path "$PROJECT_DIR" --script tests/run_tests.gd 2>&1 | tee "$LOG_FILE"
GODOT_STATUS=${PIPESTATUS[0]}

# エラー行を検出する（検出は ng 件数とは別に行う）
ERROR_LINES="$(grep -E "$ERROR_PATTERN" "$LOG_FILE" || true)"
if [ -n "$ERROR_LINES" ]; then
    ERROR_COUNT="$(printf '%s\n' "$ERROR_LINES" | wc -l)"
    echo "失敗: Godot のエラー出力を ${ERROR_COUNT} 件検出しました"
    printf '%s\n' "$ERROR_LINES" | sed 's/^/  検出: /'
fi

# 終了コードの決定: Godot が失敗、またはエラー行があれば 1
if [ "$GODOT_STATUS" -ne 0 ] || [ -n "$ERROR_LINES" ]; then
    exit 1
fi
exit 0
