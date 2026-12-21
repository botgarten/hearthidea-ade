#!/usr/bin/env bash
# Cuts a HIDE release (Apple Silicon only).
#
#   scripts/release.sh v2.0.0          (or a pre-release: v2.1.0-beta.1)
#
# 1. checks: clean main, in sync with origin, tests green
# 2. version: package.json, Cargo.toml (workspace) and tauri.conf.json get the new version
# 3. CHANGELOG.md: the "Unveröffentlicht" section becomes this version (committed to main);
#    CHANGELOG.en.md: the same for "Unreleased"
# 4. annotated tag + push
# 5. GitHub Actions (.github/workflows/ci.yml) builds, tests and publishes the release
#    with the app zip, its SHA-256, latest-version.txt, CHANGELOG.md and install.sh;
#    the app and install.sh read them from
#    https://github.com/<repo>/releases/latest/download/<file>
set -euo pipefail
cd "$(dirname "$0")/.."

REPO="${HEARTHIDEA_REPO:-botgarten/hearthidea-ade}"

VERSION="${1:-}"
if [[ ! "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]]; then
  echo "Usage: scripts/release.sh vX.Y.Z[-pre.N]" >&2
  exit 1
fi
PLAIN="${VERSION#v}"

step() { printf '\n\033[1m==>\033[0m %s\n' "$*"; }
fail() { printf '\033[0;31m[ERROR]\033[0m %s\n' "$*" >&2; exit 1; }

step "Checks"
[[ -z "$(git status --porcelain)" ]] || fail "Working tree not clean – commit first."
[[ "$(git rev-parse --abbrev-ref HEAD)" == "main" ]] || fail "Releases are cut from main."
git fetch --quiet --tags origin
[[ "$(git rev-parse HEAD)" == "$(git rev-parse origin/main)" ]] || fail "main is not in sync with origin/main – push or pull first."
git rev-parse -q --verify "refs/tags/$VERSION" >/dev/null && fail "Tag $VERSION already exists."

step "Tests"
scripts/fetch-nono.sh >/dev/null
npx tsc --noEmit -p .
npx vitest run
cargo test --workspace

step "Version $PLAIN"
npm version --no-git-tag-version --allow-same-version "$PLAIN" >/dev/null
sed -i '' -E "1,/^version = /s/^version = \".*\"/version = \"$PLAIN\"/" Cargo.toml
sed -i '' -E "s/\"version\": \"[^\"]*\"/\"version\": \"$PLAIN\"/" src-tauri/tauri.conf.json
cargo metadata --format-version 1 >/dev/null  # refreshes Cargo.lock

step "Changelog"
UNRELEASED="$(awk '/^## Unveröffentlicht/{on=1;next} /^## /{on=0} on' CHANGELOG.md | sed '/^[[:space:]]*$/d')"
HEADING="## $PLAIN · $(date +%Y-%m-%d)"
if [[ -n "$UNRELEASED" ]]; then
  awk -v h="$HEADING" '/^## Unveröffentlicht/{print h; next} {print}' CHANGELOG.md > CHANGELOG.md.tmp && mv CHANGELOG.md.tmp CHANGELOG.md
else
  PREV="$(git describe --tags --abbrev=0 2>/dev/null || true)"
  NOTES="$(git log --no-merges --format='- %s' ${PREV:+$PREV..}HEAD | head -n 60 || true)"
  { sed -n '1,2p' CHANGELOG.md; printf '%s\n\n%s\n\n' "$HEADING" "${NOTES:--}"; sed '1,2d' CHANGELOG.md; } > CHANGELOG.md.tmp && mv CHANGELOG.md.tmp CHANGELOG.md
fi
# English notes shown in the app (optional: without an entry it falls back to German).
awk -v h="$HEADING" '/^## Unreleased/{print h; next} {print}' CHANGELOG.en.md > CHANGELOG.en.md.tmp && mv CHANGELOG.en.md.tmp CHANGELOG.en.md
sed -n '1,12p' CHANGELOG.md
git add CHANGELOG.md CHANGELOG.en.md package.json package-lock.json Cargo.toml src-tauri/tauri.conf.json Cargo.lock
git commit -q -m "Release $VERSION"

step "Tag and push"
git tag -a "$VERSION" -m "HIDE $VERSION"
git push origin main "$VERSION"
echo "GitHub Actions baut und veröffentlicht jetzt das Release: https://github.com/$REPO/actions"
echo "Danach: https://github.com/$REPO/releases/tag/$VERSION"
[[ "$PLAIN" == *-* ]] || echo "Homebrew: botgarten/homebrew-tap übernimmt das Release innerhalb einer Stunde (sofort: gh workflow run update-casks.yml --repo botgarten/homebrew-tap)."
