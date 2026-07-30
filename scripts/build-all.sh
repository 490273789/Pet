#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "$0")/.."

if ! command -v gh >/dev/null 2>&1; then
  echo "缺少 GitHub CLI。请先执行：brew install gh && gh auth login" >&2
  exit 1
fi

if ! gh auth status >/dev/null 2>&1; then
  echo "GitHub CLI 尚未登录。请先执行：gh auth login" >&2
  exit 1
fi

if [[ -n "$(git status --porcelain)" ]]; then
  echo "工作区存在未提交改动。请先提交，再执行打包命令。" >&2
  exit 1
fi

branch="$(git branch --show-current)"
if [[ -z "$branch" ]]; then
  echo "当前处于 detached HEAD，无法确定要构建的分支。" >&2
  exit 1
fi

echo "==> 推送当前分支：$branch"
git push origin "$branch"

previous_run="$(
  gh run list \
    --workflow build.yml \
    --branch "$branch" \
    --event workflow_dispatch \
    --limit 1 \
    --json databaseId \
    --jq '.[0].databaseId // 0'
)"

echo "==> 触发 GitHub Actions 双平台打包"
gh workflow run build.yml --ref "$branch"

run_id=""
for _ in {1..30}; do
  candidate="$(
    gh run list \
      --workflow build.yml \
      --branch "$branch" \
      --event workflow_dispatch \
      --limit 1 \
      --json databaseId \
      --jq '.[0].databaseId // 0'
  )"
  if [[ "$candidate" != "0" && "$candidate" != "$previous_run" ]]; then
    run_id="$candidate"
    break
  fi
  sleep 2
done

if [[ -z "$run_id" ]]; then
  echo "已触发工作流，但未能取得本次 Run ID。请在 GitHub Actions 页面查看。" >&2
  exit 1
fi

echo "==> 等待工作流完成：$run_id"
gh run watch "$run_id" --exit-status

mkdir -p installers
rm -f \
  installers/Corner-Pet-macOS.dmg \
  installers/Corner-Pet-Windows.exe

echo "==> 下载两个安装包"
gh run download \
  "$run_id" \
  --name corner-pet-installers \
  --dir installers

test -f installers/Corner-Pet-macOS.dmg
test -f installers/Corner-Pet-Windows.exe

echo
echo "打包完成："
echo "  installers/Corner-Pet-macOS.dmg"
echo "  installers/Corner-Pet-Windows.exe"
