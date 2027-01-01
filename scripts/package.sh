#!/bin/sh
# Puts the finished programs into the file that people download: package.sh <target> <name>, into dist/
set -eu
cd "$(dirname "$0")/.."
target="$1" name="$2" built="${CARGO_TARGET_DIR:-target}/$1/release"
# Without a target it is the one of this Mac.
target="${target:-$(rustc -vV | sed -n "s/^host: //p")}"
rm -rf dist/synagy-code
mkdir -p dist/synagy-code
python="$(command -v python3 || command -v python)"
"$python" scripts/licences.py "$target" >dist/synagy-code/LICENCES.txt
cp LICENSE dist/synagy-code/LICENSE.txt
case "$target" in
    *windows*)
        cp "$built/scode.exe" "$built/syc.exe" "$built/synagy-talk.exe" dist/synagy-code/
        file="$name.zip"
        (cd dist && "${SystemRoot:-C:/Windows}/System32/tar.exe" -a -cf "$file" synagy-code)
        ;;
    *apple*)
        # An app, so that it has an icon, a name and may ask for the microphone. Without an account at Apple it is only
        # signed for itself: that is enough for a download with curl, but not for one with a browser.
        app="dist/synagy-code/Synagy Code.app"
        version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
        mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
        cp "$built/scode" "$built/syc" "$built/synagy-talk" "$app/Contents/MacOS/"
        cp assets/synagy-code.icns "$app/Contents/Resources/"
        sed "s/VERSION/$version/" assets/Info.plist >"$app/Contents/Info.plist"
        codesign --force --sign - "$app/Contents/MacOS/syc"
        codesign --force --sign - "$app/Contents/MacOS/synagy-talk"
        # With the hardened runtime no other program of the user can read its memory, and with it the keys in the vault. What
        # it would forbid too stands in the list: the microphone, and the engine for speech, which somebody else signed.
        codesign --force --options runtime --entitlements assets/entitlements.plist --sign - "$app"
        file="$name.tar.gz"
        COPYFILE_DISABLE=1 tar --uid 0 --gid 0 -czf "dist/$file" -C dist synagy-code
        ;;
    *)
        cp "$built/scode" "$built/syc" "$built/synagy-talk" assets/synagy-code.svg assets/synagy-code.desktop dist/synagy-code/
        file="$name.tar.gz"
        tar --owner=0 --group=0 -czf "dist/$file" -C dist synagy-code
        ;;
esac
cd dist
if command -v sha256sum >/dev/null; then sha256sum "$file"; else shasum -a 256 "$file"; fi | sed 's/ \*/  /' >"$file.sha256"
rm -r synagy-code
cat "$file.sha256"
