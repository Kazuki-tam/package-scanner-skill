#!/bin/sh
# Puts the files of a release together, for release.yml and for the checks in ci.yml:
#
#   release/package.sh <folder with the builds> <folder for the result>
#
# The builds are <system>/pkscan, or <system>/pkscan.exe. What is missing is an error.

set -eu

builds="$1"
output="$2"
root="$(cd "$(dirname "$0")/.." && pwd)"
version="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml" | head -n 1)"
mkdir -p "$output"
builds="$(cd "$builds" && pwd)"
output="$(cd "$output" && pwd)"
[ -n "$version" ] && [ -z "$(ls -A "$output")" ]

get_sha256() {
  sha256sum "$1" | cut -d ' ' -f 1
}

temporary="$(mktemp -d)"
trap 'rm -rf "$temporary"' EXIT
cp -R "$root/npm" "$temporary/npm"
mkdir "$temporary/npm/programs"
cp "$root/LICENSE" "$root/README.md" "$temporary/npm/"
replacements="s/@VERSION@/$version/"

for system in darwin-arm64 darwin-x64 linux-arm64 linux-x64 windows-x64; do
  name="pkscan"
  [ "$system" != "windows-x64" ] || name="pkscan.exe"
  # A download of an artifact loses the mode.
  chmod 755 "$builds/$system/$name"
  mkdir "$temporary/$system" "$temporary/npm/programs/$system"
  cp "$builds/$system/$name" "$root/LICENSE" "$temporary/$system/"
  cp "$builds/$system/$name" "$temporary/npm/programs/$system/"
  if [ "$system" = "windows-x64" ]; then
    archive="$output/pkscan-$system.zip"
    (cd "$temporary/$system" && zip -qX "$archive" "$name" LICENSE)
  else
    archive="$output/pkscan-$system.tar.gz"
    tar -C "$temporary/$system" --owner=0 --group=0 --numeric-owner -czf "$archive" "$name" LICENSE
  fi
  key="$(echo "$system" | tr 'a-z-' 'A-Z_')"
  replacements="$replacements;s/@SHA256_$key@/$(get_sha256 "$archive")/"
done

for installer in pkscan-installer.sh pkscan-installer.ps1; do
  sed "$replacements" "$root/release/$installer" > "$output/$installer"
  if grep -q '@[A-Z0-9_]*@' "$output/$installer"; then
    echo "error: $installer has a value that was not filled in" >&2
    exit 1
  fi
done

(cd "$temporary/npm" && npm version --no-git-tag-version --allow-same-version "$version" > /dev/null &&
  npm pack --silent --pack-destination "$output" > /dev/null)
(cd "$output" && sha256sum ./* | sed 's#\./##' > "$temporary/SHA256SUMS" && mv "$temporary/SHA256SUMS" .)
