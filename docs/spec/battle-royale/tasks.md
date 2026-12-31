# バトルロワイヤル 作業一覧（Godot 4.4.1 ＋ Rust）

- 目的: [design.md](design.md) の設計を、実装担当へ渡せる作業単位（担当ファイル・完了条件・検証コマンド）に分けます。
- 状態: 草案
- 最終確認日: 2026-12-20（Wave 2〜6 の各作業に「実状」を追記。完了は作業の範囲だけを書き、未完了・仮の値は残りの作業を書く）

数値は [game-design.md](game-design.md)、要件は [requirements.md](requirements.md) が正本です。

## 共通ルール

- 1ウェーブは最大8作業です。同じウェーブで同じファイルを2作業に持たせません。担当外のファイルは変更しません。
- 各 Wave の最初の作業（W2-1、W3-2、W4-2）が、その crate の `lib.rs`／`main.rs` で全モジュールを宣言し、空のモジュールファイルを置きます。後続の作業は自分のモジュールファイルだけを埋め、`lib.rs`／`main.rs` は触りません。
- Rust: 自分のコードに `unsafe` を書きません（`br_core`・`br_server` は `#![forbid(unsafe_code)]`、`br_gdext` は gdext が要求する宣言だけを許可）。C++ は使いません。
- Rust の検証は `cargo test -p <crate>` と `cargo clippy -p <crate> -- -D warnings` を通すこと。`br_core` は Godot・ネットワークに依存しません。
- 乱数は `br_core::rng::DetRng` のみ。ゲームロジックで時刻・OS の乱数・`HashMap` の反復順を使いません。
- 新規・変更したクラス・関数・構造体には、CLAUDE.md の規則どおり日本語のJSON風コメントを宣言直前に付けます。
- `$GODOT` は Godot 4.4.1 の実行ファイル（既定は `tools/run_tests.sh` の `DEFAULT_GODOT_BIN`）。Godot の試験は `tools/run_tests.sh`、Rust の拡張を使う試験は先に `tools/build_ext.sh` を実行します。
- アイテムIDは文字列で固定します: `pistol`・`assault_rifle`・`shotgun`・`sniper`、`ammo_pistol`・`ammo_rifle`・`ammo_shotgun`・`ammo_sniper`、`bandage`・`medkit`・`shield_drink`・`booster`、`armor_light`・`armor_heavy`。
- 担当の目安: H = haiku、S = sonnet。haiku が同じ作業で2回失敗したら sonnet に上げます。

## Wave 1（完了）: 全体設計

design.md と本書の作成です。作業数は0です。

## Wave 2: br_core の純粋機能（8作業）

W2-1 を先に完了させ、W2-2〜W2-8 は並列に進めます（W2-1 が置いた空ファイルを各自が埋めます）。

### W2-1 workspace・単位・RNG（H）
- 実状: 完了（workspace・単位・RNG・モジュールの空ファイル宣言）
- 担当ファイル: `Cargo.toml`、`rust-toolchain.toml`、`.gitignore`、`crates/br_core/Cargo.toml`、`crates/br_core/src/{lib.rs,units.rs,rng.rs}`、および W2-2〜W2-8 のモジュールの空ファイル
- 完了条件: workspace が `br_core` をビルドできる。`DetRng`（PCG、`from_seed`、`next_u32`、`range_f32`、`split(label)`）が同じシードで同じ列を返す。`TICK_HZ=60` と単位の定数がある。
- 検証コマンド: `cargo test -p br_core rng`

### W2-2 ゲーム設定（H）
- 実状: 完了（GameConfig の数値・出典コメント・値の検査）
- 担当ファイル: `crates/br_core/src/config.rs`
- 完了条件: game-design.md の数値（プレイヤー・武器・回復・防具・ルート重み・ストーム段階・ボット）を `GameConfig` に持つ。数値の出典（節番号）をコメントに書く。値の範囲の検査関数がある。
- 検証コマンド: `cargo test -p br_core config`

### W2-3 マップ生成と衝突（S）
- 実状: 完了（マップ生成・衝突。生成時間は performance.md で計測済み）
- 担当ファイル: `crates/br_core/src/map.rs`、`crates/br_core/src/collision.rs`
- 完了条件: `generate(seed)` が高さマップ・建物24棟（小12・中8・大4）・木・岩・拾得スポット位置を作る。同じシードで同一、島の端は海。傾斜は約35度以下。`collision` が地形の高さ取得と建物・木・岩との円柱衝突を返す。生成は 100ms 以下（リリース）。
- 検証コマンド: `cargo test -p br_core -- map collision`

### W2-4 移動の物理（S）
- 実状: 完了（移動の物理）
- 担当ファイル: `crates/br_core/src/movement.rs`
- 完了条件: `step(state, input, map, dt)` が歩き・ダッシュ・しゃがみ・ジャンプ・重力・自由落下・パラシュート・着地ダメージ判定を、game-design.md の値で進める。壁・地形で止まり（スライド）、同じ入力で同じ結果になる。
- 検証コマンド: `cargo test -p br_core movement`

### W2-5 武器・ダメージ・弾道（H）
- 実状: 完了（武器・ダメージ・弾道）
- 担当ファイル: `crates/br_core/src/weapons.rs`、`crates/br_core/src/damage.rs`、`crates/br_core/src/ballistics.rs`
- 完了条件: 武器4種の定義、拡散（腰撃ち・ADS）、距離減衰（3段階）、ヘッドショット倍率、ショットガンの散弾。防具が先に80%吸収する計算。レイと円柱（身体・頭）、レイと地形・建物の遮蔽判定。
- 検証コマンド: `cargo test -p br_core -- weapons damage ballistics`

### W2-6 ストームと試合状態（H）
- 実状: 完了（ストームと試合状態）
- 担当ファイル: `crates/br_core/src/storm.rs`、`crates/br_core/src/match_state.rs`
- 完了条件: 6段階の円の計算（中心・半径・待機・縮小・ダメージ毎秒）、円の外判定。試合状態（待機・降下・探索・結果）の遷移、脱落時の順位確定、最後の1人での勝敗。
- 検証コマンド: `cargo test -p br_core -- storm match_state`

### W2-7 拾得物の配置と抽選（H）
- 実状: 完了（拾得物の配置と抽選）
- 担当ファイル: `crates/br_core/src/loot.rs`
- 完了条件: 建物階級ごとのスポーン数と重みでアイテムを抽選し、スポット位置に配置する（屋外は約40個）。拾得距離の判定、所持上限と武器スロットの処理。同じシードで同じ配置。
- 検証コマンド: `cargo test -p br_core loot`

### W2-8 ボット判断（S）
- 実状: 完了（ボット判断の純粋関数と性格3種）
- 担当ファイル: `crates/br_core/src/bot.rs`
- 完了条件: `BotView`（自分と見える敵・拾得物・ストーム・地形クエリ）から `BotInput` を返す純粋関数 `decide`。性格3種、命中精度・反応時間の設計値、ストーム回避、回復、拾得、交戦。19体の判断ラウンドが 2ms 以下になる構造（テストで計測）。
- 検証コマンド: `cargo test -p br_core bot`

## Wave 3: world・GDExtension・Godot 画面（8作業）

### W3-1 ワールドと決定性テスト（S）
- 実状: 完了（World と決定性テスト）
- 担当ファイル: `crates/br_core/src/world.rs`、`crates/br_core/tests/determinism.rs`
- 完了条件: `World::new(seed, players)`、`step(inputs)`、`state_hash()`。入力・ボット判断・弾道・ダメージ・ストーム・拾得・勝敗を 1 tick で進める。同じ seed と入力列で `state_hash` が一致する。ボット19体のみで試合が終了まで進む。
- 検証コマンド: `cargo test -p br_core --test determinism`

### W3-2 GDExtension の骨格（S）
- 実状: 完了（GDExtension の骨格とビルドスクリプト）
- 担当ファイル: `crates/br_gdext/Cargo.toml`、`crates/br_gdext/src/lib.rs`、`br.gdextension`、`tools/build_ext.sh`、およびモジュール空ファイル（`world_bridge.rs`・`map_bridge.rs`・`net_client.rs`）
- 完了条件: `godot` 0.5.6（`api-4-4`）の拡張が Godot 4.4.1 で読み込める。`unsafe` は gdext の宣言以外に書かない。`tools/build_ext.sh` が共有ライブラリを `bin/` に置く。
- 検証コマンド: `cargo build -p br_gdext && tools/build_ext.sh && tools/run_tests.sh`

### W3-3 BrWorld・BrMap の橋渡し（S）
- 実状: 完了（BrWorld・BrMap の公開）。残り: 古いコメント（scripts/game/game_flow.gd の「BrWorld は未実装」）を実装に合わせて更新
- 担当ファイル: `crates/br_gdext/src/world_bridge.rs`、`crates/br_gdext/src/map_bridge.rs`
- 完了条件: `BrWorld`（`start_offline(seed)`、`step(input_dict)`、`get_self_state()`、`get_others()`、`take_events()`）と `BrMap`（`generate(seed)`、メッシュ用配列、建物・木・岩の一覧、拾得スポット）を Godot のクラスとして公開。GDScript と Rust の間で配列をまとめて渡す（毎フレーム個別呼び出しをしない）。
- 検証コマンド: `cargo test -p br_gdext && tools/build_ext.sh && tools/run_tests.sh`

### W3-4 エントリと試合の流れ（H）
- 実状: 未完了（残り: 起動引数と画面遷移の実機確認（ウィンドウ起動と --headless）、scripts/main.gd と game_flow.gd の「未実装」コメントの更新）
- 担当ファイル: `scenes/main.tscn`、`scenes/game.tscn`、`scripts/main.gd`、`scripts/game/game_flow.gd`、`scripts/{bot,logic}/.gitkeep`（削除）
- 完了条件: 起動引数（`--offline`、`--connect`、`--token-file`）の解釈、`GameSource` の切替、降下→探索→結果の画面遷移、再戦。ウィンドウ起動と `--headless` 起動の両方で落ちない。
- 検証コマンド: `tools/run_tests.sh`

### W3-5 プレイヤーと入力（H）
- 実状: 完了（入力辞書・一人称カメラ・反動）
- 担当ファイル: `scenes/player.tscn`、`scripts/game/player_input.gd`
- 完了条件: WASD・Shift・Space・Ctrl（しゃがみ）・マウス視点・左クリック・R・E・数字・ホイール・回復キーを入力辞書にまとめて返す。視点は GDScript で保持。一人称カメラと反動の演出。ADS・リロード・武器切替・ホイールは未接続（後続）。
- 検証コマンド: `tools/run_tests.sh`

### W3-6 マップと拾得物の表示（H）
- 実状: 完了（地形・建物・木・岩・拾得物の表示）。残り: scripts/game/map_view.gd の「BrMap は未実装」コメントの更新
- 担当ファイル: `scripts/game/map_view.gd`、`scripts/game/loot_view.gd`
- 完了条件: `BrMap` のデータから地形メッシュ・建物・木・岩（プリミティブ）を生成し、拾得物を種類別の色で表示する。表示だけで衝突は Rust 側（Godot の物理を使わない）。
- 検証コマンド: `tools/build_ext.sh && tools/run_tests.sh`

### W3-7 HUD とミニマップ（H）
- 実状: 未完了（残り: 被弾方向マーカーの武器表示。HitEvent に武器の欄が無いため、被弾の武器を表示できない。欄を足すか仕様を決める）
- 担当ファイル: `scripts/ui/hud.gd`、`scripts/ui/minimap.gd`
- 完了条件: HP・防具・弾数・武器・生存者数・ストームのカウントダウン・被弾方向マーカー・ミニマップ（現在と次の円）を表示する。
- 検証コマンド: `tools/run_tests.sh`

### W3-8 開始画面・結果画面・橋渡しテスト（H）
- 実状: 未完了（残り: 橋渡し試験のファイル名の決定。仕様は tests/test_bridge.gd、実ファイルは tests/bridge_test.gd。scripts/main.gd の開始画面の「未実装」コメントの更新（menu.gd には該当コメントなし））
- 担当ファイル: `scenes/menu.tscn`、`scripts/ui/menu.gd`、`scripts/ui/result.gd`、`tests/test_bridge.gd`
- 完了条件: 「オフライン」「オンライン（アドレス・トークンファイル）」の選択、結果画面（順位・撃破数・生存時間・与ダメージ、再戦）。`test_bridge.gd` が同じ seed の `BrMap` の同一性と `BrWorld` の 600 tick 進行を検査する。
- 検証コマンド: `tools/build_ext.sh && tools/run_tests.sh`

## Wave 4: 専用サーバーとクライアント通信（8作業）

W4-1 と W4-2 を先に完了させ、W4-3〜W4-8 は並列に進めます。

### W4-1 プロトコル型と量子化（H）
- 実状: 完了（プロトコル型・量子化・サイズの試験）
- 担当ファイル: `crates/br_core/src/protocol.rs`
- 完了条件: design.md 6.3 の全メッセージ型（serde）と、位置・角度の量子化と復元。ラウンドトリップ誤差が 0.02m 以下、20人のスナップショットが 1200 バイト以下。
- 検証コマンド: `cargo test -p br_core protocol`

### W4-2 br-server の骨格・設定・ログ（H）
- 実状: 未完了（残り: `br-server check` は未実装で終了コード 2 を返す。サブコマンドを実装して検証コマンドを通す）
- 担当ファイル: `crates/br_server/Cargo.toml`、`crates/br_server/src/{main.rs,config.rs,logging.rs}`、およびモジュール空ファイル（`auth.rs`・`validate.rs`・`server.rs`・`room.rs`・`bench.rs`）
- 完了条件: `renet` 2.0.1・`renet_netcode` 2.0.1・`toml`・`clap`・`tracing` に依存。サブコマンド（keygen・token・check・bench・起動）の枠。`server.toml` の全項目を既定値つきで読み、範囲を検査する。
- 検証コマンド: `cargo test -p br_server config && cargo run -p br_server -- check --config deploy/server.example.toml`

### W4-3 鍵生成と接続トークン（S）
- 実状: 完了（keygen・token・接続トークンの発行）
- 担当ファイル: `crates/br_server/src/auth.rs`
- 完了条件: `keygen`（32バイト、Linux は権限0600）、`token`（有効期限つき接続トークンを base64 で出力）。`renet_netcode` が発行トークンを受理し、期限切れ・別鍵を拒否する。鍵とトークン本体をログに出さない。
- 検証コマンド: `cargo test -p br_server auth`

### W4-4 入力検査（H）
- 実状: 完了（入力検査・NaN と無限大の拒否・違反の累積）
- 担当ファイル: `crates/br_server/src/validate.rs`
- 完了条件: design.md 6.8 の全検査（範囲・頻度・射撃・拾得距離・違反の累積と切断判定）。NaN・無限大を拒否する。
- 検証コマンド: `cargo test -p br_server validate`

### W4-5 UDP サーバーと tick ループ（S）
- 実状: 未完了（残り: 切断・拾得・ストーム死のイベント送信の検証。サーバーの試合イベントをクライアントへ送る経路は追加済みで、3種の送信は未検証）
- 担当ファイル: `crates/br_server/src/server.rs`
- 完了条件: 60Hz の固定 tick ループ、4チャンネルの送受信、20Hz のスナップショット送信、接続・切断の処理、Ctrl+C／SIGTERM での終了（試合への通知と切断）。tick 時間の統計を 10 秒ごとに出す。
- 検証コマンド: `cargo test -p br_server server`

### W4-6 ルーム管理（S）
- 実状: 未完了（残り: 切断・拾得・ストーム死による脱落がルームの進行で正しく送られるかの検証）
- 担当ファイル: `crates/br_server/src/room.rs`
- 完了条件: 1プロセスで複数ルーム（`match.max_rooms`）を保持。参加者の割り当て、`start_delay_s` と `min_humans` による開始、ボットでの補充、`br_core::world::World` の進行、終了後のルーム破棄。
- 検証コマンド: `cargo test -p br_server room`

### W4-7 BrNetClient（予測と補正）（S）
- 実状: 未完了（残り: 原典確認。design.md 6.7 の補正閾値（0.05m・1.0m）と予測の実装を原典と照合する）
- 担当ファイル: `crates/br_gdext/src/net_client.rs`
- 完了条件: renet クライアントで接続、`Input` の冗長送信（直近3件）、`movement::step` による予測、design.md 6.7 の補正（0.05m・1.0m 閾値）、スナップショットのバッファと補間用データの取得。`BrWorld` と同じ取得メソッド名（`GameSource`）。
- 検証コマンド: `cargo test -p br_gdext net_client`

### W4-8 他プレイヤーの人形と接続画面（H）
- 実状: 完了（他プレイヤーの人形・接続表示・トークンファイル読み込み）。残り: 実サーバーとの接続確認は W5-2 の結合試験で未実施
- 担当ファイル: `scenes/remote_player.tscn`、`scripts/game/remote_view.gd`、`scripts/net/connect.gd`
- 完了条件: 補間バッファを使った他プレイヤー表示、接続状態（接続中・失敗・切断）の表示、トークンファイル読み込み。
- 検証コマンド: `tools/build_ext.sh && tools/run_tests.sh`

## Wave 5: 結合・性能計測・運用（8作業）

### W5-1 br_core の性能測定（H）
- 実状: 完了（性能測定の例。結果は performance.md に記録）。残り: 物理マシンでの測定と複数回の平均（performance.md 5.2）
- 担当ファイル: `crates/br_core/examples/perf.rs`
- 完了条件: 20人の試合を 3 分相当進め、tick ごとの時間・ボット判断・マップ生成の時間を出力（平均・p99・最大）。リリースビルドで 9.2 の目標と比較して合否を表示する。
- 検証コマンド: `cargo run --release -p br_core --example perf`

### W5-2 2プロセス結合テスト（S）
- 実状: 未完了（残り: 2プロセス試験の CI での初回実行と結果確認。ci.yml には組み込み済みだが未実行）
- 担当ファイル: `tests/integration/two_process.sh`、`scripts/net/headless_client.gd`
- 完了条件: `br-server` を一時設定・一時鍵で起動し、ヘッドレス Godot クライアント2つが参加→降下→戦闘→勝敗まで進み、両者の結果（勝者・順位）が一致して終了コード0になる。終了時にサーバーを確実に止める。
- 検証コマンド: `tools/build_ext.sh && cargo build --release -p br_server && tests/integration/two_process.sh`

### W5-3 サーバー内蔵の bench（H）
- 実状: 完了（bench の実装）。残り: 8試合の同時実測（performance.md の未計測項目）
- 担当ファイル: `crates/br_server/src/bench.rs`
- 完了条件: `br-server bench --matches N` が N 試合（ボットのみ）を同時に回し、全 tick の時間分布（平均・p99・最大）と 1 コアでの目安試合数を出す。
- 検証コマンド: `cargo run --release -p br_server -- bench --matches 8`

### W5-4 設定ファイル例と検証（H）
- 実状: 完了（設定例と読み込みの試験）
- 担当ファイル: `deploy/server.example.toml`、`crates/br_server/tests/config_example.rs`
- 完了条件: design.md 8.3 の全項目を既定値とコメントつきで含む。テストが例ファイルを読み込み、検証を通る。
- 検証コマンド: `cargo test -p br_server --test config_example`

### W5-5 Linux 配布物（H）
- 実状: 完了（Linux 配布スクリプト）。残り: 配布物の生成（dist/linux）の実行確認は未記録
- 担当ファイル: `tools/build_release.sh`
- 完了条件: `br-server`、`libbr_gdext.so`、`server.example.toml`、README の短い使い方を `dist/linux/` にまとめ、tar.gz を作る。Godot 実行ファイルがある場合はクライアントも書き出す。
- 検証コマンド: `tools/build_release.sh && ls dist/linux`

### W5-6 Windows 配布物（H）
- 実状: 未完了（残り: Windows 実機での確認。この環境では構文の目視のみ。CI の Windows での実行結果も未確認）
- 担当ファイル: `tools/build_release.ps1`
- 完了条件: `br-server.exe`、`br_gdext.dll`、`server.example.toml` を `dist\windows\` にまとめ、zip を作る。PowerShell 5.1 以降で動く構文にする（このクラウドでは実行できないため、構文確認と CI での実行に回す）。
- 検証コマンド: `grep -c "cargo build" tools/build_release.ps1`（クラウドでは構文の目視）、CI の W6-3 で実行

### W5-7 Docker イメージ（任意・H）
- 実状: 未完了（残り: deploy/Dockerfile の作成（未作成）、docker build の確認。Docker の環境が必要）
- 担当ファイル: `deploy/Dockerfile`
- 完了条件: 複数段ビルドで `br-server` のみを含むイメージを作る。UDP ポートを公開し、`server.toml` と鍵をボリュームで渡す。
- 検証コマンド: `docker build -f deploy/Dockerfile -t br-server .`（Docker がある環境のみ）

### W5-8 オフラインの自動試合テスト（H）
- 実状: 完了（自動試合テストの作成）。残り: 同じ seed の2回実行の結果一致を、実行結果として記録する
- 担当ファイル: `tests/offline_match_test.gd`
- 完了条件: `BrWorld` をオフラインで開始し、入力なしのプレイヤーとボット19体で試合が終了まで進み、勝者または順位が確定する。同じ seed を2回走らせて結果が一致する。
- 検証コマンド: `tools/build_ext.sh && tools/run_tests.sh`

## Wave 6: 文書・CI・リリース（8作業）

### W6-1 要件の更新（H）
- 実状: 完了（デスクトップ実行・オンライン対戦・オフラインへの更新、受け入れ条件の追加）
- 担当ファイル: `docs/spec/battle-royale/requirements.md`
- 完了条件: 「ブラウザで動く」「オンライン対戦はスコープ外」を、デスクトップ実行・オンライン対戦（専用サーバー）・オフラインに更新。受け入れ条件に運用（バイナリ1つ＋設定）、性能（9.2）、Windows/Linux を追加。
- 検証コマンド: `python3 tools/check_docs.py docs/spec/battle-royale`

### W6-2 運用手順書（H）
- 実状: 完了（運営者向けの手順）。残り: Windows の実機確認と Docker の確認（operations.md の未検証の項目）
- 担当ファイル: `docs/spec/battle-royale/operations.md`
- 完了条件: design.md 8 章を、運営者向けの手順（鍵・設定・起動・トークン・ポート・Windows/Linux・Docker・トラブル対応）にまとめる。
- 検証コマンド: `python3 tools/check_docs.py docs/spec/battle-royale && python3 tools/check_links.py`

### W6-3 CI（H）
- 実状: 未完了（残り: CI の初回実行と結果確認。Linux・Windows の両方と、2プロセス試験の組み込みの実行）
- 担当ファイル: `.github/workflows/ci.yml`
- 完了条件: Linux と Windows で `cargo test --workspace`、`cargo clippy --workspace -- -D warnings`、Linux で Godot テストと2プロセス結合テスト、文書検査を実行する。
- 検証コマンド: `python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/ci.yml'))"`

### W6-4 リリースワークフロー（H）
- 実状: 未完了（残り: タグでの初回実行、Linux・Windows の配布物がリリースに添付されるかの確認）
- 担当ファイル: `.github/workflows/release.yml`
- 完了条件: タグで Linux・Windows の配布物（W5-5・W5-6）を作り、リリースに添付する。
- 検証コマンド: `python3 -c "import yaml,sys; yaml.safe_load(open('.github/workflows/release.yml'))"`

### W6-5 性能結果の記録（H）
- 実状: 未完了（残り: 未計測の3項目（スナップショットのサイズ、クライアントのフレーム時間、8試合の同時実測）、1コア目安の前提確認、物理マシンでの値）
- 担当ファイル: `docs/spec/battle-royale/performance.md`
- 完了条件: W5-1・W5-3 の測定結果（CPU・OS・数値）と 9.2 の目標との比較、未達なら最適化候補を書く。
- 検証コマンド: `python3 tools/check_docs.py docs/spec/battle-royale`

### W6-6 Godot 書き出し設定（H）
- 実状: 完了（2つのプリセット: Linux・Windows Desktop）。残り: 書き出しの実行確認と、bin/ の共有ライブラリの同梱の確認
- 担当ファイル: `export_presets.cfg`
- 完了条件: Linux x86_64 と Windows x86_64 のプリセット。`bin/` の共有ライブラリを同梱する設定を含む。
- 検証コマンド: `grep -c '^\[preset\.[0-9]*\]$' export_presets.cfg`

### W6-7 リポジトリ README（H）
- 実状: 完了（README の手順）
- 担当ファイル: `README.md`
- 完了条件: ビルド（cargo・Godot）、オフライン起動、サーバー起動、テストの実行手順を書く。作者表記は「Tomiya」。
- 検証コマンド: `python3 tools/check_links.py`

### W6-8 文書の目次と総合確認（H）
- 実状: 完了（docs/README.md の目次と検査）
- 担当ファイル: `docs/README.md`
- 完了条件: 目次に battle-royale の親ページ（requirements・game-design・design・tasks・operations・performance）を載せ、リンクと文書検査が通る。
- 検証コマンド: `python3 tools/check_docs.py && python3 tools/check_links.py`

## ウェーブ別の作業数

| Wave | 内容 | 作業数 | 担当の目安 |
| --- | --- | --- | --- |
| 1 | 全体設計（完了） | 0 | - |
| 2 | br_core の純粋機能 | 8 | H 5 / S 3 |
| 3 | world・GDExtension・Godot 画面 | 8 | H 5 / S 3 |
| 4 | 専用サーバー・クライアント通信 | 8 | H 4 / S 4 |
| 5 | 結合・性能・運用 | 8 | H 7 / S 1 |
| 6 | 文書・CI・リリース | 8 | H 8 / S 0 |
| 合計 | | 40 | H 29 / S 11（opus は使わず、難所で2回失敗した場合のみ検討） |
