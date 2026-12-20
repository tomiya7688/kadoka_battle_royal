# バトルロワイヤル（Godot 4.4.1 ＋ Rust）

3D FPS のバトルロワイヤルです。クライアントは Godot 4.4.1（GDScript）、共有ロジックと専用サーバーは Rust で作ります。オフライン（プレイヤー1人＋ボット19体）と、専用サーバーに接続するオンラインの両方で動かします。

作者: Tomiya

## 1. 必要なもの

- Rust stable（1.94 以上。確認環境は cargo 1.97.0）。`rust-toolchain.toml` で channel は `stable` です。
- Godot 4.4.1（stable）。実行ファイルのパスを `GODOT_BIN` 環境変数で指定できます（テスト用スクリプトと統合試験が使います）。
- Linux か Windows。サーバーは Godot なしで動きます。

## 2. ビルド

```bash
# GDExtension（br_gdext）を release でビルドし、bin/ に共有ライブラリを置く
tools/build_ext.sh

# ワークスペース全体をビルドする（br_server を含む）
cargo build --workspace

# 専用サーバー br_server を release でビルドする（統合試験が使う）
cargo build --release -p br_server
```

`tools/build_ext.sh` は OS に応じて `libbr_gdext.so`（Linux）・`br_gdext.dll`（Windows）・`libbr_gdext.dylib`（macOS）を `bin/` にコピーします。対応していない OS では終了します。

## 3. オフライン起動

Godot で本プロジェクトを開き、メインシーン `scenes/main.tscn` を実行します。コマンドラインからは次のように起動します。

```bash
godot --path . -- --offline
```

`--offline` は開始画面を飛ばしてオフラインで始めます。`scripts/main.gd` が起動引数を読みます。

## 4. サーバーの起動

専用サーバーは `br_server` です。サブコマンドは `keygen`・`token`・`bench` があります。`check` は未実装で、終了コード 2 を返します。

### 4.1 設定ファイル

```bash
cp deploy/server.example.toml server.toml
```

`deploy/server.example.toml` の主な項目は次のとおりです。

| 節 | 項目 | 既定値 | 意味 |
| --- | --- | --- | --- |
| `[server]` | `bind` | `0.0.0.0:7777` | UDP の待受アドレス |
| `[server]` | `public_addr` | `""` | トークンに入れる公開アドレス。NAT 越しでは必須 |
| `[server]` | `key_file` | `server.key` | 秘密鍵ファイル（`keygen` で作る） |
| `[server]` | `max_clients` | `100` | 同時接続の最大数 |
| `[match]` | `players_per_match` | `20` | 1 試合の人数（ボット含む） |
| `[auth]` | `mode` | `secure` | `secure` は鍵つきトークンで検証する。`unsecure` は LAN 試験用で、起動時に警告を出す |

未知のキーはエラーになります。キーを消すと既定値を使います。

### 4.2 鍵の作成

```bash
./target/release/br_server keygen --out server.key
```

既存のファイルがあると失敗します（終了コード 1）。鍵の中身は表示しません。

### 4.3 接続トークンの発行

```bash
./target/release/br_server token --config server.toml --name Alice --ttl 24h > alice.token
```

- トークン（base64）は標準出力に出ます。発行の旨は標準エラーに出ます。
- 接続先は `public_addr` があればそれを使い、なければ `bind` を使います。
- `--ttl` は有効時間です（例: `24h`）。既定は `24h`。
- トークンは秘密として扱い、共有先だけに渡してください。

### 4.4 起動

```bash
./target/release/br_server --config server.toml
```

`--config` の既定は `server.toml` です。Ctrl+C か SIGTERM で停止します。

### 4.5 オンラインでクライアントを接続

```bash
godot --path . -- --connect=203.0.113.10:7777 --token-file=alice.token
```

`--connect=` に接続先（host:port）、`--token-file=` にトークンファイルを渡します。

## 5. テスト

```bash
# Rust の単体・結合テスト（ワークスペース全体）
cargo test --workspace

# Godot のヘッドレステスト（GODOT_BIN に Godot の実行ファイルを指定する）
GODOT_BIN=/path/to/Godot_v4.4.1-stable_linux.x86_64 tools/run_tests.sh

# 2 プロセス統合試験（br_server と headless Godot クライアント 2 つ）
GODOT_BIN=/path/to/Godot_v4.4.1-stable_linux.x86_64 tests/integration/two_process.sh
```

- `tests/integration/two_process.sh` は `target/release/br_server` が必要です。`BR_SERVER`・`PORT`（既定 17777）・`TIMEOUT_S`（既定 120）で変えられます。
- 終了コードは 0 が成功、1 が段階の失敗、2 が両者の結果の不一致です。

## 6. 文書の入口

- `docs/README.md`: 文書の目次（予定。現時点では未作成です）。
- `docs/spec/battle-royale/`: 機能の仕様と設計です。
  - `design.md`: 全体設計（技術選定・通信・運用・テスト）。
  - `game-design.md`: ルールと数値の正本。
  - `requirements.md`: 要件。
  - `tasks.md`: 作業の一覧。

## 7. 未対応の機能

次の機能は現時点で未対応です。

- command チャンネルの処理: 参加（`Join`）以外の command（拾う・武器切替・リロード・再戦希望など）は受け取っても捨てます。
- 切断の脱落化: 切断された参加者を試合から外す処理は、設計どおりには完成していません。
- 拾得の送信: 拾得物を拾う操作をサーバーへ送る処理は未対応です。
- `br_server check`: 未実装です（終了コード 2）。
