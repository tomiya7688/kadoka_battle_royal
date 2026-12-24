# 文書検査の失敗分類レポート

## 要約

- 検査は `python3 tools/check_docs.py` と `python3 tools/check_links.py` で行いました。対象は `docs/` 以下の15文書です。
- battle-royale 配下の失敗は **0件** です。`docs/spec/battle-royale/` の6文書は、検査の全項目を通過しました。リンクは47件を確認し、リンク切れはありません。
- テンプレート（`docs/templates/spec-driven/`）の失敗は **18件** です。内訳は、リンク切れ7件（エラー）、冒頭要約の項目不足8件（警告）、目次からの到達性の不足3件（警告）です。
- テンプレート側は、今回の作業の範囲外です。このレポートでは修正案を書くだけで、ファイルは変更していません。

## 検査の結果

| 対象 | リンク切れ（エラー） | 冒頭要約不足（警告） | 目次から辿れない（警告） | 合計 |
|---|---|---|---|---|
| battle-royale 配下（6文書） | 0 | 0 | 0 | 0 |
| templates/spec-driven 配下（8文書） | 7 | 8 | 3 | 18 |

`check_links.py` は、引数にファイルを1つ以上指定する必要があります。ディレクトリを渡すとエラーになります。そのため、battle-royale の6文書を個別に指定して検査しました。

## テンプレート側の失敗一覧

### リンク切れ（7件）

| No. | ファイル | 行 | リンク先 | 原因の分類 | 修正案 |
|---|---|---|---|---|---|
| 1 | `docs/templates/spec-driven/README.md` | 4 | `../design-docs/DESIGN_DOCS_RULES.md` | 存在しない。`docs/templates/design-docs/` はありません。 | 設計書ルールの実体への正しいパスを指定します。実体がない場合は、リンクを外します。 |
| 2 | `docs/templates/spec-driven/README.md` | 25 | `../design-docs/ADR_TEMPLATE.md` | 存在しない。No.1 と同じ原因です。 | 同上。ADR テンプレートの実体のパスに直します。 |
| 3 | `docs/templates/spec-driven/bugfix.md` | 5 | `../verification/README.md` | 存在しない。`docs/templates/verification/` はありません。 | 検証記録の実体のパスに直します。実体がなければ、リンクを外します。 |
| 4 | `docs/templates/spec-driven/design.md` | 5 | `../../adr/README.md` | 存在しない。`docs/templates/adr/` はありません。 | ADR 一覧の実体のパスに直します。 |
| 5 | `docs/templates/spec-driven/requirements.md` | 5 | `../../steering/product.md` | 存在しない。`docs/templates/steering/` はありません。steering は `docs/templates/spec-driven/steering/` にあります。 | `product.md` の相対パス（`steering/product.md`）に直します。 |
| 6 | `docs/templates/spec-driven/steering/product.md` | 4 | `../../../docs/README.md` | 名前の誤り（階層の誤り）。`../../../` は `docs/` を指すため、`docs/docs/README.md` を探しています。 | `../../../README.md` に直します。 |
| 7 | `docs/templates/spec-driven/steering/structure.md` | 4 | `../../../docs/code-map.md` | 存在しない（階層の誤りも含む）。`docs/code-map.md` はありません。 | 同じ誤りを避けるため、`../../../code-map.md` に直すか、実体がなければリンクを外します。 |

### 冒頭要約の項目不足（8件、警告）

`check_docs.py` は、冒頭40行に要約の項目（目的・状態）があることを求めます。次の8件で項目が不足しています。

| ファイル | 不足している項目 |
|---|---|
| `docs/templates/spec-driven/README.md` | 状態 |
| `docs/templates/spec-driven/bugfix.md` | 目的 |
| `docs/templates/spec-driven/design.md` | 目的 |
| `docs/templates/spec-driven/requirements.md` | 目的 |
| `docs/templates/spec-driven/steering/product.md` | 状態 |
| `docs/templates/spec-driven/steering/structure.md` | 目的・状態 |
| `docs/templates/spec-driven/steering/tech.md` | 状態 |
| `docs/templates/spec-driven/tasks.md` | 目的 |

修正案は、テンプレートの冒頭に「目的」「状態」の見出しまたは項目を追加することです。テンプレートの仕様になるため、検査ツールとテンプレートの変更は、別の作業で判断してください。

### 目次から辿れない（3件、警告）

`docs/README.md` の目次から、次の3件へ到達できません。

- `docs/templates/spec-driven/steering/product.md`
- `docs/templates/spec-driven/steering/structure.md`
- `docs/templates/spec-driven/steering/tech.md`

修正案は、`docs/README.md` の目次に steering の入口を1行追加することです。ただし、テンプレートを目次に載せるかどうかは、設計として判断してください。このレポートでは目次を変更しません。

## battle-royale 配下の失敗

失敗はありません。対象は次の6文書です。

- `docs/spec/battle-royale/design.md`（リンク4件）
- `docs/spec/battle-royale/game-design.md`（リンク1件）
- `docs/spec/battle-royale/operations.md`（リンク5件）
- `docs/spec/battle-royale/performance.md`（リンク3件）
- `docs/spec/battle-royale/requirements.md`（リンク31件）
- `docs/spec/battle-royale/tasks.md`（リンク3件）

## 未解決点

- テンプレートのリンク切れ7件は、存在しない文書を指しています。どの文書を実体として残すかは、設計判断が必要です。
- 本レポートは `docs/spec/battle-royale/` にありますが、`docs/README.md` の目次には載せていません。`check_docs.py` は、この文書の目次からの到達性について警告を出す可能性があります。
