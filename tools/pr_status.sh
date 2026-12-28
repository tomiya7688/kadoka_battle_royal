#!/usr/bin/env bash
set -euo pipefail
# 開いている PR ごとの CI 状態と、開いている Issue の件数を表示する（読み取り専用）。
#
# 使い方: tools/pr_status.sh [PR番号]
#   PR番号を省略すると開いている PR を全件表示する。
#   gh api だけを使う（GraphQL と gh pr は使わない）。マージや変更はしない。
#
# 表示: 「#番号 ブランチ SHA(7桁) check:状態 test-linux:状態 test-windows:状態」を1PRずつ、最後に Issue 件数。
#   状態は success / failure / queued。該当ジョブが無い場合は「なし」、PR にチェックが1件も無い場合は「CIなし」。
# リポジトリ名は git remote の URL（origin）から取る。トークンや秘密は表示・保存しない。

# 対象ジョブ名（CI のジョブ名と一致させる）
JOBS=(check test-linux test-windows)

# 使い方の表示
usage() {
  echo "使い方: tools/pr_status.sh [PR番号]" >&2
}

# 関数: origin の URL から owner/repo を取り出す
# 引数: なし
# 戻り値: 標準出力に owner/repo（例: owner/name）。取れない時は終了コード1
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

# 関数: 1つのコミットの CI ジョブ状態を「job:状態」の並びで返す
# 引数: $1=リポジトリ（owner/repo）、$2=コミットSHA（完全な値）
# 戻り値: 標準出力に「check:success test-linux:queued ...」形式の1行。チェックが無い時は「CIなし」
ci_summary() {
  local repo="$1" sha="$2"
  local runs
  # 各チェックを「名前<TAB>状態<TAB>結論」で取得する
  runs="$(gh api "repos/${repo}/commits/${sha}/check-runs?per_page=100" \
    --jq '.check_runs[] | [.name, .status, (.conclusion // "")] | @tsv')"
  if [[ -z "$runs" ]]; then
    echo "CIなし"
    return 0
  fi
  local job line name status conclusion state parts=()
  for job in "${JOBS[@]}"; do
    # 同名のチェックが複数あれば最後のものを使う
    line="$(printf '%s\n' "$runs" | awk -F'\t' -v j="$job" '$1 == j { r = $0 } END { print r }')"
    if [[ -z "$line" ]]; then
      state="なし"
    else
      IFS=$'\t' read -r name status conclusion <<< "$line"
      if [[ "$status" != "completed" ]]; then
        state="queued"
      elif [[ "$conclusion" == "success" ]]; then
        state="success"
      else
        state="failure"
      fi
    fi
    parts+=("${job}:${state}")
  done
  printf '%s\n' "${parts[*]}"
}

# 関数: 開いている PR を1件ずつ表示する
# 引数: $1=リポジトリ（owner/repo）、$2=PR番号（空なら全件）
# 戻り値: 標準出力に PR ごとの1行。対象が無い時は「開いている PR はありません」
show_prs() {
  local repo="$1" only="$2"
  local rows number ref sha short
  rows="$(gh api --paginate "repos/${repo}/pulls?state=open&per_page=100" \
    --jq '.[] | [.number, .head.ref, .head.sha] | @tsv')"
  if [[ -n "$only" ]]; then
    rows="$(printf '%s\n' "$rows" | awk -F'\t' -v n="$only" '$1 == n')"
  fi
  if [[ -z "$rows" ]]; then
    echo "開いている PR はありません"
    return 0
  fi
  while IFS=$'\t' read -r number ref sha; do
    [[ -z "$number" ]] && continue
    short="${sha:0:7}"
    echo "#${number} ${ref} ${short} $(ci_summary "$repo" "$sha")"
  done <<< "$rows"
}

# 関数: 開いている Issue の件数を表示する（PR は除く）
# 引数: $1=リポジトリ（owner/repo）
# 戻り値: 標準出力に「開いている Issue: N 件」
show_issue_count() {
  local repo="$1" count
  # issues API は PR も含むため、pull_request を持つ要素は除く
  count="$(gh api --paginate "repos/${repo}/issues?state=open&per_page=100" \
    --jq '[.[] | select(has("pull_request") | not)] | length' | awk '{ s += $1 } END { print s + 0 }')"
  echo "開いている Issue: ${count} 件"
}

# 関数: スクリプトの入口。引数を検証し、PR状態と Issue 件数を表示する
# 引数: $1=PR番号（省略可）
# 戻り値: 0=成功 / 1=失敗（gh や origin の取得に失敗）/ 2=引数エラー
main() {
  local only="${1:-}"
  if [[ -n "$only" && ! "$only" =~ ^[0-9]+$ ]]; then
    usage
    return 2
  fi
  if [[ $# -gt 1 ]]; then
    usage
    return 2
  fi
  local repo
  repo="$(repo_slug)"
  echo "リポジトリ: ${repo}"
  show_prs "$repo" "$only"
  show_issue_count "$repo"
}

main "$@"
