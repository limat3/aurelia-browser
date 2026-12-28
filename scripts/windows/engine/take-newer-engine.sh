#!/usr/bin/env bash
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
pins=scripts/windows/engine/helium-pins.ini
git fetch --quiet --depth 1 --filter=blob:none "${ENGINE_SOURCE:-https://github.com/ardia-browser/ardia.git}" "${ENGINE_REF:-main}"
source=$(git rev-parse FETCH_HEAD)

versions() { sed -n 's/^\(version\|tag\) = //p' | paste -sd' '; }
ours=$(versions < "$pins")
theirs=$(git show "$source:$pins" | versions)
newest=$(printf '%s\n%s\n' "${ours%% *}" "${theirs%% *}" | sort -V | tail -1)
if [ "$ours" = "$theirs" ] || [ "$newest" != "${theirs%% *}" ]; then
  echo "take-newer-engine: no newer engine (ours: $ours, ready: $theirs)"
  exit 0
fi

built_from=$(git show "$source:scripts/windows/engine/prebuilt.json" | sed -n 's/.*"source": "\([0-9a-f]\{40\}\)".*/\1/p')
git fetch --quiet --depth 1 --filter=blob:none "${ENGINE_SOURCE:-https://github.com/ardia-browser/ardia.git}" "$built_from"
if [ "$(git show "$built_from:$pins" | versions)" != "$theirs" ]; then
  echo "take-newer-engine: the engine for $theirs isn't built yet"
  exit 0
fi

branch="engine-${theirs// /-}"
if git ls-remote --exit-code --heads origin "$branch" > /dev/null; then
  echo "take-newer-engine: $branch already has it"
  exit 0
fi
git switch --quiet -c "$branch"
git checkout "$source" -- "$pins" scripts/windows/engine/prebuilt.json engine/patches/build/env.sh engine/patches/build/helium-pins.ini
git -c user.name="github-actions[bot]" -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit --quiet -m "chore: take the engine with Chromium ${theirs%% *}" -m "It brings Helium's newest security fixes. Merge it once its build and tests pass."
[ -z "${DRY_RUN:-}" ] || { git show --stat --oneline HEAD; exit 0; }
git push --quiet origin "$branch"
gh workflow run aurelia.yml --ref "$branch"
echo "take-newer-engine: building $branch"
