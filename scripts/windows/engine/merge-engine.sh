#!/usr/bin/env bash
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
branch=$GITHUB_REF_NAME
tell=$PWD/scripts/windows/engine/tell-owner.sh
if [ "$PASSED" != true ]; then
  "$tell" "Security update needs you: $branch" \
    "The new engine didn't pass Aurelia's build or tests, so it wasn't taken. Aurelia keeps the engine it has. What failed: $RUN"
  exit 0
fi
git config user.name "github-actions[bot]"
git config user.email "41898282+github-actions[bot]@users.noreply.github.com"
tested=$(git rev-parse HEAD)
git switch --quiet -C aurelia origin/aurelia
git merge --quiet --no-edit "$tested"
git push --quiet origin aurelia
git push --quiet origin --delete "$branch"
installer=$RUN
if [ "$(git rev-parse HEAD)" != "$tested" ]; then
  gh workflow run aurelia.yml --ref aurelia
  installer="$GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/workflows/aurelia.yml?query=branch%3Aaurelia"
fi
"$tell" "Security update ready: $branch" \
  "The new engine passed every test and is part of Aurelia now. The installer is Aurelia-Setup-arm64 at $installer"
