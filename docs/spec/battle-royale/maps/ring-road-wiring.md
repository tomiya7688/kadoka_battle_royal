# 環状道路を試合へ接続する方法（#39）

## 要約

- 環状道路（Issue #39）の配置は `ring_map.rs` の純粋関数で作れますが、試合（`World::new` とオンラインの `map_seed` 経路）からはまだ呼ばれていません。
- 採用案は案A「`Map` に地形の種類を持たせる」です。オフラインとオンラインは既存の `map::generate` と同じ入口を通り、同じ seed と同じ種類から同じ地形を得ます。
- 接続は3段階で行います。地形の生成（br_core）、試合と通信（world・protocol）、Godot の表示の順に進めます。
- オンラインの地形は、`BrNetClient.map_info()` で `JoinAck` の `map_seed` と `map_kind` を GDScript へ渡し、参加の受理後に `GameFlow.set_map` で読み込みます（6章）。

- 目的: 環状道路（#39）を試合へ接続する方法を決め、採用案と手順を記録します。
- 状態: 草案（設計の選定）
- 最終確認日: 2027-01-01

## 1. 現状

以下は、このブランチのソースを読んで確かめた事実だけを書きます。

### 1.1 `ring_map.rs`

- 定数: `RING_RADIUS` 350m、`ROAD_WIDTH` 16m、`CAR_COUNT` 24、`CAR_JITTER_DEG` 5 度、`WEAPON_SPOT_COUNT` 40。いずれも「未確定の既定値」と明記されています。
- `layout(seed: u64) -> RingLayout` は `DetRng::from_seed(seed).split("ring")` から、車（`"cars"`）と武器（`"weapons"`）の乱数列を分けて作ります。
- `is_on_road(layout, x, z)` と `ring_distance(layout, a, b)` が判定と弧長を返します。
- `crates/br_core/src/lib.rs` で `pub mod ring_map;` と公開されていますが、`ring_map` を使う箇所は `ring_map.rs` 自身のテストだけです。

### 1.2 `map.rs`

- `Map` は `seed`、`heights`、`buildings`、`trees`、`rocks`、`loot_spots` を持ちます。環状道路の配置を表すフィールドはありません。
- `generate(seed: u64) -> Map` は `DetRng::from_seed(seed).split("map")` で地形を作ります。島（800m 四方）、建物 24 棟、木 300 本、岩 80 個が固定です。
- 地形の種類を選ぶ引数はありません。ring_map の配置は、どの経路からも `Map` に入りません。

### 1.3 試合の入口（オフラインとオンライン）

| 経路 | 場所 | 地形の作り方 |
| --- | --- | --- |
| オフライン | `world.rs` の `World::new(seed, players)` | `map::generate(seed)` を呼び、`initial_loot_for(seed, &map)` で拾得物を作る |
| オフラインの Godot 入口 | `br_gdext/src/world_bridge.rs` の `start_offline(seed)` | `World::new(seed as u64, ids)` を呼ぶ |
| オンライン（表示） | `br_gdext/src/map_bridge.rs` の `generate(seed)` | `map::generate(seed)` を呼ぶ |
| オンライン（拾得物） | `br_gdext/src/net_client.rs` の `initial_loot_from_seed(map_seed)` | `map::generate` と `initial_loot_for` を呼ぶ（`World::new` と同じ手順） |

- 現状の `JoinAck` は `map_seed` だけを運びます。地形の種類を運ぶ項目はありません。
- 拾得物は `world.rs` の `building_spots(map)` で、建物の内側と屋外の拾得スポットに分けて作られます。環状道路では「武器は地面に置く」と決まっているため、この分け方を流用します。

### 1.4 Issue #39 の確定仕様（抜粋）

- 環状道路そのものが戦場です。建物はありません。
- 武器は道路上と地面にランダムに置きます。
- 遮蔽物は、固定位置の車だけです。
- 中央部は通行不可です。安置へは環状道路に沿って迂回します。

## 2. 案の比較

### 案A: `Map` に地形の種類を持たせる

- 内容: `map.rs` に `MapKind`（`Island` と `Ring`）を追加し、`generate_kind(seed, kind)` を作ります。`Ring` のときは `Map` に `ring: Option<RingLayout>` を入れ、建物・木・岩を空にします。車は障害物（箱）として、武器は屋外の拾得スポットとして扱います。`generate(seed)` は `generate_kind(seed, Island)` の別名にして、既存の出力を変えません。
- 同一性: オフラインもオンラインも `generate_kind(seed, kind)` を呼ぶため、同じ seed と同じ種類から同じ地形になります。種類は既定の `Island` を使い、試合ごとに指定します。
- `map.rs` への変更量: 中。フィールドと分岐を追加します。島の経路は変えません。
- `world.rs` への変更量: 小。`World::new_with_kind` を足し、車を既存の障害物の列へ、武器を既存の屋外拾得の列へ入れます。
- Godot 側の変更量: 中。`start_offline` と `generate` に種類の引数を足し、車・武器・道路を描画する関数を足します。
- 注意点: オンラインは種類を知る必要があるため、`JoinAck` に種類を足す必要があります（段階2）。

### 案B: 試合の入口で地形を切り替える

- 内容: `map.rs` は変えず、`ring_map.rs` に地形の生成を足します。`World` は `MatchMap::Island(Map)` と `MatchMap::Ring(RingTerrain)` のどちらかを持ちます。
- 同一性: 同じ seed から `ring_map::layout(seed)` を作るため、同じ地形になります。
- `map.rs` への変更量: なし。
- `world.rs` への変更量: 大。移動の衝突、ストーム、出現位置、拾得物など、地形を参照する箇所すべてに `MatchMap` の分岐が必要です。
- Godot 側の変更量: 中。案Aと同じく、種類の引数と描画が必要です。
- 注意点: 分岐が試合全体に広がるため、既存の決定性試験（`tests/determinism.rs`）の対象が増えます。

### 比較表

| 評価軸 | 案A（Map に種類） | 案B（試合の入口で切替） |
| --- | --- | --- |
| オフラインとオンラインの同一性 | 同じ `generate_kind(seed, kind)` を通るため、型と関数で保証しやすい | 同じ `ring_map::layout` を通るため同一。ただし分岐が多く、確認箇所が増える |
| `map.rs` への変更量 | 中（フィールドと分岐を追加。島の出力は変えない） | なし |
| `world.rs` への変更量 | 小（既存の障害物・屋外拾得の列を流用） | 大（地形を参照する箇所すべてに分岐） |
| Godot 側の変更量 | 中 | 中 |

## 3. 採用案と理由

採用案は **案A（`Map` に地形の種類を持たせる）** です。

- 地形の入口を `map::generate` 系の1つに保てます。オフラインの `World::new` も、オンラインの `map_seed` 経路も、同じ関数を通ります。
- `world.rs` の変更が小さく、衝突・ストーム・拾得の既存の処理を流用できます。
- 既定の `Island` の出力を変えないため、既存の決定性試験とマップ試験をそのまま守れます。
- 案Bは `world.rs` の分岐が広がり、試合全体の決定性の確認が重くなるため採用しません。

## 4. 接続の手順

### 段階1: 地形の生成を `Map` に入れる（br_core のみ）

- 状態: 実装済み（0632ba0a6d9986c8c9e967dd85504868246fca5c）
- 作業: `map.rs` に `MapKind` と `generate_kind(seed, kind)` を追加します。`Ring` では `ring_map::layout(seed)` の結果を `Map.ring` に入れ、建物・木・岩を空にします。`generate(seed)` は `Island` の別名にします。
- 完了条件:
  - `Island` の出力が変わらないこと（既存の `map_same_seed_same_result` などが緑）。
  - `Ring` で `cars` と `weapon_spots` が `ring_map::layout(seed)` と一致すること。
  - 同じ seed と同じ種類で同じ結果になること。
- 検証コマンド:
  - `cargo test -p br_core`
  - `cargo clippy --workspace --all-targets -- -D warnings`

### 段階2: 試合と通信に種類を通す（br_core とサーバー）

- 状態: 実装済み（9da37b4371ddf1ea7519160db88d3f4f1d581aaa・サーバーを含む）。br_core の範囲（`World::new_with_kind`、車の障害物、決定性試験）に加え、`JoinAck` の地形の種類（`PROTOCOL_VERSION` 2）、`initial_loot_from_seed` の種類の引数、サーバーの既定の種類（Island）を含みます。
- 作業:
  - `World::new_with_kind(seed, kind, players)` を追加します。既存の `World::new` は `Island` で呼びます。
  - `Ring` の車を障害物の列に、`weapon_spots` を屋外の拾得スポットに入れます。
  - `initial_loot_from_seed` に種類を渡します。
  - `JoinAck` に地形の種類（`map_kind`）を足し、`PROTOCOL_VERSION` を 2 に上げます。古い版（1）は版検査で拒否します（5章の決定）。
- 完了条件:
  - オフラインとオンラインで、同じ seed と種類の初期拾得物が一致すること。
  - `Ring` を含む決定性試験で、同じ入力から同じ `state_hash` になること。
- 検証コマンド:
  - `cargo test --workspace`
  - `cargo clippy --workspace --all-targets -- -D warnings`

### 段階3: Godot の表示と入口（br_gdext と scripts）

- 状態: 一部実装（入口と描画の関数は実装済み。画面への接続はオフラインのみ実装済み。オンラインの地形と地面の高さは未実装。理由は下記）
- 実装した範囲:
  - `BrWorld.start_offline(seed, kind)` と `BrMap.generate(seed, kind)` に種類の番号を足します（0 は島、1 は環状道路。`map_kind_from_code` で変換し、未知の番号は Godot のエラーで試合・地形を作らない）。
  - `BrMap.ring_layout()` で道路の半径・道路の幅・車（位置と円柱の半径・高さ）・武器の置き場所を辞書で返します。数値は br_core の既定値をそのまま使います。
  - `scripts/main.gd` に `--map=ring`（または `--map=island`）を足します。既定は島です。
  - `map_view.gd` に道路の帯（地面の高さに沿った ArrayMesh）・車の円柱・武器の印を作る関数を足します。`minimap.gd` に `set_ring` と環状道路の描画を足します。
- 未実装の範囲と理由:
  - 画面への接続（オフラインのみ実装済み）: `GameFlow.build_views` が `MapView` と `Minimap`（右下）を作り、`main.gd` がオフラインの開始と再戦の時に `GameFlow.set_map(seed, kind)` で地形を読み込みます。`Minimap` には `_refresh_hud` で自分の状態を渡します。試合の画面に道路と車が出る確認は、Godot の画面での目視が必要なため未実施です（headless の試験では確認していません）。
  - オンラインの地形（段階2で実装済み）: 参加の受理後に `BrNetClient.map_info()` を読み、空でなければ `set_map` を呼びます（6章）。
  - 地面の高さ: 5 章の未決事項のため、道路の帯は現在の島の地形の高さに沿わせます。環状道路の外側は海面より低い所があり、道路が沈んで見える可能性があります。平地にするかを決めてから直します。
  - 道路の帯の持ち上げ量（0.1m）と武器の印の半径（0.5m）は表示だけの値で、ゲームの数値ではありません。地面との重なりを避けるための表示上の値です。
  - 地形の座標: 既存の `MapView` は地形の格子を原点（0〜800m）から作り、建物と木は中心原点で置いています。この食い違いは島の表示にも既にあるため、本段階では直しません（島の表示を変えないため）。環状道路の道路・車・武器は建物と同じ中心原点で置きます。
  - ミニマップは島の枠を環状道路でも描きます。環状道路の枠の扱いは未決です。
- 完了条件: Godot の headless 試験が緑で、`Ring` を選んでもクラッシュせず、道路と車が画面に出ること。（headless の試験は緑です。画面に出る確認は「画面への接続」の後に行います。）
- 検証コマンド:
  - `bash tools/build_ext.sh`
  - `"$GODOT_BIN" --headless --path . --import`
  - `bash tools/run_tests.sh`

## 5. 未決事項

Issue #39 の「未回収・要確認事項」に対応します。数値は `ring_map.rs` の既定値で、確定ではありません。

- 道路幅（既定 16m）と全長（既定の半径 350m から、中心線の長さは約 2199m）。
- 車の配置間隔（既定は 24 台、±5 度のずれ）と形状。
- 中央部の通行不可の作り方（障害物の箱、地面の高さ、境界のどれにするか）。
- 環状道路の地面の高さ（平地にするか、島の地形を残すか）。
- 開始方式と安置生成の制約。
- 移動アビリティ（飛行など）と、通行不可の領域の扱い。
- 決定済み（`JoinAck` の種類）: `JoinAck` に地形の種類（`map_kind`、型は `MapKind`）を足し、`PROTOCOL_VERSION` を 1 から 2 に上げます。版が 1 の古いクライアントは、`Join` の検査（`VersionMismatch`）で拒否します。サーバーの試合の既定の種類は `Island`（`design.md` の既定）です。`br_gdext` の `initial_loot_from_seed` も種類を受け取ります。
  - 理由: 種類は試合ごとに決まり、クライアントは `map_seed` だけでは地形を再現できないため、参加応答で伝えるのが最も単純です。まだ公開前のため旧版との互換は持たせず、版を上げれば既存の版検査で一律に拒否できるので、追加の分岐は要りません。
- Issue 本文が参照する `docs/maps/ring-road.md` は、このブランチにはありません。参照する前に、その文書の所在を確認します。

## 6. オンラインの地形の接続

状態: 実装済み（段階1 と段階2）です。道路と車が画面に出ることの目視は未実施です。

前提: 段階3の画面への接続（`GameFlow.set_map`、`BrMap.generate(seed, kind)`、`map_kind_from_code`、`MapView.load_map(seed, kind_code)`）は `ccr-ring-screen-wire` ブランチにあります。実装はそのブランチが統合された状態から始めます。

### 6.1 方針

- 取得口は `BrNetClient.map_info() -> Dictionary` の1つにします。seed と種類は常に組で使うため、別々の取得口には分けません。
  - 参加前（`JoinAck` の受信前）は空の辞書を返します。
  - 受信後は `{"seed": int, "kind": int}` を返します。
  - `seed` は `JoinAck.map_seed`（u64）のビット列をそのまま i64 にした値です。`BrMap.generate` が u64 に戻すため、値は変わりません。負の値になることがあるので、GDScript では大小比較や加算をせず、そのまま渡します。
  - `kind` は `JoinAck.map_kind` の番号（0 は島、1 は環状道路）です。`map_kind_from_code` の逆変換を同じ `map_bridge.rs` に置き、番号の対応を1か所で管理します。
- `set_map` は、`main.gd` の `_advance_join` が参加の受理（`get_self_state` の `player_id` が 0 以上）を確認した後、`start_match` の前に1回呼びます。`game_flow.gd` は変えません（ファイル冒頭の未接続の記述は更新します）。
- 旧サーバー: 版が 1 のサーバーは版検査で `Join` を拒否し、`map_kind` を持たない `JoinAck` は復号できません。そのため互換の分岐は追加しません。種類の既定は `Island` で、`BrNetClient` の参加前の初期値と、GDScript が `kind` を読む時の既定値に使います。
- 通信の形式と `PROTOCOL_VERSION` は変えません。
- 予測移動（`FlatGround`）に地形や車の衝突を反映する作業は、この節の対象外です。

### 6.2 実装の段階

1. br_gdext: 番号への逆変換と `map_info` を追加します。辞書にする前の値の組み立ては純粋関数にして、Rust の単体試験を付けます。
   - 状態: 実装済み（段階1）。`disconnect_server` の後も空の辞書を返します。
2. scripts: `_advance_join` で `map_info` を読み、空でなければ `_flow.set_map(seed, kind)` を呼びます。空の場合は地形を読み込まず、警告を出して試合は始めます。結合の検査用に、`headless_client.gd` が参加の受理後に `map_info` を出力して確かめる処理も足します。
   - 状態: 実装済み（段階2）。`main.gd` の `_load_online_map` が `start_match` の前に読み込みます。検査は `tests/online_map_test.gd` です。

### 6.3 検査

- Rust（`cargo test -p br_gdext`）: 参加前は値が無いこと、`Island` と `Ring` が 0 と 1 になること、`u64::MAX` の seed が i64 を経由して元に戻ること。
- Godot headless（`bash tools/run_tests.sh`）:
  - 未接続の `BrNetClient.map_info()` が空の辞書であること。
  - 接続状態・参加 ID・`map_info` を返す代役の source と flow を使い、`_advance_join` が `set_map` を `start_match` より先に、受け取った値で1回呼ぶこと。
- 結合（`bash tests/integration/two_process.sh`）: `headless_client.gd` で、参加の受理後の `map_info` に `seed` と `kind` があることを確かめます。サーバーの既定は `Island` のため、`Ring` の値の受け渡しは上の2つの試験で確かめます。
- 道路と車が画面に出ることの目視は、headless では確かめられないため別に行います。

## 7. 関連リンク

- [maps.md](../maps.md)（マップ案の比較と実装順）
- [design.md](../design.md) 6.10（オンラインの拾得物の一覧。`JoinAck` の `map_seed` から同じ一覧を作る方法）
- [Issue #39 環状道路](https://github.com/tomiya7688/kadoka_battle_royal/issues/39)
