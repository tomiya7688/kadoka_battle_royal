# 配布物の署名と検証（Issue #1 の突き合わせ）

## 要約

- 目的: Issue #1（配布物の真正性を検証可能にする。P0）の要件と、現行の配布ワークフロー・ビルドスクリプトの実装を突き合わせ、満たす項目・一部の項目・未対応の項目を明らかにします。
- 状態: 草案
- 最終確認日: 2026-12-23
- 親ページ: [設計書の目次](../../README.md)
- 関連資料: [design.md](design.md)（8.6 配布物）、[operations.md](operations.md)（運営手順）、[release.yml](../../../.github/workflows/release.yml)、[build_release.sh](../../../tools/build_release.sh)

結論は次の通りです。

- Linux 配布物は、SHA256SUMS の GPG 署名と、tar.gz・zip・SHA256SUMS への GitHub artifact attestation で改ざんの検知を確認できる構成です。作者の真正性は、利用者が公開鍵の指紋を別経路で確認した場合に限り確認できます。
- Windows 配布物は、zip の中の exe と dll に Authenticode 署名を付け、CI で署名の状態とタイムスタンプの有無を確認する構成です。ただし署名を実際に行う `tools/build_release.ps1` は今回読んでいないため、署名処理の中身は未確認です。
- 署名が無ければリリースを公開しない設計です（署名の前提確認と publish の `needs`）。
- macOS は現状の対象外です。Android、パッケージ、コンテナも現状の配布物にはありません。
- 署名の成功経路（実際の署名と検証が通ること）は、このブランチでは未確認です。タグを打つ実行で確認が必要です。

## 背景と範囲

- 解決する問題: 配布物を利用者が取得したときに、作者のビルドであること、途中で改ざんされていないことを確かめられない状態を解消します。
- 対象: 本リポジトリの `release.yml`（タグ `v*` の push で動く）と、`tools/build_release.sh` が作る Linux 配布物、`release.yml` が `tools/build_release.ps1` を呼んで作る Windows 配布物。
- 対象外: 署名鍵の作成・保管の手順、Windows 証明書の購入や審査、Play App Signing 等の外部サービスの設定、README の検証手順本文（Issue #1 の (5) で別タスク）。

## 要件

Issue #1 の本文（`gh api repos/tomiya7688/kadoka_battle_royal/issues/1`）の項目を、本文の見出しに沿って並べます。判定は次の意味です。

- 満たす: 要件の内容を、読んだコードだけで確認できる。
- 一部: 要件の一部だけを満たす、または CI で検証していない。
- 未対応: 実装が無い。
- 未確認: 今回読んでいないファイルや、リポジトリの外（証明書の信頼性、実際の署名）に依存する。
- 対象外: 現状の配布物に該当しない。

### 共通方針

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| C1 | 最終成果物そのもの（tar.gz・zip 等）を署名または attestation の対象にする | 一部 | attestation の対象は tar.gz・zip・SHA256SUMS（[release.yml](../../../.github/workflows/release.yml) 276–282）。GPG 署名の対象は SHA256SUMS だけ（[build_release.sh](../../../tools/build_release.sh) 93–97、release.yml 271）。tar.gz と zip 自体には GPG 署名がありません。 |
| C2 | SHA-256 checksum を生成する | 満たす | build_release.sh 88–89（展開先の全ファイル）、release.yml 247–249（配布物2件）。 |
| C3 | checksum だけで終わらせず、署名または provenance で作成者と workflow を検証可能にする | 一部 | GPG 署名（release.yml 271–272）と artifact attestation（release.yml 276–282）。ただし GPG の検証は作者の公開鍵と照合しておらず、作者の真正性は利用者が指紋を別経路で確認しない限り検証できません（運用上の注意 2）。 |
| C4 | GitHub Actions の成果物は OIDC による keyless な attestation / Sigstore を優先する | 一部 | attestation は OIDC を使う（release.yml 210 の `id-token: write`、277 の `actions/attest-build-provenance`）。一方、GPG 署名は秘密鍵をシークレットから取り込む方式で、keyless ではありません（release.yml 84–85、257–271）。 |
| C5 | 秘密鍵・PFX・keystore をリポジトリに置かない | 満たす | 鍵はシークレットと環境変数から渡す（release.yml 58–62、139–143、216–220）。鍵と PFX は一時領域に作り、使用後に削除する（release.yml 84–86、119–125、153–160、194–199、273–274）。読んだ範囲でリポジトリにある鍵は見当たりません。注意点は「運用上の注意」を参照してください。 |
| C6 | CI で署名と attestation を検証する | 一部 | Linux の SHA256・GPG 検証は CI にある（release.yml 101–109）。Windows の Authenticode 検証も CI にある（release.yml 169–182）。attestation の検証は CI にありません。`gh attestation verify` はリリース本文に手順として書かれているだけです（release.yml 297）。 |
| C7 | README・Release notes に利用者向けの検証方法を書く | 一部 | リリース本文に暫定の検証手順がある（release.yml 293–298）。Linux 配布物の README にも SHA256 と GPG の検証手順がある（build_release.sh 63–73）。正式な README の検証手順は別タスクのため未対応です。Windows の検証手順（Authenticode の確認方法）は、本文では「確認してください」と書くだけです（release.yml 298）。 |
| C8 | 署名に失敗した配布物を公開しない | 満たす | 署名の前提が無ければ失敗する（release.yml 58–71、139–151、216–229）。publish は build-linux と build-windows の両方の成功後にだけ動く（release.yml 204）。Linux の署名に失敗すると `set -eu` で止まり、配布物を残さない（build_release.sh 7、92–98）。 |

### Windows（Authenticode とタイムスタンプ）

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| W1 | 信頼された Code Signing 証明書で Authenticode 署名する | 未確認 | PFX はシークレットから一時ファイルに置かれます（release.yml 153–160）。`build_release.ps1` を呼びます（release.yml 167）。署名の処理と証明書の種類は、このブランチで読んでいない `tools/build_release.ps1` に書かれているため未確認です。 |
| W2 | RFC 3161 タイムスタンプを付ける | 一部 | タイムスタンプサーバーは変数 `BR_TIMESTAMP_URL` で渡します（release.yml 166、26 行の説明）。検証はタイムスタンプ証明書が存在するかだけを見ています（release.yml 180）。タイムスタンプの有効性や RFC 3161 の形式は検証していません。付与の処理は ps1 側で未確認です。 |
| W3 | CI または release gate で署名を検証する | 一部 | zip を展開し、中の `br-server.exe` と `br_gdext.dll` の署名状態が `Valid` かを確認します（release.yml 169–182）。zip 自体の署名は無く、zip の中身は確認していません（zip は attestation のみ、release.yml 279–282）。 |
| W4 | Windows で Publisher が Unknown にならない配布経路を作る | 未確認 | 証明書のチェーンが Windows に信頼されるかは、証明書の種類と配布経路に依存します。リポジトリの外の事項のため、この文書では確認できません。 |
| W5 | 自己署名証明書だけを一般公開の最終解にしない | 未確認 | 検証は `Status` が `Valid` かを見るため、信頼されない証明書では CI が失敗すると想定されます（release.yml 179）。ただし、この挙動は実行していないため未検証です。証明書の種類は未確認です。 |

### macOS

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| M1 | macOS 向け成果物（.app・.pkg・.dmg 等）を配布する場合の要件 | 対象外 | 現状の配布は Linux と Windows だけです（release.yml 49 の `ubuntu-latest`、130 の `windows-latest`、アセットの一覧 308–310）。macOS 対応は「しない」と設計されています（[design.md](design.md) の表、408 行）。`tools/build_ext.sh` の `Darwin` 分岐（22 行）は拡張のビルド用で、配布物ではありません。 |

macOS の配布を始めるときは、Developer ID 署名、notarization、Gatekeeper の確認を、この文書の要件に追加してください。

### Linux / 汎用 CLI / archive

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| L1 | Sigstore / cosign の keyless 署名、または GitHub artifact attestation を付ける | 満たす | artifact attestation を付与します（release.yml 276–282）。keyless 署名は使っていません。 |
| L2 | archive ファイル自体を署名または attestation の対象にする | 満たす | `dist/br-linux-x86_64.tar.gz` が attestation の対象です（release.yml 280）。GPG 署名は tar.gz 自体ではなく SHA256SUMS に対して行われます（C1 を参照）。 |
| L3 | SHA256SUMS などの manifest の真正性を検証可能にする | 一部 | SHA256SUMS を GPG で署名し、直後に検証します（release.yml 271–272）。SHA256SUMS は attestation の対象でもあります（release.yml 282）。tar.gz の中の SHA256SUMS も署名されます（build_release.sh 93–97）。ただし GPG の検証は作者の公開鍵と照合しておらず、利用者が指紋を別経路で確認する必要があります（運用上の注意 2）。 |

### Android

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| A1 | APK / AAB を生成する場合の release 署名、CI 検証、keystore 管理 | 対象外 | APK や AAB を作る処理はありません。配布物は tar.gz と zip だけです（release.yml 307–310）。 |

### Package / Container

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| P1 | Python package・NuGet・npm・crate の provenance と署名 | 対象外 | これらの公開処理はありません。 |
| P2 | container image の digest 固定と署名 | 対象外 | Docker イメージは未作成です（[operations.md](operations.md) の 14 行、[design.md](design.md) の 366 行で任意の追加とされています）。 |
| P3 | SBOM・provenance と成果物の対応を検証可能にする | 一部 | 成果物の provenance は attestation で付きます（release.yml 276–282）。SBOM は作っていません。 |

### 既存成果物

| # | 要件 | 判定 | 根拠（ファイルと行） |
| --- | --- | --- | --- |
| E1 | 現在サポート中の最新版の配布物を調査する | 満たす | REST API `repos/tomiya7688/kadoka_battle_royal/releases` の結果は0件でした（2026-12-23 時点）。公開済みの配布物は無いため、再署名の対象もありません。 |
| E2 | 未署名の現行成果物は再 build・再署名する | 対象外 | E1 の通り、公開済みの配布物がありません。 |
| E3 | 再現不能な古い成果物は「未署名・検証不可」と明示する | 対象外 | E1 の通り、古い成果物がありません。 |
| E4 | 今後のリリースで署名を必須 gate にする | 満たす | C8 を参照してください。 |

## 完了条件（Issue #1 の末尾）

| # | 完了条件 | 判定 | 根拠・補足 |
| --- | --- | --- | --- |
| D1 | 生成・公開する成果物の種類を列挙した | 満たす | tar.gz（Linux）、zip（Windows）、`br-windows-x64.zip.sha256`、SHA256SUMS、SHA256SUMS.asc（release.yml 287–291 と 307–311）。 |
| D2 | 各成果物に適した署名・attestation を実装した | 一部 | Windows の exe・dll は Authenticode。Linux は GPG と attestation。zip は attestation の対象ですが、zip 自体の署名はありません。.sha256 は attestation の対象外です。 |
| D3 | 最終成果物の SHA-256 と真正性の検証が可能 | 一部 | SHA-256 は可能です。真正性は、GPG の公開鍵を利用者が別経路で確認する必要があります（運用上の注意 2 を参照）。 |
| D4 | CI で署名・attestation の検証が成功する | 未確認 | 検証の処理は書かれていますが（C6 を参照）、このブランチでは実行していません。 |
| D5 | 鍵・証明書の秘密情報がリポジトリに無い | 満たす | 読んだ範囲では確認できました（C5 を参照）。`build_release.ps1` は未読のため、この範囲に含めていません。 |
| D6 | ユーザー向けの検証手順が文書化されている | 一部 | Linux の手順は build_release.sh の README に、暫定の手順はリリース本文にあります。正式な README は別タスクです。 |
| D7 | 現行の公開成果物の対応状況を確認した | 満たす | E1 を参照してください。 |

## 判定の集計

- 要件の項目（共通・Windows・macOS・Linux・Android・Package・既存成果物）: 合計 25 項目（C1–C8、W1–W5、M1、L1–L3、A1、P1–P3、E1–E4）。
- 満たす: C2、C5、C8、L1、L2、E1、E4（7項目）。
- 一部: C1、C3、C4、C6、C7、L3、W2、W3、P3（9項目）。
- 未対応: 0項目。
- 未確認: W1、W4、W5（3項目）。
- 対象外: M1、A1、P1、P2、E2、E3（6項目）。

完了条件（D1–D7）の集計: 満たす 3、一部 3、未確認 1。

「未対応」の項目は 0 件です。ただし、macOS・Android・Package/Container・既存成果物は現状の配布物に該当しないため対象外としています。今後これらの配布物を追加すると、対象外の項目が未対応になります。

## 成功経路（実際の署名）は未確認

このブランチでは次を実行していません。

- `tools/build_release.sh` による GPG 署名（`BR_GPG_KEY_ID` を設定した実行）。
- `tools/build_release.ps1` による Authenticode 署名とタイムスタンプ付与。
- release.yml 全体の実行（タグ `v*` の push による CI）。
- `gh attestation verify` による attestation の検証。

上の「未確認」「一部」の判定は、ワークフローとスクリプトを読んだ結果に基づきます。実際の署名が通ることは、タグを打つ実行か、環境 release を使った試し実行で確認してください。

## 未署名時の扱い

`tools/build_release.ps1` は、`BR_SIGN_PFX_PATH` が未設定のとき、環境変数 `BR_RELEASE=1` の有無で扱いを分けます。正式ビルドは `release.yml` の Windows ジョブで `BR_RELEASE=1` を設定して呼ぶため、署名の設定が無い場合は未署名の zip を作らず、例外を捕まえて終了コード 1 で失敗します（成果物も消します）。`BR_RELEASE` が未設定の開発モードでは、従来どおり警告だけを出して未署名の zip を作り、終了コード 0 で終わります。この zip は手元の試し用であり、公開配布に使いません。Linux 側の `tools/build_release.sh` は、この判定を含みません（運用上の注意 1 を参照）。

## 運用上の注意

1. 署名の前提が無いと、ジョブは未署名で進まず止まります（release.yml 58–71 など）。ただし `tools/build_release.sh` は、`BR_GPG_KEY_ID` が無いと未署名の tar.gz を作って終了コード 0 で終わります（build_release.sh 100–102）。CI では前段の確認で止まりますが、手元で単独に実行するときは未署名の成果物が残る点に注意してください。
2. CI の `gpg --verify` は、シークレットから取り込んだ同じ鍵束で検証します（release.yml 109、272）。作者の公開鍵と照合したものではありません。利用者は、公開鍵の指紋を別の経路（作者の公開場所など）で確認する必要があります。
3. publish ジョブの GPG 後始末（release.yml 273–274）は `if: always()` になっていません。途中で失敗すると、一時の GNUPGHOME が残ります。build-linux ジョブは `if: always()` で後始末しています（release.yml 119–125）。
4. Windows の `br-windows-x64.zip.sha256` は、SHA256SUMS にも attestation の対象にも入っていません（release.yml 247、279–282）。リリースには添付されています（release.yml 309）。
5. attestation の検証（`gh attestation verify`）は、CI では実行されていません（release.yml 297 はリリース本文の案内だけです）。

## 検証

- 正常系: 署名の前提が揃っている場合、Linux の SHA256・GPG 検証（release.yml 101–109）と Windows の Authenticode 検証（release.yml 169–182）が実行されます。この実行結果は未確認です。
- 異常系: 署名の前提の欠如（release.yml 58–71、139–151、216–229）と、署名の失敗（build_release.sh の `set -eu`）で、配布されない構成です。実際の失敗は未確認です。
- 性能・セキュリティ: 秘密情報はシークレットと一時領域だけで扱います（C5）。鍵を環境 release に置く場合、必須レビュワーの設定を推奨しています（release.yml 27 行）。
- 完了条件: D1–D7 を参照してください。
- 利用者向けの検証: リリースの配布物を取得したら、`sha256sum -c SHA256SUMS` で SHA256 を確認し、`gpg --verify SHA256SUMS.asc SHA256SUMS` で署名を確認します（作者の公開鍵の指紋は、別の経路で事前に確認してください）。出所は `gh attestation verify <配布物> -R <owner>/<repo>` で確認できます。release.yml の「配布物の artifact attestation を検証する」ステップは、公開前に同じ確認を行い、失敗した場合は公開しません。

## 関連資料

- Issue #1（配布物の署名と検証、P0）
- [release.yml](../../../.github/workflows/release.yml): 配布ワークフロー（タグ `v*`）
- [build_release.sh](../../../tools/build_release.sh): Linux 配布物の作成と GPG 署名
- `tools/build_release.ps1`: Windows 配布物の作成と Authenticode 署名（今回は未読）
- [design.md](design.md): 設計（8.6 配布物、10 章、408 行の macOS 方針）
- [operations.md](operations.md): 運営手順
