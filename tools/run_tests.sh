#!/usr/bin/env bash
# Godot のヘッドレステストを実行し、終了コードをそのまま返す。
# GODOT_BIN が無ければ既定の実行ファイルを使う。
set -u

# 既定の Godot 実行ファイル（scratchpad 配置）
DEFAULT_GODOT_BIN="/tmp/claude-0/s/800276337018/scratchpad/godot/Godot_v4.4.1-stable_linux.x86_64"
GODOT_BIN="${GODOT_BIN:-$DEFAULT_GODOT_BIN}"

# プロジェクトのルート（このスクリプトの1つ上）
PROJECT_DIR="$(cd "$(dirname "$0")/.." && pwd)"

"$GODOT_BIN" --headless --path "$PROJECT_DIR" --script tests/run_tests.gd
exit $?
