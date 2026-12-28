#!/bin/sh
# Installs Synagy Code for the current user, on Linux and macOS. No Rust, no root.
#   curl -fsSL https://code.synagy.org/install.sh | sh
# Another place than ~/.local: PREFIX=/usr/local. On a Mac the app goes to ~/Applications, or to APPS.
# To build it yourself instead: https://github.com/sernoxxx/synagy-code
set -eu

main() {
    from="${SYNAGY_CODE_FROM:-https://github.com/sernoxxx/synagy-code/releases/latest/download}"
    prefix="${PREFIX:-$HOME/.local}"
    system="$(uname -s)" machine="$(uname -m)" sum=sha256sum

    case "$system" in
        Linux) system=linux ;;
        Darwin)
            system=macos sum="shasum -a 256"
            # A terminal that runs under Rosetta does not know what it runs on.
            [ "$(sysctl -n hw.optional.arm64 2>/dev/null || true)" != 1 ] || machine=aarch64
            ;;
        *) stop "Synagy Code runs on Linux, macOS and Windows. For Windows: irm https://code.synagy.org/install.ps1 | iex" ;;
    esac
    case "$machine" in
        x86_64 | amd64) name="synagy-code-$system-x86_64.tar.gz" ;;
        aarch64 | arm64) name="synagy-code-$system-aarch64.tar.gz" ;;
        *) stop "There is no finished download for $machine. It can be built: https://github.com/sernoxxx/synagy-code" ;;
    esac
    name="${SYNAGY_CODE_NAME:-$name}"
    for c in curl tar "${sum%% *}"; do command -v "$c" >/dev/null || stop "$c is missing."; done

    dir="$(mktemp -d)"
    trap 'rm -rf "$dir"' EXIT
    echo "Downloading Synagy Code"
    curl -fsSL "$from/$name.sha256" -o "$dir/$name.sha256"
    curl -fL --progress-bar "$from/$name" -o "$dir/$name"
    (cd "$dir" && $sum -c "$name.sha256" >/dev/null 2>&1) || stop "The download is damaged. Please try it again."
    tar -xzf "$dir/$name" -C "$dir"
    new="$dir/synagy-code"

    mkdir -p "$prefix/bin"
    if [ "$system" = macos ]; then mac; else linux; fi

    echo
    echo "$version is installed."
    case ":$PATH:" in
        *":$prefix/bin:"*) echo "Start it with: scode" ;;
        *) echo "Start it from $menu, or with: $prefix/bin/scode" ;;
    esac
}

linux() {
    menu="the app menu"
    version="$("$new/scode" --version 2>/dev/null)" || stop "This Linux is too old for the finished download. It can be built: https://github.com/sernoxxx/synagy-code"
    mkdir -p "$prefix/share/applications" "$prefix/share/icons/hicolor/scalable/apps"
    # A running scode must not be written over, so the new file takes its name.
    for f in synagy-talk syc scode; do
        # Versions up to 0.5.1 have no synagy-talk.
        [ -f "$new/$f" ] || continue
        cp "$new/$f" "$prefix/bin/.$f.new"
        chmod 755 "$prefix/bin/.$f.new"
        mv -f "$prefix/bin/.$f.new" "$prefix/bin/$f"
    done
    cp "$new/synagy-code.svg" "$prefix/share/icons/hicolor/scalable/apps/"
    sed "s|^Exec=.*|Exec=$prefix/bin/scode|" "$new/synagy-code.desktop" >"$prefix/share/applications/synagy-code.desktop"
}

mac() {
    menu="Spotlight or Launchpad"
    app="Synagy Code.app" apps="${APPS:-$HOME/Applications}"
    version="$("$new/$app/Contents/MacOS/scode" --version 2>/dev/null)" || stop "This macOS is too old for the finished download. It needs macOS 11 or newer."
    mkdir -p "$apps"
    # The one that runs goes on until it is closed.
    rm -rf "$apps/.$app.new"
    cp -R "$new/$app" "$apps/.$app.new"
    rm -rf "${apps:?}/$app"
    mv "$apps/.$app.new" "$apps/$app"
    for f in synagy-talk syc scode; do
        # Versions up to 0.5.1 have no synagy-talk.
        [ -f "$apps/$app/Contents/MacOS/$f" ] || continue
        ln -sf "$apps/$app/Contents/MacOS/$f" "$prefix/bin/$f"
    done
}

stop() {
    echo "$1" >&2
    exit 1
}

# Everything stands in functions, so half a download does nothing.
main
