#!/bin/sh
# Builds Synagy Code and installs it for the current user: scode, syc, synagy-talk and an entry in the app menu, or an app on a Mac.
# Another place than ~/.local: PREFIX=/usr/local ./install.sh
set -eu
cd "$(dirname "$0")"
PREFIX="${PREFIX:-$HOME/.local}"
PATH="$PATH:$HOME/.cargo/bin"
command -v cargo >/dev/null || { echo "Rust is missing. Get it at https://rustup.rs and run this again."; exit 1; }
cargo build --release --locked
target="${CARGO_TARGET_DIR:-target}/release"
if [ "$(uname -s)" = Darwin ]; then
    # The same app that people download.
    name=synagy-code-local
    CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}" sh scripts/package.sh "" "$name"
    SYNAGY_CODE_FROM="file://$PWD/dist" SYNAGY_CODE_NAME="$name.tar.gz" PREFIX="$PREFIX" sh site/public/install.sh
    exit
fi
install -Dm755 "$target/scode" "$PREFIX/bin/scode"
install -Dm755 "$target/syc" "$PREFIX/bin/syc"
install -Dm755 "$target/synagy-talk" "$PREFIX/bin/synagy-talk"
install -Dm644 assets/synagy-code.svg "$PREFIX/share/icons/hicolor/scalable/apps/synagy-code.svg"
install -d "$PREFIX/share/applications"
sed "s|^Exec=.*|Exec=$PREFIX/bin/scode|" assets/synagy-code.desktop > "$PREFIX/share/applications/synagy-code.desktop"
case ":$PATH:" in *":$PREFIX/bin:"*) ;; *) echo "Add $PREFIX/bin to your PATH." ;; esac
echo "Done. Start it with scode or syc."
