#!/usr/bin/env bash
# Read-only comparison. Never merge or execute code from the fetched revision.
set -euo pipefail
cd "$(dirname "$0")/.."
base=$(cat rust/upstream-revision)
if [[ $# -eq 0 ]]; then
    git fetch --no-tags https://github.com/PathOfBuildingCommunity/PathOfBuilding-PoE2.git refs/heads/dev
    tip=$(git rev-parse FETCH_HEAD)
else
    tip=$(git rev-parse --verify --end-of-options "$1^{commit}")
fi
git merge-base --is-ancestor "$base" "$tip" || { echo "Cannot compare this history with the reviewed upstream revision" >&2; exit 2; }
echo "Reviewed $base"
echo "Upstream $tip"
git log --oneline "$base..$tip" -- src runtime spec
if git diff --quiet "$base" "$tip" -- src runtime spec; then
    echo "No changes to PoB source, runtime or tests."
    exit 0
fi
# Compare complete sets so moving a handler or rewording a label does not
# look like a new calculation. Read the Lua as text, including on CI.
calculation_keys() {
    local revision=$1
    git show "$revision:src/Modules/CalcTriggers.lua" | awk -F'"' '
        /^local (configTable|metaGemConfigs) = \{/ { active=1; next }
        /^}/ { active=0 }
        active && /^[[:space:]]*\["[[:alnum:]_]+"\] = / { print "Trigger", $2 }
    '
    git show "$revision:src/Modules/ConfigOptions.lua" | awk -F'"' '
        /^[[:space:]]*\{ var = "[[:alnum:]_]+", / { print "Configuration", $2 }
    '
}
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
if git cat-file -e "$tip:src/Modules/CalcTriggers.lua" &&
   git cat-file -e "$tip:src/Modules/ConfigOptions.lua"; then
    calculation_keys "$base" | LC_ALL=C sort -u > "$work/base"
    calculation_keys "$tip" | LC_ALL=C sort -u > "$work/tip"
    LC_ALL=C comm -13 "$work/base" "$work/tip" | sed 's/^/Added    /'
    LC_ALL=C comm -23 "$work/base" "$work/tip" | sed 's/^/Removed  /'
else
    echo "Cannot compare calculation keys. Check for moved or deleted modules." >&2
fi
git diff --name-status "$base" "$tip" -- src runtime spec | awk '{
    category="UI and runtime"
    if ($NF ~ /^src\/(Data|TreeData|Export)\// || $NF == "src/GameVersions.lua") category="Game data and export"
    if ($NF ~ /^src\/(Modules|Classes)\//) category="Logic, build format and UI"
    if ($NF ~ /^spec\//) category="Reference tests"
    print category "\t" $0
}' | sort
echo "Review these changes against the Rust implementation before advancing rust/upstream-revision."
exit 1
