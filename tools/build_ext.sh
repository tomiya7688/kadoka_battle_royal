#!/usr/bin/env bash
# br_gdext を release でビルドし、共有ライブラリを bin/ にコピーする。
# OS ごとに拡張子が異なるので、uname の結果で .so・.dll・.dylib を選ぶ。
set -eu

# プロジェクトのルート（このスクリプトの1つ上）
PROJECT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$PROJECT_DIR"

cargo build -p br_gdext --release

# 出力先の共有ライブラリ名を OS から決める
case "$(uname -s)" in
    Linux*)
        SRC="target/release/libbr_gdext.so"
        DST="bin/libbr_gdext.so"
        ;;
    MINGW*|MSYS*|CYGWIN*|Windows_NT*)
        SRC="target/release/br_gdext.dll"
        DST="bin/br_gdext.dll"
        ;;
    Darwin*)
        SRC="target/release/libbr_gdext.dylib"
        DST="bin/libbr_gdext.dylib"
        ;;
    *)
        echo "未対応の OS です: $(uname -s)" >&2
        exit 1
        ;;
esac

mkdir -p bin
cp "$SRC" "$DST"
chmod +x "$DST"
echo "コピーしました: $DST"
