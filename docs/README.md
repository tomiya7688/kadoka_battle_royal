# 設計書の目次

- 目的: 設計書の入口として、機能ごとの親ページと、文書テンプレートへの案内をまとめます。
- 状態: 草案
- 最終確認日: 2026-12-25

この目次は、`docs/` 以下の設計書へ辿るための入口です。機能ごとに親ページを持ち、親ページから要件・ゲーム設計・技術設計・作業一覧へ進みます。文書の書き方は、テンプレート（[docs/templates/spec-driven/README.md](templates/spec-driven/README.md)）に従います。

## 1. バトルロワイヤル（battle-royale）

機能の全体は [docs/spec/battle-royale/](spec/battle-royale/) に置きます。各ページの役割は次のとおりです。

| ページ | 何が書かれているか |
| --- | --- |
| [requirements.md](spec/battle-royale/requirements.md) | 何を作るか、なぜ作るか、受け入れ条件（要件定義） |
| [game-design.md](spec/battle-royale/game-design.md) | ルールと数値の正本（試合の流れ、武器、ストームなど） |
| [design.md](spec/battle-royale/design.md) | どう作るか（技術選定、構成、通信、判断理由） |
| [tasks.md](spec/battle-royale/tasks.md) | 実装の作業単位、担当ファイル、完了条件、検証コマンド |
| [operations.md](spec/battle-royale/operations.md) | 運営者向けの手順（鍵・設定・起動・トークン・ポート・トラブル対応） |
| [performance.md](spec/battle-royale/performance.md) | 性能の測定結果と、design.md 9.2 の目標との比較 |
| [maps.md](spec/battle-royale/maps.md) | マップ案（Issue #32〜#47）の比較と、実装の順番 |
| [ai.md](spec/battle-royale/ai.md) | CPU（ボット）の AI 設計の索引（Issue #50〜#68 の階層と実装順） |
| [map-editor.md](spec/battle-royale/map-editor.md) | 開発者用マップエディターと、マップデータの形式 |

## 2. テンプレート

新しい機能の文書を作るときは、次のテンプレートを使います。

| ページ | 何に使うか |
| --- | --- |
| [spec-driven/README.md](templates/spec-driven/README.md) | 仕様駆動開発の使い方と、文書の構成 |
| [spec-driven/requirements.md](templates/spec-driven/requirements.md) | 要件定義の雛形 |
| [spec-driven/design.md](templates/spec-driven/design.md) | 設計書の雛形 |
| [spec-driven/tasks.md](templates/spec-driven/tasks.md) | 作業一覧の雛形 |
| [spec-driven/bugfix.md](templates/spec-driven/bugfix.md) | 不具合の現象、原因、回帰テストの雛形 |
| [spec-driven/steering/](templates/spec-driven/steering/) | 製品の目的・技術スタック・構成の指示書（プロジェクト全体で1つ） |

## 3. 検査

文書の検査は次のコマンドで行います。

- `python3 tools/check_docs.py`: 文書の要約と、リンク切れ、目次からの到達性を検査します。
- `python3 tools/check_links.py`: 指示文書内のローカルリンクの存在を検査します。
