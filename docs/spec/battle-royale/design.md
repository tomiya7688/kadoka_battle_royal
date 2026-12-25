# バトルロワイヤル 全体設計（Godot 4.4.1 ＋ Rust）

- 目的: 3DFPSバトルロワイヤルを、Godot 4.4.1（GDScript）と Rust（GDExtension・専用サーバー）で作り、オフライン（プレイヤー1人＋ボット24体）とオンライン（専用サーバー＋複数クライアント）の両方で動かすための全体構成・通信設計・運用・テスト・性能目標を定めます。
- 状態: 草案
- 最終確認日: 2026-12-24

ルールと数値の正本は [game-design.md](game-design.md)、要件は [requirements.md](requirements.md)、作業の一覧は [tasks.md](tasks.md) です。本書は「どう作るか」だけを書き、ゲームの数値は書き写さずに game-design.md を参照します。以前の「GDScriptのみ・Godot標準マルチプレイ」の設計は、速度と運用性のために破棄しました。

> 要件との差分: requirements.md の「ブラウザで動く」「オンライン対戦はスコープ外」は、本設計の決定（デスクトップ実行・オンライン対応）で置き換わります。更新は W6-1 で行います。

## 1. 技術選定

| 項目 | 決定 |
| --- | --- |
| クライアント | Godot 4.4.1（stable）。画面・入力・UI・演出・試合の流れは GDScript |
| 高速化が必要な処理 | Rust。ボット判断、弾道・ヒット判定、ストーム計算、移動の物理計算、マップ生成、拾得抽選を共有コア crate `br_core` に置く |
| Godot との橋渡し | GDExtension。crate は `godot`（gdext。版 0.5.6、feature `api-4-4`）。Rust 1.94 以上が必要（確認環境は cargo 1.97.0） |
| 専用サーバー | Rust の単一バイナリ `br-server`（Godot 不要） |
| 通信 | UDP。`renet` 2.0.1 ＋ `renet_netcode` 2.0.1（netcode 方式の接続トークン） |
| 乱数 | 決定的 RNG。`rand_pcg` 0.10.3（PCG）。シードから全て再現する |
| 数学 | 三角関数などは `libm` 0.2.16（純 Rust）で計算し、OS 差を避ける |
| 直列化 | `serde` 1.0.230 ＋ `postcard` 1.2.0（安定版。2.0 は rc のため使わない） |
| マップファイル（JSON） | `serde_json` 1.0.157。`br_gdext` だけが使う。`br_core` には入れない（[map-editor.md](map-editor.md) 段階1） |
| 設定・CLI・ログ | `toml` 1.2.3、`clap` 4.6.10、`tracing` 0.1.45、`tracing-subscriber` 0.3.24、`ctrlc` 3.5.4、`base64` 0.23.1 |
| 権威 | サーバー権威（ダメージ・拾得・ストーム・試合進行・勝敗はサーバーが判定する） |
| アセット | 外部素材なし。プリミティブと生成地形のみ |

版は 2026-12-19 に `cargo info` で確認した最新の安定版です。実装時は `Cargo.lock` を固定します。C++ は使いません。

### 1.1 理由

- Godot は描画・入力・UI・書き出しが完成しており、GDScript は画面と流れの記述が短く済みます。重い計算だけを Rust に出すと、両方の長所を取れます。
- ボット24体の判断、弾道のヒット判定、マップ生成は繰り返しが多く、GDScript では負荷が高い処理です。Rust なら同じ処理を桁違いに速くできます。
- 同じ `br_core` を「GDExtension（クライアント・オフライン）」「専用サーバー」「cargo test」で共有するので、ルールの二重実装がなく、サーバーとクライアントの食い違いが起きにくくなります。
- `renet` はゲーム向けの UDP ライブラリで、チャンネル（信頼・順序・非信頼の別）、切断検知、帯域制御を持ちます。`renet_netcode` は鍵つきの接続トークン（netcode 方式）を提供するので、DB や認証サーバーなしで「招待を持つ人だけが接続できる」状態を作れます。Windows・Linux の両方で動きます。
- Rust は安全な Rust を基本とします。**自分のコードに `unsafe` は書きません**。`br_core` と `br_server` は `#![forbid(unsafe_code)]` を付けます。`br_gdext` は gdext のマクロと `unsafe impl ExtensionLibrary` のように gdext が要求する境界の宣言だけを許し、それ以外は `#![deny(unsafe_code)]` で禁止します。

### 1.2 却下した代替案

| 代替案 | 却下の理由 |
| --- | --- |
| Godot 製サーバーのみ（ヘッドレス Godot） | 利用者が Godot の実行ファイルとプロジェクトを用意する必要があり、運用が重い。1プロセスで複数試合を回す効率が低く、GDScript は24体のボット判断に遅い |
| C++（GDExtension） | 手動のメモリ管理が必要で、安全性の方針（自分のコードは安全な Rust）に合わない。専用サーバー用にも別途 C++ を書く負担が大きい |
| Unity | エディタとライセンス管理が必要で、クラウド・CI での自動実行と専用サーバーの準備が重い。通信は別パッケージが要る |
| Unreal Engine | 導入容量・ビルド時間が大きく、プリミティブ中心の小規模ゲームには過剰 |
| Three.js（旧設計） | 3DFPS の負荷に耐えない懸念があり、物理・通信・サーバーを自作する量が多い |
| Godot 標準の ENet＋RPC | 専用サーバーを Godot にする前提になり、運用要件（バイナリ1つ）を満たせない |
| 自作 UDP | 接続トークン・チャンネル・切断処理を自作する量が多い。`renet` で足りる |

### 1.3 物理エンジン（Jolt）

- 決定: Godot の 3D 物理エンジンに Jolt Physics を指定します（`physics/3d/physics_engine` の値 1）。Godot 4.4.1 の列挙（DEFAULT・Jolt Physics・GodotPhysics3D・Dummy）で、値 1 は Jolt Physics を指します（0 始まりで 2 番目の項目）。ヘッドレスで設定値を読み、この対応を確認済みです。
- 役割の分担: 判定は `br_core` が行い、Jolt は演出だけに使います。Jolt は剛体・ラグドールなど演出にだけ使い、判定（移動・弾道・ダメージ・拾得・ストーム）は `br_core` で行います。`br_core` の計算が正本です。拾得物の表示は Godot の物理を使いません。
- 理由: サーバーとクライアントの判定を同じ Rust コードに揃えるため（1.1 参照）。Jolt の物理状態は試合の状態（`state_hash`）に含めず、決定性の対象外とします。
- 注意: 演出の物理は試合の結果に影響させません。Godot 側で Jolt の剛体を判定に使うと、サーバーとの食い違いが生じます。
- 確認: 設定は `project.godot` に置きます。値 1 が Jolt Physics を指すことを、ヘッドレスで設定値を読んで確認済みです。Jolt の実際の起動は、`tools/run_tests.sh` の全試験が通ることで確かめます。

## 2. 構成と依存方向

```text
            ┌──────────────────────────────┐
            │ br_core（純粋 Rust）         │  描画・Godot・ネットワークに依存しない
            │ マップ/移動/弾道/ストーム/    │  外部 crate は rand_pcg・libm・
            │ 武器/拾得/ボット/試合/RNG/    │  serde・postcard のみ
            │ プロトコル型/ワールド         │
            └───────▲──────────────▲───────┘
                    │              │
      ┌─────────────┴───┐      ┌───┴──────────────────┐
      │ br_gdext        │      │ br_server            │  ＋ renet / renet_netcode
      │ （GDExtension） │      │ （br-server バイナリ）│  ＋ toml / clap / tracing
      │ ＋ godot(gdext) │      └──────────────────────┘
      │ ＋ renet client │
      └───────▲─────────┘
              │ クラスの呼び出し
      ┌───────┴─────────┐
      │ GDScript        │  画面・入力・HUD・演出・流れ
      └─────────────────┘
```

- 依存方向は **br_core ← br_gdext**、**br_core ← br_server**、**GDScript → br_gdext** です。逆向きの依存は作りません。
- マップファイル（JSON）の解析に使う `serde_json` は `br_gdext` にだけ入れます。`br_core` は serde の derive を付けたデータ型と検証だけを持ち、依存は増やしません。
- `br_core` は他の workspace crate に依存しません。Godot の型も持ちません。入出力はプレーンな構造体（数値・配列）です。
- `br_gdext` は `br_core` を Godot のクラス（`BrWorld`、`BrMap`、`BrNetClient`）として公開します。クライアントの通信（renet のクライアント側）も GDExtension の中で同じ crate を使います。
- GDScript は `br_core` を直接は知らず、`br_gdext` のクラスだけを呼びます。

## 3. フォルダ構成

`project.godot` は既存のとおりリポジトリルートに置き、`res://` をルートとします。`godot/` ディレクトリは作りません（`project.godot` がルートにあるほうが Godot の設定が単純です）。ルートの `Cargo.toml` は workspace です。次が「実在させるファイル」の全てで、括弧は担当作業（[tasks.md](tasks.md)）です。追加が要る場合は本書を先に更新します。

```text
Cargo.toml                           workspace（members: crates/*）（W2-1）
rust-toolchain.toml                  Rust 1.94 以上（W2-1）
.gitignore                           既存。target/ bin/ を追記（W2-1）
project.godot                        既存。メインシーンと物理60Hz
br.gdextension                       GDExtension の定義（W3-2）
export_presets.cfg                   Godot 書き出し設定（W6-6）
crates/
  br_core/
    Cargo.toml                       依存は rand_pcg・libm・serde・postcard のみ（W2-1）。JSON（serde_json）は入れない
    src/lib.rs                       全モジュールの宣言（W2-1。以後は編集しない）
    src/units.rs                     単位・定数・tick（W2-1）
    src/rng.rs                       決定的 RNG（W2-1）
    src/config.rs                    game-design.md の数値を持つ構造体（W2-2）
    src/map.rs                       マップ生成（W2-3）
    src/map_data.rs                  マップファイル（形式の版1・建物の箱）の serde 型と検証（map-editor.md 段階1）
    src/collision.rs                 地形・建物の衝突（W2-3）
    src/movement.rs                  移動関数 step（W2-4）
    src/weapons.rs                   武器定義・拡散・減衰（W2-5）
    src/damage.rs                    ダメージ・防具（W2-5）
    src/ballistics.rs                弾道・ヒット判定（W2-5）
    src/storm.rs                     ストーム計算（W2-6）
    src/match_state.rs               試合状態・順位・勝敗（W2-6）
    src/loot.rs                      拾得物の配置と抽選（W2-7）
    src/bot.rs                       ボット判断（W2-8）
    src/world.rs                     tick を進める権威シミュレーション（W3-1）
    src/protocol.rs                  通信メッセージ型・量子化（W4-1）
    tests/determinism.rs             決定性テスト（W3-1）
    examples/perf.rs                 性能測定（W5-1）
  br_gdext/
    Cargo.toml                       crate-type = cdylib。godot（api-4-4）・renet 系（W3-2）・serde_json（マップファイルの JSON 解析。map-editor.md 段階1）
    src/lib.rs                       拡張の入口と全モジュール宣言（W3-2。以後は編集しない）
    src/world_bridge.rs              BrWorld（プロセス内ワールド）（W3-3）
    src/map_bridge.rs                BrMap（マップ生成と衝突の橋渡し）（W3-3）
    src/net_client.rs                BrNetClient（接続・予測・補正）（W4-7）
    src/map_data_bridge.rs           マップファイル（JSON）を読み、br_core で検証する（map-editor.md 段階1）
  br_server/
    Cargo.toml                       バイナリ名 br-server（W4-2）
    src/main.rs                      CLI の入口・全モジュール宣言（W4-2）
    src/config.rs                    server.toml の読み込みと検証（W4-2）
    src/logging.rs                   ログ設定（W4-2）
    src/auth.rs                      鍵生成・接続トークン発行（W4-3）
    src/validate.rs                  入力検査（W4-4）
    src/server.rs                    UDP 受信・送信・tick ループ・終了処理（W4-5）
    src/room.rs                      ルーム（試合）の管理（W4-6）
    src/bench.rs                     bench サブコマンド（W5-3）
    tests/config_example.rs          deploy/server.example.toml の検証（W5-4）
scenes/
  main.tscn                          既存。エントリ（W3-4）
  game.tscn                          試合シーン（W3-4）
  player.tscn                        自分のキャラ（W3-5）
  menu.tscn                          開始画面・接続画面（W3-8）
  remote_player.tscn                 他プレイヤーの人形（W4-8）
scripts/
  main.gd                            エントリ。起動引数と画面切替（W3-4）
  game/game_flow.gd                  試合の流れと GameSource の切替（W3-4）
  game/player_input.gd               入力の収集（W3-5）
  game/map_view.gd                   地形・建物・木・岩のメッシュ生成（W3-6）
  game/loot_view.gd                  拾得物の表示（W3-6）
  game/remote_view.gd                他プレイヤーの補間表示（W4-8）
  ui/hud.gd  ui/minimap.gd           HUD・ミニマップ（W3-7）
  ui/menu.gd  ui/result.gd           開始画面・結果画面（W3-8）
  net/connect.gd                     接続情報の受け渡し（W4-8）
  net/headless_client.gd             結合テスト用の自動クライアント（W5-2）
tests/
  run_tests.gd  test_case.gd  smoke_test.gd   既存
  test_bridge.gd                     BrWorld・BrMap の橋渡しテスト（W3-8）
  offline_match_test.gd              オフライン1試合の自動進行テスト（W5-8）
  integration/two_process.sh         サーバー＋クライアントの2プロセス結合テスト（W5-2）
tools/
  run_tests.sh                       既存。Godot テストの実行
  build_ext.sh                       cargo build と共有ライブラリの bin/ への配置（W3-2）
  build_release.sh                   Linux 配布物（W5-5）
  build_release.ps1                  Windows 配布物（W5-6）
  check_docs.py  check_links.py      既存
deploy/
  server.example.toml                設定ファイルの例（W5-4）
  Dockerfile                         任意の追加（W5-7）
.github/workflows/ci.yml  release.yml   CI とリリース（W6-3・W6-4）
bin/                                 ビルド成果物の置き場（git 管理しない）
```

- 既存の `scripts/{bot,game,logic,net,ui}/.gitkeep` のうち `bot/` と `logic/` は、GDScript 版ロジック用でしたが Rust に移すため使いません。W3-4 で削除します。
- GDExtension の共有ライブラリ（`libbr_gdext.so`、`br_gdext.dll`）は `bin/` に置き、`br.gdextension` から参照します。
- `lib.rs`（`br_core`、`br_gdext`）と `main.rs`（`br_server`）は、最初の作業が全モジュールを宣言し、空のモジュールファイルを置きます。後続の作業は自分のモジュールファイルだけを埋め、`lib.rs` は触りません。これで同じウェーブでの編集の衝突を避けます。

## 4. 単位・座標・時間・乱数

- 単位はメートル（m）、秒（s）、度です。座標は右手系で **Y が上**、地面は XZ 平面です。島の中心が原点です。
- 固定 tick は **60Hz**（1 tick = 1/60 s）です。ゲームの更新は全て tick 単位で、実時間に依存しません（`units.rs` の `TICK_HZ`）。
- スナップショットは **20Hz**（3 tick ごと）を基準にします。設定ファイルで変えられます。
- 乱数は `rand_pcg` の PCG をシード付きで使い、`DetRng` に包みます。用途ごとにシードを分けます（マップ用、拾得用、ボット用、試合用）。時刻・OS の乱数・`HashMap` の反復順（順序が不定）はゲームロジックで使いません。
- 浮動小数は `f32` です。三角関数・指数は `libm` で計算し、OS 差をなくします。並列処理で演算順序が変わる実装は `br_core` に入れません。
- 決定性: 同じシードと同じ入力列から、同じ結果（位置・体力・拾得物・勝者）が得られること。`world.state_hash()` で状態の要約を取り、テストと結合テストで比較します。
- マップは `map_seed: u64` だけで再現します。サーバーは試合開始時に `map_seed` を送り、クライアントは `br_core::map::generate(map_seed)` で同じ地形・建物・木・岩・拾得物の初期配置を作ります。形状データは送りません。

## 5. オフラインとオンラインの切替

### 5.1 起動方法

| 操作 | 動作 |
| --- | --- |
| 開始画面で「オフライン」 | プロセス内の `BrWorld` が権威。ボット24体と自分1人 |
| 開始画面で「オンライン」 | サーバーのアドレスと接続トークンを入力し、`BrNetClient` で接続 |
| `--offline` | 開始画面を飛ばしてオフライン開始 |
| `--connect=host:port --token-file=path` | 開始画面を飛ばしてオンライン接続 |

### 5.2 同じコードを両方で使う仕組み

- オフライン: GDScript が毎 tick の入力を `BrWorld.step(input)` に渡す。`BrWorld` は `br_core::world` を直接進め、ボット判断も同じ関数で行う。ネットワークは通らない。
- オンライン: GDScript（`game_flow.gd`）が毎 tick の入力を `BrNetClient.send_input(move_fwd, move_side, yaw_deg, pitch_deg, buttons)` に渡す（`main.gd` が接続後に `join_server` を送り、参加の受理後に試合を始める。未接続の間は送らない。接続・参加に失敗した時は画面にエラーを表示し、試合を始めない）。`BrNetClient` は入力を `br-server` に送ると同時に、手元の `br_core::movement::step` で自分の位置を先読みし、サーバーのスナップショットで補正する。
- 画面側（描画・HUD）は「自分の状態」「他者の状態」「イベント」を同じ形で受け取ります（`GameSource`。`BrWorld` と `BrNetClient` が同じメソッド名を持つ）。描画は出どころを知りません。
- ボットは両方式で `br_core::bot::decide` を使います。オフラインは `BrWorld`、オンラインは `br-server` のルームが呼びます。
- ボットはサーバー側でヘッドレスプレイヤーとして扱います（利用者の決定）。ヘッドレスプレイヤーは、人間と同じ入力の構造体（`Input`）を、通信を使わず同じ適用関数に直接渡します。通信を経由するのは、ボットを外部のクライアントとして動かす場合だけです。ボットごとに強さ（性格と、命中・反応・判断の強さ）を変えます。実装は未対応です。

## 6. 通信設計

### 6.1 方針

- 権威はサーバーです。クライアントは「入力」を送り、サーバーが全てを判定します。
- 転送は UDP（`renet`）。接続は `renet_netcode` の接続トークン（鍵つき）で認証します。
- 直列化は `postcard`（`serde`）。位置・角度は量子化して小さくします。
- 1つの UDP ポートで複数ルーム（試合）を受け付けます。ルームは `JoinAck` で割り当てます。

### 6.2 チャンネル

| ID | 名前 | 信頼性 | 用途 |
| --- | --- | --- | --- |
| 0 | `input` | 非信頼 | クライアント→サーバー。毎 tick の入力（直近3件を冗長に載せる） |
| 1 | `snapshot` | 非信頼 | サーバー→クライアント。20Hz のスナップショット |
| 2 | `event` | 信頼・順序つき | サーバー→クライアント。被弾・撃破・拾得・ストーム段階・試合の開始/終了 |
| 3 | `command` | 信頼・順序つき | クライアント→サーバー。参加・拾う・使用・武器切替・再戦希望 |

### 6.3 メッセージ一覧

| 名前 | 方向 | チャンネル | 内容 | 信頼範囲 |
| --- | --- | --- | --- | --- |
| `Join` | C→S | command | 表示名（24文字以内）、プロトコル版 | 信頼 |
| `JoinAck` | S→C | event | 自分の ID、ルーム番号、`map_seed`、開始 tick | 信頼 |
| `Input` | C→S | input | seq、移動（前後・左右）、視点（yaw・pitch）、ボタン（ダッシュ・ジャンプ・しゃがみ・射撃・ADS）。直近3件を載せる | 非信頼（冗長で補う） |
| `Command` | C→S | command | 拾う（拾得物 ID）、回復使用、武器切替、リロード、パラシュート開傘、再戦希望 | 信頼 |
| `Snapshot` | S→C | snapshot | 6.5 | 非信頼 |
| `HitEvent` | S→C | event | 射手、被弾者、ダメージ、部位、方向（`dir`。定義は下記） | 信頼。当事者のみ |
| `KillEvent` | S→C | event | 撃破者、脱落者、順位、使用武器 | 信頼。全員 |
| `PickupEvent` | S→C | event | 拾得物 ID、拾った人 | 信頼。消滅は全員、中身は本人のみ |
| `StormEvent` | S→C | event | 段階番号、次の円の中心・半径、縮小開始 tick | 信頼。全員 |
| `MatchEvent` | S→C | event | 状態変化（降下・探索・結果）、勝者、結果表 | 信頼。全員 |
| 切断 | 双方 | renet 標準 | 切断理由 | - |

- 射撃は `Input` のボタンで伝え、サーバーが弾道を計算します。クライアントの着弾は表示専用（曳光弾・音）で、ダメージには使いません。
- 地形・建物・拾得物の初期配置は `map_seed` から再現するので送りません。拾得物の消滅だけを `PickupEvent` で通知します。
- 撃破者がいない脱落（ストーム・落下・切断）は `KillEvent` の撃破者を `255`（撃破者なし）、使用武器を `255`（武器なし）で送ります。武器による脱落では撃破者と武器を入れます。
- `HitEvent` の `dir` は射手から被弾者へ向かう水平の向き（世界座標の絶対 yaw）で、射撃者の照準の向きにほぼ一致します。360 度を 256 分割した 8bit（`quantize_yaw8`）で送ります。0 が +z、64 が +x、128 が -z、192 が -x です。射手は被弾者から見て `dir` + 180 度の方向にいます。部位は胴・頭・手足の区別を入れます。使用武器は `HitEvent` に欄がないため送りません。
- 被弾マーカーは、射手の方向（`dir` + 180 度）を自分の視点を基準にした角度で出します（`hit_relative_angle`）。`dir` か自分の yaw が取れない時は、画面の縁の赤い枠を出します。
- 切断された選手は、試合中なら即座に脱落（原因: 切断）になり、以後の入力とボット判断は行いません。降下中の切断は探索に入った時点で脱落を確定します。
- 拾得の中身は `PickupEvent` で本人にだけ入り、他の人には中身を外して（なしとして）届きます。消滅は全員に届きます。

### 6.4 入力の送り方

- 向きの規約は2つあります。画面（Godot の `rotation.y` = yaw）の前方は (x,z)=(-sin yaw, -cos yaw)、右は (cos yaw, -sin yaw) です。`br_core` の移動・射撃の前方は (sin, cos)、右は (cos, -sin) です。GDScript は画面の規約だけを使い、`br_gdext` が境界で変換します（向きは＋180 度。online の入力フレームは左右の符号も反転します）。`get_self_state`・`get_others` の yaw は画面の規約で返します。イベントの `dir` は `br_core` の規約のままです。
- クライアントは 60Hz で `Input` を送ります（1 tick 1件）。各メッセージに seq（u32）と直近3件を載せ、パケット欠落を補います。
- サーバーは入力をプレイヤーごとのキューに入れ、seq 順に 1 tick 1 件を消費します。足りない tick は直前の入力を最大 `net.max_input_buffer`（既定 5）tick まで繰り返し、超えたら「入力なし」にします。
- 時刻合わせ: `Snapshot` のサーバー tick から往復遅延を推定し、入力が「サーバーの現在 tick ＋ 2」に届くよう先送りします。

### 6.5 スナップショットの中身

20Hz で送ります（関心管理は MVP では行わず、25人分（人間の上限）で 1 パケット 1200 バイト以内にします）。

| 項目 | 型・量子化 | 備考 |
| --- | --- | --- |
| サーバー tick | u32 | 時刻合わせ |
| 受理済み入力 seq | u32（受信者ごと） | 補正用 |
| プレイヤーごと | 位置 x,y,z（各 16bit、島全体を 0.02m 単位）、yaw・pitch（各 8bit）、速度（各 8bit）、状態フラグ（生存・しゃがみ・落下・パラシュート・回復中）、武器 ID、HP・防具（各 8bit） | |
| 自分のみ | 弾数・所持品（変化時のみ） | |
| ストーム | 現在の円、次の円、縮小までの残り tick | 変化時以外は省略可 |
| 生存者数 | u8 | |

サイズ上限は `protocol.rs` の定数で定め、超える場合は量子化を粗くします（テストで確認）。

### 6.6 他プレイヤーの表示（補間）

- スナップショットをバッファし、**描画時刻 = 受信最新時刻 − 補間遅延**（既定 100ms、2枚分）で前後2枚を線形補間します。
- パケットが途切れた時は最大 250ms まで直近速度で外挿し、以降は停止します。向きは最短角で補間します。

### 6.7 自分の移動：入力送信＋予測＋サーバー補正

方針: 入力をサーバーへ送ると同時に、手元で同じ `br_core::movement::step` を使って先読みし、サーバーの位置を受けたら補正します。

- 理由: サーバー権威のまま、往復遅延による操作の遅れをなくせます。同じ関数を共有するので予測のずれが小さくなります。
- 手順:
  1. 入力に seq を付けて保存し、すぐ `step` で位置を進める。
  2. `Snapshot` の「受理済み seq」と「その時点の位置・速度」を受ける。
  3. その seq までの保存入力を捨て、サーバー位置を起点に残りを `step` で再実行する。
  4. 再実行結果と表示位置の差が 0.05m 以下なら無視、0.05〜1.0m は 100ms で寄せ、1.0m 超はその場で合わせる。
- 代替案: サーバー位置を待つだけ（遅延が見える）、クライアント権威（不正に弱い）。いずれも採りません。
- 衝突は `map_seed` から再現した同じデータで行うため、クライアントも同じ結果になります。
- 射撃・拾得・回復は予測せず、サーバー確認後に反映します（曳光弾・音だけ即時に出します）。

### 6.8 不正入力の検査（`validate.rs`）

| 検査 | 内容 | 違反時 |
| --- | --- | --- |
| 値の範囲 | 移動入力は -1〜1、yaw/pitch は有限値で pitch は ±90°以内。NaN・無限大は拒否 | 入力を捨てる |
| 移動速度 | 位置はクライアントから受けず、入力から `step` が計算する。許可されない状態のボタン（空中ダッシュなど）は丸める | 丸める |
| 位置の上限 | 1 tick の移動距離がダッシュ速度＋余裕以内。地形外・壁の中に出たら直前位置へ戻す | 違反カウント加算 |
| 入力頻度 | 1 秒あたり 70 件を超えたら捨てる | 違反カウント加算 |
| 射撃の頻度 | 連射間隔を守る。リロード中・武器切替中は撃てない | 無視 |
| 拾得の距離 | 拾得物との距離が上限以内のときだけ受理 | 無視 |
| 違反の累積 | `limits.violations_to_kick`（既定 30）を 10 秒で超えたら切断 | ログを出して切断 |

位置を受け取らない設計なので、テレポート型の不正は構造的に起こりません。

### 6.10 オンラインの拾得物の一覧

- 試合開始時の拾得物は、サーバーから送らない。`JoinAck` の `map_seed` から、クライアントが `br_core` の `initial_loot_for`（マップと拾得のシードから配置を得る関数）で同じ一覧を作る。
- 理由: オフラインの `World::new` と同じ関数を使うため、配置が必ず一致する。プロトコルを増やさず、サーバーの権威は変えない。
- 拾われた後の変化は、サーバーの `Pickup`（`pickup_id` と `picker`）で受け取り、一覧から箱を消す。`pickup_id` は配置の `id` と同じ番号空間である。
- クライアントは `BrNetClient.loot_spots` で一覧を返す。形式は `BrWorld.loot_spots`（`id`・`item_id`・`position`）と揃える。
- 参加前（`JoinAck` の前）は一覧を空にする。

## 7. ボット

- 判断は `br_core::bot::decide(view, rng) -> BotInput` の純粋関数です。見える範囲・拾得物・ストーム・敵の位置から、移動・視点・射撃・回復・拾得を決めます。性格・命中精度・反応時間は game-design.md の値を使います。
- 判断の頻度は 10Hz（6 tick に1回）で、ボットごとに 1 tick ずつずらして負荷を均します。合間は直前の `BotInput` を使います。
- ボットは人間と同じ `BotInput`（入力の形）で動き、同じ `step` と同じ検査を通ります。
- オンラインでも `match.fill_with_bots` で不足人数をボットで埋めます。

## 8. 運用

### 8.1 利用者に求めるのは「バイナリ1つ＋設定ファイル」だけ

- 必要なもの: `br-server`（Windows は `br-server.exe`）、`server.toml`、鍵ファイル（`br-server keygen` が作る）。Godot・DB・外部サービスは不要です。
- 動作環境: Windows 10 以降（x86_64）と Linux（x86_64、glibc 2.31 以降）。同じソースから作ります。

### 8.2 コマンド

| コマンド | 動作 |
| --- | --- |
| `br-server keygen [--out server.key]` | 32 バイトの秘密鍵を作る（Linux は権限を所有者のみにする） |
| `br-server --config server.toml` | サーバーを起動する |
| `br-server token --config server.toml --name NAME [--ttl 24h]` | 招待用の接続トークン（base64）を発行する |
| `br-server check --config server.toml` | 設定の検証だけ行う |
| `br-server bench [--matches N]` | 性能測定（9.2） |

### 8.3 設定ファイル（`server.toml`）の項目

| キー | 既定 | 説明 |
| --- | --- | --- |
| `server.bind` | `0.0.0.0:7777` | UDP の待受アドレスとポート |
| `server.public_addr` | 空 | トークンに入れる公開アドレス（NAT 越しは必須） |
| `server.key_file` | `server.key` | 秘密鍵ファイル |
| `server.protocol_id` | 固定値 | クライアント互換番号（版違いは接続不可） |
| `server.max_clients` | 100 | 同時接続の最大数（全ルーム合計） |
| `match.players_per_match` | 25 | 1試合の人数（チーム数。ボット含む。上限は25。実装は未対応＝別作業、11章） |
| `match.max_rooms` | 5 | 同時に開く試合の上限 |
| `match.fill_with_bots` | true | 不足人数をボットで埋めるか |
| `match.start_delay_s` | 30 | 最初の参加から開始までの待ち秒数 |
| `match.min_humans` | 1 | 開始に必要な人間の人数 |
| `net.tick_hz` | 60 | 固定 tick（60 以外は非推奨） |
| `net.snapshot_hz` | 20 | スナップショット頻度 |
| `net.max_input_buffer` | 5 | 入力の繰り返し上限（tick） |
| `net.timeout_s` | 10 | 無通信で切断するまでの秒数 |
| `limits.violations_to_kick` | 30 | 違反の累積で切断する閾値 |
| `log.level` | `info` | `error`〜`trace` |
| `log.file` | 空 | 指定するとファイルにも書く |
| `auth.mode` | `secure` | `secure`（鍵つきトークン）または `unsecure`（LAN 試験用。警告を出す） |

試合のルール値（ダメージ・ストーム段階など）は設定ファイルでは変えません（正本は game-design.md。変えるとクライアントと食い違うため）。変更は `br_core` の定数を直して両方を再ビルドします。

### 8.4 鍵生成と接続の手順

1. 運営者: `br-server keygen` で `server.key` を作り、`server.toml` を書く（`server.public_addr` に公開 IP とポート）。
2. 運営者: `br-server --config server.toml` で起動する。
3. 運営者: 参加者ごとに `br-server token --name alice --ttl 24h > alice.token` で発行して渡す。トークンは時間制限つきで、鍵を持つサーバーだけが検証できる。
4. 参加者: クライアントの接続画面で `host:port` とトークンファイルを指定する（または `--connect=host:port --token-file=alice.token`、表示名は任意で `--name=alice`）。
5. 自動配布（HTTP の発行窓口）は MVP では作りません（10 章）。

### 8.5 ログ・終了・ポート

- ログは `tracing` で標準出力に出し、`log.file` 指定でファイルにも書きます。出すもの: 起動設定の要約、接続・切断、ルームの生成・終了、違反、10 秒ごとの tick 時間（平均・最大）。トークン本体と秘密鍵は出しません。
- 終了: Ctrl+C／SIGTERM（Windows は Ctrl+C）で、新規接続を止め、進行中の試合へ「サーバー停止」を通知して切断し、ログを書いて終了します。永続データはないため、強制終了でもデータは壊れません。
- ポート: `server.bind` の **UDP** ポート（既定 7777）を開けます。Linux の例: `ufw allow 7777/udp`。Windows は「受信の規則」で UDP 7777 を許可。ルーターの内側なら UDP の転送が必要です。TCP は使いません。

### 8.6 配布物の作り方

| OS | 作り方 | 内容 |
| --- | --- | --- |
| Linux | `tools/build_release.sh`（`cargo build --release -p br_server -p br_gdext` と Godot の書き出し） | `br-server`、`server.example.toml`、クライアント（`libbr_gdext.so` 同梱） |
| Windows | `tools/build_release.ps1`（同等） | `br-server.exe`、`server.example.toml`、クライアント（`br_gdext.dll` 同梱） |

- サーバーは単一バイナリです。Linux は glibc 2.31 を下限にビルドします。
- Docker（`deploy/Dockerfile`）は任意の追加です。複数段ビルドで `br-server` だけを入れた小さなイメージを作ります。

## 9. テストと性能

### 9.1 テスト

| 種類 | 内容 | コマンド |
| --- | --- | --- |
| Rust 単体 | `br_core` の各モジュール | `cargo test -p br_core` |
| 決定性 | 同じ seed・同じ入力列を2回走らせて `state_hash` が一致。マップの固定ハッシュを OS 間で比較 | `cargo test -p br_core --test determinism` |
| サーバー | 入力検査・設定読込・トークン発行・ルーム遷移 | `cargo test -p br_server` |
| 全体 | workspace 全体と警告 | `cargo test --workspace`、`cargo clippy --workspace -- -D warnings` |
| Godot | GDScript と橋渡し（`BrWorld`・`BrMap`）のヘッドレス試験（既存の `tests/run_tests.gd`） | `tools/run_tests.sh` |
| 2プロセス結合 | `br-server` を起動し、ヘッドレス Godot クライアント2つを接続して、参加→降下→撃破→勝敗まで自動で進める | `tests/integration/two_process.sh` |
| 文書 | 設計書の検査 | `python3 tools/check_docs.py docs/spec/battle-royale` |

### 9.2 性能目標

| 項目 | 目標（上限） | 備考 |
| --- | --- | --- |
| 1試合の1 tick の計算時間 | 平均 1.0ms 以下、99パーセンタイル 3.0ms 以下 | 60Hz の予算 16.7ms の約6%。25人（ボット24含む）。目標値は据え置き、計測条件を25人に揃えます（11章） |
| ボット24体の判断 | 1回の判断ラウンド（全員）2.0ms 以下。tick 平均 0.3ms 以下 | 10Hz・ずらし実行 |
| マップ生成 | 100ms 以下（1回） | 開始時のみ |
| 1 CPU コアの同時試合数の目安 | 8 試合（予算の約50%） | `match.max_rooms` の既定は安全側の 5 |
| スナップショット | 1 パケット 1200 バイト以下 | |
| クライアントの Rust 側 | 1フレーム 2ms 以下（60fps 維持） | |

- 測定方法: `crates/br_core/examples/perf.rs`（`std::time::Instant` で1試合を 3 分相当まで進め、tick ごとの時間を集計）と `br-server bench --matches N`（N 試合を同時に回して全 tick の時間分布を出す）。リリースビルドで測定し、CPU 名・OS・結果を文書に残します。
- 目標を超えたら最適化の作業を起票します（先に計測し、推測で最適化しません）。

## 10. 未決事項（既定の選択肢つき）

| 項目 | 既定の選択 | 備考 |
| --- | --- | --- |
| 接続トークンの配布 | CLI で発行して手渡し（8.4） | HTTP の発行窓口は後で追加可 |
| スナップショットの圧縮 | 全員分を毎回送る | 超えたらデルタ圧縮 |
| 関心管理（距離で絞る） | なし（25人は小さい） | 帯域が足りなければ追加 |
| スナイパーの弾道 | ヒットスキャン | game-design.md の未決定に準拠 |
| 観戦 | 作らない | requirements.md に準拠 |
| ルームの割り当て | 開始待ちで空きのあるルームへ自動 | 招待コード指定は後で追加可 |
| Linux ビルドの下限 | glibc 2.31 | musl 静的ビルドは任意 |
| Windows 版の署名 | しない | 警告が出る旨を文書に書く |
| macOS 対応 | しない | 要望が出たら検討 |
| CI の置き場 | GitHub Actions | W6-3 で確定 |
| チームの定義 | 1チーム最大4人 | 人数の上限は決定済み（11章）。チームの組み方は未決 |
| 性能目標の再判断（25人） | 数値は据え置き、25人で計測する | ボット判断の 2.0ms は人数比（24/19 倍）で約2.5ms。計測後に再判断 |

## 11. 決定の記録（試合の上限を25チームにする）

> 注: 12 章で上書きされました。試合の上限は 100 人です。

- 決定: 試合の上限を 25 チームにします（利用者の指示、B 案）。チーム単位の試合とし、ボットは既存の仕組み（`match.fill_with_bots` による不足人数の補充）に合わせます。
- 理由: 利用者の決定です。人数に関する記述（参加人数・ボット数・スナップショット・ルーム・性能目標の計測条件）を 25 チームに揃えます。
- 変更の内容:
  - 試合の上限: 25 チーム。既定は 1 チーム 1 人（ソロ）なので、25 チームは 25 人です。
  - ボット数: 25 チームから人間のチーム数を引いた数です（チーム単位。利用者の決定）。人間が 1 人以上（`match.min_humans`）なら、最大 24 体です。オフラインは人間 1 人＋ボット 24 体です。
  - 性格の比率: game-design.md 8章の 30・40・30％を 24 体に当てはめ、攻撃的 7・バランス 10・慎重 7 とします。
  - スナップショット: 最大 25 人分を載せます（6.5）。1 パケット 1200 バイト以下は据え置きです。
  - ルーム: `match.players_per_match` を 25 にします。`server.max_clients`（100）は全ルーム合計の接続数なので変えません。`match.max_rooms`（5）も据え置きです。
  - 性能: 9.2 の目標の数値は据え置きます。計測条件を 25 人（人間 1 人＋ボット 24 体）に揃え、超えたら最適化を起票します。
- 「チーム」の定義: 1 チームは最大 4 人です（利用者の決定）。チームの組み方（人間とボットの混在、空き枠の埋め方）は未決です（10章）。チーム戦は要件の範囲外のままです（[requirements.md](requirements.md) 3.2）。
- 影響を受ける文書: requirements.md（1・3.1・3.2・4.1・4.6・4.7・4.8）、game-design.md（1・2・8・9・10）、本書（3・5.1・6.5・8.3・9.2・10）。
- 未対応（別作業）: 実装は変えていません。実装の現状（例: `MAX_PLAYERS=20`、`match.players_per_match` の既定 20、ボットの生成数）、20 人で計測した [performance.md](performance.md) の記録、[tasks.md](tasks.md) の「20人」の完了条件は、25 人への対応が別作業です。
- 未決事項: チームの組み方、ボットが 24 体より少ない時の性格の割り振り、最大人数（25 チーム × 4 人 = 100 人）に合わせた島の広さと性能目標（game-design.md 10章）。

## 12. 決定の記録（試合の上限を100人にし、ソロはサブモードにする）

- 決定: 試合の上限は **100 人** です（利用者の決定）。ソロモードは、この試合のサブモードのひとつとして用意します。11 章の「25 チーム」は、チーム戦の枠（25 チーム × 1 チーム最大 4 人 = 100 人）として読み替えます。
- 理由: 利用者の決定です。
- 影響:
  - 参加人数の上限: 100 人。チーム戦は 1 チーム最大 4 人、最大 25 チームです。
  - ボット数: 25 チームから人間のチーム数を引く、という 11 章の式は、100 人の枠でどう数えるかが未決です（下の未決事項）。
  - 性能目標: 9.2 の目標は 25 人で計測しています。100 人で計測し直すまで、目標の達成は未確認です。
  - 島の広さ: 800m 四方・建物 24 棟は、100 人に対して狭い可能性があります。再判断が必要です。
- 決めたこと（既定。上限 100 人の決定から導いた）:
  - ソロの枠: 上限 100 人を、ソロでもチーム戦でも共通の枠にします。ソロは 1 人 1 チームで、最大 100 人です。
  - ボット数（チーム戦）: 25 チームから人間のチーム数を引きます（11 章の決定のまま、チーム単位）。
  - ボット数（ソロ）: 100 人から人間の数を引きます（人数単位）。
- 未決事項:
  - 100 人時の性能計測と、島の広さ・建物数の再判断。
