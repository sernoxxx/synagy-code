#!/bin/sh
# Puts the finished programs into the file that people download: package.sh <target> <name>, into dist/
set -eu
cd "$(dirname "$0")/.."
target="$1" name="$2"
rm -rf dist/synagy-code
mkdir -p dist/synagy-code
python="$(command -v python3 || command -v python)"
"$python" scripts/licences.py "$target" >dist/synagy-code/LICENCES.txt
cp LICENSE dist/synagy-code/LICENSE.txt
cd dist
case "$target" in
    *windows*)
        cp "../target/$target/release/scode.exe" "../target/$target/release/syc.exe" synagy-code/
        file="$name.zip"
        "${SystemRoot:-C:/Windows}/System32/tar.exe" -a -cf "$file" synagy-code
        ;;
    *)
        cp "../target/$target/release/scode" "../target/$target/release/syc" ../assets/synagy-code.svg ../assets/synagy-code.desktop synagy-code/
        file="$name.tar.gz"
        tar --owner=0 --group=0 -czf "$file" synagy-code
        ;;
esac
sha256sum "$file" | sed 's/ \*/  /' >"$file.sha256"
rm -r synagy-code
cat "$file.sha256"
