#!/usr/bin/env bash
set -euo pipefail
# 指定した PR を、ヘッドの CI（ワークフロー名 CI の check・test-linux・test-windows）が全て success の時だけ、番号指定でまとめてマージする。
#
# 使い方: tools/merge_green.sh PR番号 [PR番号 ...]
#   例: tools/merge_green.sh 88 89
#   引数なしは使い方を表示して終了コード 2。
#   環境変数 DRY_RUN=1 の時は merge の API を呼ばず、対象の判定だけ表示する。
#   gh api だけを使う（GraphQL と gh pr は使わない）。
#
# 表示: PR ごとに「#番号 マージ済み」または「#番号 スキップ（理由）」を1行、最後に「マージ n 件、スキップ m 件」。
# 終了コード: 0=全件マージ / 1=スキップが1件以上 / 2=引数エラー
# リポジトリ名は git remote の URL（origin）から取る。トークンや秘密は表示・保存しない。

# 対象ジョブ名（CI のジョブ名と一致させる）
JOBS=(check test-linux test-windows)

# 対象ワークフロー名
WORKFLOW_NAME="CI"

# 使い方の表示
usage() {
  echo "使い方: tools/merge_green.sh PR番号 [PR番号 ...]（例: tools/merge_green.sh 88 89）" >&2
  echo "環境変数 DRY_RUN=1 で判定のみ行い、マージしない。" >&2
}

# 関数: origin の URL から owner/repo を取り出す
# 引数: なし
# 戻り値: 標準出力に owner/repo。取れない時は終了コード1
repo_slug() {
  local url
  url="$(git remote get-url origin)"
  # https://host/owner/repo(.git) と git@host:owner/repo(.git) の両方に対応する
  url="${url%.git}"
  url="${url%/}"
  local slug
  slug="$(printf '%s\n' "$url" | sed -E 's#^.*[/:]([^/:]+)/([^/:]+)$#\1/\2#')"
  if [[ "$slug" != */* ]]; then
    echo "リポジトリ名を origin の URL から取得できませんでした" >&2
    return 1
  fi
  printf '%s\n' "$slug"
}

# 関数: 対象ワークフロー（CI）の最新 run の ID を、コミットSHAから取る
# 引数: $1=リポジトリ（owner/repo）、$2=コミットSHA（40桁）
# 戻り値: 標準出力に run ID。該当 run が無い時は空。API 失敗時は終了コード1
latest_ci_run_id() {
  local repo="$1" sha="$2"
  gh api "repos/${repo}/actions/runs?head_sha=${sha}&per_page=100" \
    --jq "[.workflow_runs[] | select(.name == \"${WORKFLOW_NAME}\")] | max_by(.id) | .id // empty"
}

# 関数: CI の各ジョブの状態を、ジョブ名ごとに取る（ジョブが無ければ「なし」）
# 引数: $1=リポジトリ（owner/repo）、$2=コミットSHA（40桁）
# 戻り値: 標準出力に「ジョブ名 状態」を JOBS の数だけ1行ずつ。状態は success / 完了時の結論 / 未完了時の status / なし。API 失敗時は終了コード1
ci_states() {
  local repo="$1" sha="$2"
  local run_id jobs job line name status conclusion state
  run_id="$(latest_ci_run_id "$repo" "$sha")" || return 1
  jobs=""
  if [[ -n "$run_id" ]]; then
    jobs="$(gh api "repos/${repo}/actions/runs/${run_id}/jobs?per_page=100" \
      --jq '.jobs[] | [.name, .status, (.conclusion // "")] | @tsv')" || return 1
  fi
  for job in "${JOBS[@]}"; do
    # 同名のジョブが複数あれば最後のものを使う
    line="$(printf '%s\n' "$jobs" | awk -F'\t' -v j="$job" '$1 == j { r = $0 } END { print r }')"
    if [[ -z "$line" ]]; then
      state="なし"
    else
      IFS=$'\t' read -r name status conclusion <<< "$line"
      if [[ "$status" != "completed" ]]; then
        state="$status"
      elif [[ "$conclusion" == "success" ]]; then
        state="success"
      else
        state="${conclusion:-failure}"
      fi
    fi
    printf '%s %s\n' "$job" "$state"
  done
}

# 関数: 1件の PR を判定し、条件を満たせばマージする（DRY_RUN=1 ならマージせず判定のみ）
# 引数: $1=リポジトリ（owner/repo）、$2=PR番号
# 戻り値: 1行の結果を標準出力に表示する。0=マージ済み（DRY_RUN 時は対象）/ 1=スキップ
process_pr() {
  local repo="$1" n="$2"
  local info state sha states job st bad err
  if ! info="$(gh api "repos/${repo}/pulls/${n}" --jq '[.state, .head.sha] | @tsv' 2>/dev/null)"; then
    echo "#${n} スキップ（PR を取得できませんでした）"
    return 1
  fi
  IFS=$'\t' read -r state sha <<< "$info"
  if [[ "$state" != "open" ]]; then
    echo "#${n} スキップ（PR が開いていません: ${state}）"
    return 1
  fi
  if [[ ! "$sha" =~ ^[0-9a-f]{40}$ ]]; then
    echo "#${n} スキップ（ヘッド SHA を取得できませんでした）"
    return 1
  fi
  if ! states="$(ci_states "$repo" "$sha")"; then
    echo "#${n} スキップ（CI の状態を取得できませんでした）"
    return 1
  fi
  # success 以外のジョブを理由として並べる
  bad=""
  while read -r job st; do
    [[ -z "$job" ]] && continue
    if [[ "$st" != "success" ]]; then
      bad+="${job}=${st} "
    fi
  done <<< "$states"
  if [[ -n "$bad" ]]; then
    echo "#${n} スキップ（未マージ。理由: ${bad% }）"
    return 1
  fi
  if [[ "${DRY_RUN:-0}" == "1" ]]; then
    echo "#${n} マージ対象（DRY_RUN=1 のためマージしません）"
    return 0
  fi
  # 判定時の SHA を指定して、判定後に新しい push が入ったら失敗させる
  if ! err="$(gh api -X PUT "repos/${repo}/pulls/${n}/merge" -f merge_method=merge -f sha="$sha" 2>&1 >/dev/null)"; then
    echo "#${n} スキップ（マージ API が失敗しました: $(printf '%s\n' "$err" | head -n 1)）"
    return 1
  fi
  echo "#${n} マージ済み"
  return 0
}

# 関数: スクリプトの入口。引数を検証し、PR を1件ずつ処理して集計を表示する
# 引数: $@=PR番号（1つ以上）
# 戻り値: 0=全件マージ / 1=スキップが1件以上、または origin 取得失敗 / 2=引数エラー
main() {
  if [[ $# -eq 0 ]]; then
    usage
    return 2
  fi
  local n
  for n in "$@"; do
    if [[ ! "$n" =~ ^[0-9]+$ ]]; then
      usage
      return 2
    fi
  done
  local repo line merged=0 skipped=0
  if ! repo="$(repo_slug)"; then
    return 1
  fi
  if [[ "${DRY_RUN:-0}" == "1" ]]; then
    echo "DRY_RUN=1: 判定のみ行い、マージ API は呼びません。"
  fi
  # 1件の失敗で他を止めないため、PR ごとに結果を取って次へ進む
  for n in "$@"; do
    if line="$(process_pr "$repo" "$n")"; then
      merged=$((merged + 1))
    else
      skipped=$((skipped + 1))
    fi
    echo "$line"
  done
  echo "マージ ${merged} 件、スキップ ${skipped} 件"
  if [[ "$skipped" -gt 0 ]]; then
    return 1
  fi
  return 0
}

main "$@"
