#!/usr/bin/env bash
# 配布物を dist/linux にまとめ、dist/br-linux-x86_64.tar.gz を作る。
# 含むもの: br-server・libbr_gdext.so・server.example.toml・README.md・SHA256SUMS。
# 署名は環境変数 BR_GPG_KEY_ID が指定された時だけ行う（鍵・証明書はリポジトリに置かない）。
# 署名や検証が失敗したら、配布物を一切残さず終了コード非0で終わる。
# 任意の環境変数: GODOT_BIN・BR_GODOT_PRESET（両方あり、export_presets.cfg もある時だけクライアントを書き出す）。
set -eu

# プロジェクトのルート（このスクリプトの1つ上）
PROJECT_DIR="$(cd "$(dirname "$0")/.." && pwd)"
cd "$PROJECT_DIR"

DIST_DIR="$PROJECT_DIR/dist"
OUT_DIR="$DIST_DIR/linux"
STAGE_ROOT="$DIST_DIR/.staging"
STAGE_DIR="$STAGE_ROOT/linux"
TARBALL="$DIST_DIR/br-linux-x86_64.tar.gz"
PARTIAL_TARBALL="$TARBALL.partial"

# 途中で失敗しても作りかけの配布物を残さない（正常終了時は後始末しても中身は無い）
cleanup() {
    rm -rf "$STAGE_ROOT" "$PARTIAL_TARBALL"
}
trap cleanup EXIT

# 前回の配布物を消してから作り直す
rm -rf "$OUT_DIR" "$TARBALL" "$STAGE_ROOT"
mkdir -p "$STAGE_DIR"

# 1. br-server を release でビルドする
cargo build --release -p br_server

# 2. libbr_gdext.so を release でビルドし bin/ に置く（既存スクリプトを呼ぶ）
bash tools/build_ext.sh

# 3. 配布物を仮置き場にコピーする
cp target/release/br_server "$STAGE_DIR/br-server"
chmod +x "$STAGE_DIR/br-server"
cp bin/libbr_gdext.so "$STAGE_DIR/libbr_gdext.so"
cp deploy/server.example.toml "$STAGE_DIR/server.example.toml"

# 4. クライアントの書き出し（Godot 実行ファイルと書き出し設定があった時だけ）
if [ -n "${GODOT_BIN:-}" ] && [ -x "${GODOT_BIN:-}" ] && [ -f export_presets.cfg ] && [ -n "${BR_GODOT_PRESET:-}" ]; then
    mkdir -p "$STAGE_DIR/client"
    "$GODOT_BIN" --headless --path "$PROJECT_DIR" --export-release "$BR_GODOT_PRESET" "$STAGE_DIR/client/br-client"
    echo "クライアントを書き出しました: $STAGE_DIR/client/br-client"
else
    echo "クライアントの書き出しはスキップしました（GODOT_BIN・BR_GODOT_PRESET・export_presets.cfg のいずれかが無い）"
fi

# 5. README を作る（使い方と署名の扱い）
cat > "$STAGE_DIR/README.md" <<'EOF'
# br-server 配布物（Linux x86_64）

## 中身
- `br-server`: 専用サーバー本体
- `libbr_gdext.so`: Godot 拡張（クライアント用。サーバーだけなら不要）
- `server.example.toml`: 設定の例
- `SHA256SUMS`: 各ファイルの SHA256 値
- `SHA256SUMS.asc`: SHA256SUMS の署名（署名ありのビルドだけ）
- `client/`: Godot クライアント（書き出しに成功したビルドだけ）

## 署名と検証
- 署名は作者の鍵で行い、`SHA256SUMS.asc` を付けます。
- 未署名のビルドでは `SHA256SUMS.asc` がありません。この場合は改ざんの検出（SHA256 の一致）しかできず、作者による真正性は保証されません。
- 検証の手順:

```
tar -xzf br-linux-x86_64.tar.gz
cd linux
sha256sum -c SHA256SUMS
gpg --verify SHA256SUMS.asc SHA256SUMS   # 署名ありの場合。作者の公開鍵を事前に取り込んでおく
```

## 使い方（サーバー）
1. 秘密鍵を作る（初回だけ）: `./br-server keygen --out server.key`
2. 設定を作る: `cp server.example.toml server.toml` の後、必要な項目を編集する（キーを消すと既定値になります）。
3. 設定を検査する: `./br-server check --config server.toml`
4. 参加用トークンを発行する: `./br-server token --config server.toml --name 名前 --ttl 24h`
5. サーバーを起動する: `./br-server --config server.toml`

UDP の待受ポートは `server.toml` の `bind`（既定 7777）です。ファイアウォールで開けてください。
EOF

# 6. SHA256SUMS を作って検証する
(
    cd "$STAGE_DIR"
    find . -type f ! -name 'SHA256SUMS*' -printf '%P\0' | sort -z | xargs -0 sha256sum > SHA256SUMS
    sha256sum -c SHA256SUMS
)

# 7. 署名（BR_GPG_KEY_ID が指定された時だけ）。失敗すれば set -e で止まり、配布物は残らない
if [ -n "${BR_GPG_KEY_ID:-}" ]; then
    (
        cd "$STAGE_DIR"
        gpg --batch --yes --armor --local-user "$BR_GPG_KEY_ID" --detach-sign --output SHA256SUMS.asc SHA256SUMS
        gpg --batch --verify SHA256SUMS.asc SHA256SUMS
    )
    echo "署名しました（鍵: BR_GPG_KEY_ID で指定）"
else
    echo "未署名です（BR_GPG_KEY_ID が未指定）"
fi

# 8. tar.gz を作り、最後に dist/linux へ移す
tar -C "$STAGE_ROOT" -czf "$PARTIAL_TARBALL" linux
mv "$PARTIAL_TARBALL" "$TARBALL"
mv "$STAGE_DIR" "$OUT_DIR"

echo "配布物を作りました: $OUT_DIR と $TARBALL"
ls "$OUT_DIR"
