#!/usr/bin/env bash
set -euo pipefail
# .claude/worktrees/ の作業ツリーのうち、変更が無く未 push のコミットも無いものを片付ける。
#
# 使い方: tools/clean_worktrees.sh [--apply]
#   既定は確認のみ（削除候補と、残す理由を表示する）。--apply を付けた時だけ削除する。
#   削除の条件: git status --porcelain が空 かつ HEAD に「どのリモート追跡ブランチにも無いコミット」が無い。
#   残す理由（未コミットの変更・未 push のコミット・ロック中・実体なし）は1件ずつ表示する。
#   削除後に git worktree prune を実行する。ブランチは削除しない。
# 戻り値: 0=正常終了 / 1=失敗 / 2=引数エラー

# 作業ツリーを置く相対ディレクトリ（メインのリポジトリ直下）
WORKTREE_SUBDIR=".claude/worktrees"

# 使い方の表示
usage() {
  echo "使い方: tools/clean_worktrees.sh [--apply]" >&2
}

# 関数: メインのリポジトリのルートを返す（どの作業ツリーから呼んでも同じ値）
# 引数: なし
# 戻り値: 標準出力にメインのリポジトリの絶対パス
main_root() {
  local common
  common="$(git rev-parse --path-format=absolute --git-common-dir)"
  # 共通の .git ディレクトリの親がメインの作業ツリー
  dirname "$common"
}

# 関数: 作業ツリーの一覧（パスとロック状態）を返す
# 引数: なし
# 戻り値: 標準出力に「パス<TAB>locked または空」の行（porcelain 形式から作る）
list_worktrees() {
  git worktree list --porcelain | awk '
    /^worktree / { if (path != "") print path "\t" locked; path = substr($0, 10); locked = "" }
    /^locked/    { locked = "locked" }
    END          { if (path != "") print path "\t" locked }
  '
}

# 関数: 1つの作業ツリーについて、残す理由を返す（空なら削除してよい）
# 引数: $1=作業ツリーのパス、$2=ロック状態（locked または空）
# 戻り値: 標準出力に残す理由（1行）。削除してよい時は何も出さない
keep_reason() {
  local wt="$1" lock="$2"
  if [[ ! -d "$wt" ]]; then
    echo "作業ツリーの実体が無い（prune 対象）"
    return 0
  fi
  if [[ "$lock" == "locked" ]]; then
    echo "git worktree lock 中のため残す"
    return 0
  fi
  if [[ -n "$(git -C "$wt" status --porcelain)" ]]; then
    echo "未コミットの変更あり"
    return 0
  fi
  # どのリモート追跡ブランチにも含まれない HEAD のコミット数を数える（未 push の検出）
  local unpushed
  unpushed="$(git -C "$wt" rev-list --count HEAD --not --remotes)"
  if [[ "$unpushed" -gt 0 ]]; then
    echo "未 push のコミットが ${unpushed} 件あり"
    return 0
  fi
  return 0
}

# 関数: スクリプトの入口。候補を確認し、--apply の時だけ削除する
# 引数: $@（--apply のみ受け付ける）
# 戻り値: 0=正常終了 / 1=失敗 / 2=引数エラー
main() {
  local apply=0
  if [[ $# -gt 1 ]]; then
    usage
    return 2
  fi
  if [[ "${1:-}" == "--apply" ]]; then
    apply=1
  elif [[ $# -eq 1 ]]; then
    usage
    return 2
  fi

  local root self
  root="$(main_root)"
  self="$(git rev-parse --show-toplevel)"
  local prefix="${root}/${WORKTREE_SUBDIR}/"

  local path lock reason candidates=0 kept=0 removed=0
  local -a targets=()
  while IFS=$'\t' read -r path lock; do
    [[ -z "$path" ]] && continue
    # .claude/worktrees 配下のものだけを対象にする（メインや他の場所は触らない）
    [[ "$path" == "${prefix}"* ]] || continue
    # 今いる作業ツリーは消さない
    if [[ "$path" == "$self" ]]; then
      echo "残す: ${path}（現在の作業ツリーのため）"
      kept=$((kept + 1))
      continue
    fi
    reason="$(keep_reason "$path" "$lock")"
    if [[ -n "$reason" ]]; then
      echo "残す: ${path}（${reason}）"
      kept=$((kept + 1))
    else
      echo "削除候補: ${path}"
      candidates=$((candidates + 1))
      targets+=("$path")
    fi
  done < <(list_worktrees)

  echo "---"
  echo "削除候補: ${candidates} 件 / 残す: ${kept} 件"

  if [[ "$apply" -eq 0 ]]; then
    if [[ "$candidates" -gt 0 ]]; then
      echo "削除するには --apply を付けて再実行してください（今は何も削除していません）"
    fi
    return 0
  fi

  local wt
  for wt in "${targets[@]+"${targets[@]}"}"; do
    # 変更が無いことを確認済みなので --force は使わない（未追跡ファイルがあれば失敗する）
    if git worktree remove "$wt"; then
      echo "削除: ${wt}"
      removed=$((removed + 1))
    else
      echo "削除に失敗（残す）: ${wt}" >&2
    fi
  done
  git worktree prune
  echo "削除: ${removed} 件。git worktree prune を実行しました"
}

main "$@"
