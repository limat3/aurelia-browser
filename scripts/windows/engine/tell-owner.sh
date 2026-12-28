#!/usr/bin/env bash
set -euo pipefail

title=$1
body=$2
owner=${GITHUB_REPOSITORY%%/*}
if gh issue list --repo "$GITHUB_REPOSITORY" --state open --limit 200 --json title --jq '.[].title' | grep -Fxq -- "$title"; then
  echo "tell-owner: an open issue already says: $title"
  exit 0
fi
[ -z "${DRY_RUN:-}" ] || { printf 'tell-owner: %s\n%s\n' "$title" "$body"; exit 0; }
gh issue create --repo "$GITHUB_REPOSITORY" --title "$title" --body "@$owner $body" --assignee "$owner"
