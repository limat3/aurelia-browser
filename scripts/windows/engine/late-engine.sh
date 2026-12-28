#!/usr/bin/env bash
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
days=${LATE_AFTER_DAYS:-7}
ours=$(sed -n '/^\[helium-windows\]/,/^\[/s/^tag = //p' scripts/windows/engine/helium-pins.ini)
[ -n "$ours" ] || { echo "late-engine: no Helium version in helium-pins.ini" >&2; exit 1; }
waiting=$(gh api "repos/imputnet/helium-windows/releases?per_page=30" \
  --jq "[.[] | select((.prerelease or .draft | not) and (.published_at | fromdateiso8601) < now - $days * 86400) | .tag_name] | .[]" | sort -V | tail -1)
if [ -z "$waiting" ] || [ "$(printf '%s\n%s\n' "$ours" "$waiting" | sort -V | tail -1)" = "$ours" ]; then
  echo "late-engine: no Helium release has waited $days days (ours: $ours)"
  exit 0
fi
"$(dirname "$0")/tell-owner.sh" "Security update late: Helium $waiting" \
  "Helium $waiting has been out for more than $days days, but no engine with it is ready. Aurelia still uses Helium $ours. Please decide whether to wait or build the engine another way."
