#!/usr/bin/env bash
# Re-pins the SHA-256 in scripts/fetch-nono.sh to the release asset of the VERSION set there.
# Renovate runs it after bumping nono (postUpgradeTasks); run it by hand after changing VERSION.
set -euo pipefail
cd "$(dirname "$0")/.."

FILE=scripts/fetch-nono.sh
VERSION="$(sed -n 's/^VERSION="\(v[^"]*\)"$/\1/p' "$FILE")"
[[ "$VERSION" =~ ^v[0-9]+\.[0-9]+\.[0-9]+([-.][0-9A-Za-z.]+)?$ ]] || { echo "No valid VERSION in $FILE" >&2; exit 1; }
ASSET="nono-${VERSION}-aarch64-apple-darwin.tar.gz"
URL="https://github.com/nolabs-ai/nono/releases/download/${VERSION}/${ASSET}"

TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
curl -fsSL --proto '=https' --retry 2 -o "$TMP/$ASSET" "$URL"
if command -v sha256sum >/dev/null; then SUM="$(sha256sum "$TMP/$ASSET" | cut -d' ' -f1)"; else SUM="$(shasum -a 256 "$TMP/$ASSET" | cut -d' ' -f1)"; fi
[[ "$SUM" =~ ^[0-9a-f]{64}$ ]] || { echo "Could not hash $ASSET" >&2; exit 1; }

# The release may publish its own checksum file; if it does, it must agree.
if curl -fsSL --proto '=https' -o "$TMP/sums" "$URL.sha256" 2>/dev/null; then
  grep -qi "$SUM" "$TMP/sums" || { echo "Checksum of $ASSET doesn't match the published $ASSET.sha256" >&2; exit 1; }
fi

sed -i.bak -E "s/^SHA256=\"[0-9a-f]{64}\"$/SHA256=\"$SUM\"/" "$FILE" && rm -f "$FILE.bak"
grep -q "^SHA256=\"$SUM\"$" "$FILE" || { echo "Could not update SHA256 in $FILE" >&2; exit 1; }
echo "nono $VERSION: $SUM"
