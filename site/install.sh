#!/bin/sh
# Installs Synagy Code for the current user, and herdr if it is missing. No Rust, no root.
#   curl -fsSL https://code.synagy.org/install.sh | sh
# Another place than ~/.local: PREFIX=/usr/local. Without herdr: SKIP_HERDR=1.
# To build it yourself instead: https://github.com/sernoxxx/synagy-code
set -eu

main() {
    from="${SYNAGY_CODE_FROM:-https://github.com/sernoxxx/synagy-code/releases/latest/download}"
    prefix="${PREFIX:-$HOME/.local}"

    [ "$(uname -s)" = Linux ] || stop "Synagy Code runs on Linux and Windows. For Windows: irm https://code.synagy.org/install.ps1 | iex"
    case "$(uname -m)" in
        x86_64 | amd64) name=synagy-code-linux-x86_64.tar.gz ;;
        aarch64 | arm64) name=synagy-code-linux-aarch64.tar.gz ;;
        *) stop "There is no finished download for $(uname -m). It can be built: https://github.com/sernoxxx/synagy-code" ;;
    esac
    for c in curl tar sha256sum; do command -v "$c" >/dev/null || stop "$c is missing."; done

    dir="$(mktemp -d)"
    trap 'rm -rf "$dir"' EXIT
    echo "Downloading Synagy Code"
    curl -fsSL "$from/$name.sha256" -o "$dir/$name.sha256"
    curl -fL --progress-bar "$from/$name" -o "$dir/$name"
    (cd "$dir" && sha256sum -c "$name.sha256" >/dev/null 2>&1) || stop "The download is damaged. Please try it again."
    tar -xzf "$dir/$name" -C "$dir"
    new="$dir/synagy-code"
    version="$("$new/scode" --version 2>/dev/null)" || stop "This Linux is too old for the finished download. It can be built: https://github.com/sernoxxx/synagy-code"

    mkdir -p "$prefix/bin" "$prefix/share/applications" "$prefix/share/icons/hicolor/scalable/apps"
    # A running scode must not be written over, so the new file takes its name.
    for f in syc scode; do
        cp "$new/$f" "$prefix/bin/.$f.new"
        chmod 755 "$prefix/bin/.$f.new"
        mv -f "$prefix/bin/.$f.new" "$prefix/bin/$f"
    done
    cp "$new/synagy-code.svg" "$prefix/share/icons/hicolor/scalable/apps/"
    sed "s|^Exec=.*|Exec=$prefix/bin/scode|" "$new/synagy-code.desktop" >"$prefix/share/applications/synagy-code.desktop"

    if [ -z "${SKIP_HERDR:-}" ] && ! command -v herdr >/dev/null && [ ! -x "$HOME/.local/bin/herdr" ]; then
        echo "Installing herdr, which runs the sessions (https://herdr.dev)"
        curl -fsSL https://herdr.dev/install.sh | sh || echo "herdr could not be installed. Get it at https://herdr.dev"
    fi

    echo
    echo "$version is installed."
    case ":$PATH:" in
        *":$prefix/bin:"*) echo "Start it with: scode" ;;
        *) echo "Start it from the app menu, or with: $prefix/bin/scode" ;;
    esac
}

stop() {
    echo "$1" >&2
    exit 1
}

# Everything stands in functions, so half a download does nothing.
main
