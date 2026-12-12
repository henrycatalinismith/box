#!/bin/sh
# Build, sign, notarize and publish Box.app as a GitHub release.
#
# Usage: scripts/release.sh [--dry-run]
#   --dry-run  build, notarize and zip, but don't tag or publish
#
# Versions are CalVer: YYYY.M.D, with a .N suffix for further releases on
# the same day. Needs a "Developer ID Application" identity in the keychain
# and notarytool credentials stored under the "box-notary" profile.
set -eu

cd "$(dirname "$0")/.."

identity="Developer ID Application: Henry Catalini Smith (VN3Q2R77A3)"
profile=box-notary

dry_run=
[ "${1:-}" = "--dry-run" ] && dry_run=1

if [ -z "$dry_run" ] && [ -n "$(git status --porcelain)" ]; then
    echo "Working tree is dirty; commit or stash first." >&2
    exit 1
fi

git fetch --tags --quiet
version=$(date +%Y.%-m.%-d)
if git rev-parse -q --verify "refs/tags/v$version" >/dev/null; then
    n=1
    while git rev-parse -q --verify "refs/tags/v$version.$n" >/dev/null; do
        n=$((n + 1))
    done
    version="$version.$n"
fi
echo "Releasing $version"

BOX_VERSION=$version SIGN_IDENTITY=$identity scripts/bundle.sh

app=target/release/Box.app
# A fixed asset name lets releases/latest/download/Box.zip always work.
zip=target/release/Box.zip

rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
xcrun notarytool submit "$zip" --keychain-profile "$profile" --wait
xcrun stapler staple "$app"
spctl --assess --type execute -vv "$app"

# Re-zip so the download carries the stapled ticket.
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
echo "Built $zip"

[ -n "$dry_run" ] && exit 0

git tag "v$version"
git push origin "v$version"
gh release create "v$version" "$zip" --title "Box $version" --generate-notes \
    --notes "Requires [zellij](https://zellij.dev) (\`brew install zellij\`). Apple Silicon only."

sha=$(shasum -a 256 "$zip" | cut -d' ' -f1)
sed -i '' \
    -e "s/^  version \".*\"/  version \"$version\"/" \
    -e "s/^  sha256 \".*\"/  sha256 \"$sha\"/" \
    Casks/box.rb
git commit -q -m "Update cask to $version" Casks/box.rb
git push -q origin HEAD
