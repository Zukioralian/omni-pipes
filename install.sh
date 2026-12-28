#!/bin/sh
# Installer for omni-pipes by Zukioralian.
# Installs from GitHub Releases, from source, or from crates.io.
#
#   ./install.sh                 interactive
#   ./install.sh --yes
#   ./install.sh --from-source --prefix ~/.local/bin
#
# POSIX sh, no dependencies beyond curl or wget (release mode),
# git + cargo (source mode), cargo (crates.io mode).

set -u

PROJECT="omni-pipes"
ALIAS="pipes"
CRATE="omni-pipes"
GITHUB_USER="Zukioralian"
PREFIX="${HOME:-.}/.local/bin"
PREFIX_SET=0
MODE=""
YES=0

# ---------------------------------------------------------------- language
case "${LANG:-}" in
    ru*|RU*) RU=1 ;;
    *)       RU=0 ;;
esac

# msg "russian" "english"
msg() {
    if [ "$RU" = 1 ]; then printf '%s\n' "$1"; else printf '%s\n' "$2"; fi
}
msgf() { # msgf "ru fmt" "en fmt" args...
    _ru=$1; _en=$2; shift 2
    if [ "$RU" = 1 ]; then printf "$_ru\n" "$@"; else printf "$_en\n" "$@"; fi
}

# ---------------------------------------------------------------- colours
if [ -t 1 ] && [ -z "${NO_COLOR:-}" ]; then
    C_BOLD=$(printf '\033[1m'); C_GREEN=$(printf '\033[32m')
    C_YELLOW=$(printf '\033[33m'); C_RED=$(printf '\033[31m')
    C_CYAN=$(printf '\033[36m'); C_OFF=$(printf '\033[0m')
else
    C_BOLD=""; C_GREEN=""; C_YELLOW=""; C_RED=""; C_CYAN=""; C_OFF=""
fi

info()  { printf '%s==>%s %s\n' "$C_CYAN" "$C_OFF" "$1"; }
ok()    { printf '%s ok %s %s\n' "$C_GREEN" "$C_OFF" "$1"; }
warn()  { printf '%swarn%s %s\n' "$C_YELLOW" "$C_OFF" "$1" >&2; }
err()   { printf '%serr %s %s\n' "$C_RED" "$C_OFF" "$1" >&2; }

# ---------------------------------------------------------------- helpers
alias_for() {
    printf '%s' "$ALIAS"
}

crate_for() {
    printf '%s' "$CRATE"
}

# ask "question" "default" -> answer in $ANSWER
ask() {
    printf '%s [%s]: ' "$1" "$2"
    IFS= read -r ANSWER || ANSWER=""
    [ -n "$ANSWER" ] || ANSWER=$2
}

# ask_yes "question" default(y/n) -> 0 = yes
ask_yes() {
    if [ "$2" = y ]; then _hint="Y/n"; else _hint="y/N"; fi
    printf '%s [%s]: ' "$1" "$_hint"
    IFS= read -r _ans || _ans=""
    case "$_ans" in
        "") [ "$2" = y ] ;;
        y|Y|yes|YES|Yes|д|Д|да|Да|ДА) return 0 ;;
        *) return 1 ;;
    esac
}

usage() {
    if [ "$RU" = 1 ]; then
        cat <<EOF
Установщик $PROJECT (github.com/$GITHUB_USER/$PROJECT)

Использование: $0 [опции]

Опции:
  --from-release    готовый архив из GitHub Releases (по умолчанию)
  --from-source     собрать из исходников (git clone + cargo build)
  --from-crates     cargo install с crates.io
  --prefix DIR      куда ставить (по умолчанию ~/.local/bin)
  --yes, -y         без вопросов: релиз, алиас $ALIAS создаётся, rc не трогаем
  --help, -h        эта справка

Без аргументов скрипт спросит способ установки, папку и алиас.
EOF
    else
        cat <<EOF
Installer for $PROJECT (github.com/$GITHUB_USER/$PROJECT)

Usage: $0 [options]

Options:
  --from-release    prebuilt archive from GitHub Releases (default)
  --from-source     build from source (git clone + cargo build)
  --from-crates     cargo install from crates.io
  --prefix DIR      install directory (default ~/.local/bin)
  --yes, -y         no questions: release, $ALIAS alias created, rc untouched
  --help, -h        this help

With no arguments the script asks for the method, directory, and alias.
EOF
    fi
}

# ---------------------------------------------------------------- arguments
while [ $# -gt 0 ]; do
    case "$1" in
        --from-release) MODE=release ;;
        --from-source)  MODE=source ;;
        --from-crates)  MODE=crates ;;
        --prefix)
            shift
            if [ $# -eq 0 ]; then err "--prefix needs a directory"; exit 2; fi
            PREFIX=$1; PREFIX_SET=1 ;;
        --prefix=*)     PREFIX=${1#--prefix=}; PREFIX_SET=1 ;;
        --yes|-y)       YES=1 ;;
        --help|-h)      usage; exit 0 ;;
        *)
            err "unknown argument: $1"; usage >&2; exit 2 ;;
    esac
    shift
done

INTERACTIVE=0
if [ "$YES" = 0 ] && [ -t 0 ]; then INTERACTIVE=1; fi

PROJECTS=" $PROJECT"

# ---------------------------------------------------------------- pick mode
if [ -z "$MODE" ]; then
    if [ "$INTERACTIVE" = 1 ]; then
        printf '%s%s%s\n' "$C_BOLD" \
            "$(msg 'Как устанавливать?' 'How should I install?')" "$C_OFF"
        msg '  1) из GitHub Releases (готовые бинарники, быстро)' \
            '  1) from GitHub Releases (prebuilt binaries, fast)'
        msg '  2) из исходников (git clone + cargo build --release)' \
            '  2) from source (git clone + cargo build --release)'
        msg '  3) cargo install с crates.io' \
            '  3) cargo install from crates.io'
        ask "$(msg 'Выбор' 'Choice')" '1'
        case "$ANSWER" in
            1) MODE=release ;;
            2) MODE=source ;;
            3) MODE=crates ;;
            *) warn "unknown choice, using releases"; MODE=release ;;
        esac
    else
        MODE=release
    fi
fi

# ---------------------------------------------------------------- pick prefix
if [ "$PREFIX_SET" = 0 ] && [ "$INTERACTIVE" = 1 ]; then
    ask "$(msg 'Куда ставить' 'Install directory')" "$PREFIX"
    PREFIX=$ANSWER
fi
case "$PREFIX" in
    "~")   PREFIX=$HOME ;;
    "~/"*) PREFIX="$HOME/${PREFIX#~/}" ;;
esac
mkdir -p "$PREFIX" || { err "cannot create $PREFIX"; exit 1; }

# ---------------------------------------------------------------- platform
OS=$(uname -s)
ARCH=$(uname -m)
TARGET=""
case "$OS/$ARCH" in
    Linux/x86_64|Linux/amd64)    TARGET="x86_64-unknown-linux-musl" ;;
    Linux/aarch64|Linux/arm64)   TARGET="aarch64-unknown-linux-musl" ;;
    Darwin/x86_64)               TARGET="x86_64-apple-darwin" ;;
    Darwin/arm64)                TARGET="aarch64-apple-darwin" ;;
esac

download() { # download URL DEST
    if command -v curl >/dev/null 2>&1; then
        curl -fL --progress-bar -o "$2" "$1"
    elif command -v wget >/dev/null 2>&1; then
        wget -O "$2" "$1"
    else
        err "need curl or wget"
        return 1
    fi
}

# ---------------------------------------------------------------- installers
install_release() { # project
    _proj=$1
    if [ -z "$TARGET" ]; then
        err "$_proj: no prebuilt archive for $OS/$ARCH, try --from-source"
        return 1
    fi
    if [ "$OS" != "Linux" ]; then
        err "$_proj: Linux only for now, no $OS archive"
        return 1
    fi

    _asset="$_proj-$TARGET.tar.gz"
    _bin_names="$_proj"

    _url="https://github.com/$GITHUB_USER/$_proj/releases/latest/download/$_asset"
    _tmp=$(mktemp -d) || return 1
    info "$_proj: $_asset"
    if ! download "$_url" "$_tmp/archive.tar.gz"; then
        err "$_proj: download failed: $_url"
        rm -rf "$_tmp"
        return 1
    fi
    mkdir -p "$_tmp/unpacked"
    if ! tar -xzf "$_tmp/archive.tar.gz" -C "$_tmp/unpacked"; then
        err "$_proj: cannot unpack archive"
        rm -rf "$_tmp"
        return 1
    fi
    _found=""
    for _name in $_bin_names; do
        _found=$(find "$_tmp/unpacked" -type f -name "$_name" | head -n 1)
        [ -n "$_found" ] && break
    done
    if [ -z "$_found" ]; then
        err "$_proj: binary not found in archive"
        rm -rf "$_tmp"
        return 1
    fi
    cp "$_found" "$PREFIX/$_proj" && chmod +x "$PREFIX/$_proj"
    _rc=$?
    rm -rf "$_tmp"
    return $_rc
}

install_source() { # project
    _proj=$1
    command -v git >/dev/null 2>&1 || { err "git not found"; return 1; }
    command -v cargo >/dev/null 2>&1 || { err "cargo not found (https://rustup.rs)"; return 1; }
    _tmp=$(mktemp -d) || return 1
    info "$_proj: git clone"
    if ! git clone --depth 1 "https://github.com/$GITHUB_USER/$_proj.git" "$_tmp/src"; then
        err "$_proj: clone failed"
        rm -rf "$_tmp"
        return 1
    fi
    # no_std: nightly + build-std, same as build-small.sh.
    _host=$(rustc -vV 2>/dev/null | sed -n 's/^host: //p')
    [ -n "$_host" ] || _host="x86_64-unknown-linux-gnu"
    info "$_proj: cargo +nightly build (build-std, $_host)"
    ( cd "$_tmp/src" && \
      RUSTFLAGS="-Zunstable-options -Cpanic=immediate-abort -Copt-level=z -Cstrip=symbols -Zlocation-detail=none -Zfmt-debug=none" \
      cargo +nightly build --release --target "$_host" \
          -Z build-std=core,alloc,panic_abort )
    _built="$_tmp/src/target/$_host/release/$_proj"
    if [ ! -f "$_built" ]; then
        err "$_proj: build failed or binary missing"
        rm -rf "$_tmp"
        return 1
    fi
    cp "$_built" "$PREFIX/$_proj" && chmod +x "$PREFIX/$_proj"
    _rc=$?
    rm -rf "$_tmp"
    return $_rc
}

install_crates() { # project
    _proj=$1
    command -v cargo >/dev/null 2>&1 || { err "cargo not found (https://rustup.rs)"; return 1; }
    _crate=$(crate_for "$_proj")
    _tmp=$(mktemp -d) || return 1
    info "$_proj: cargo install $_crate"
    if ! cargo install --root "$_tmp/root" "$_crate"; then
        err "$_proj: cargo install failed"
        rm -rf "$_tmp"
        return 1
    fi
    if [ ! -f "$_tmp/root/bin/$_proj" ]; then
        err "$_proj: binary not produced by cargo install"
        rm -rf "$_tmp"
        return 1
    fi
    cp "$_tmp/root/bin/$_proj" "$PREFIX/$_proj" && chmod +x "$PREFIX/$_proj"
    _rc=$?
    rm -rf "$_tmp"
    return $_rc
}

verify() { # project -> prints first line of --version/--help, best effort
    _bin="$PREFIX/$1"
    [ -x "$_bin" ] || return 1
    _out=""
    for _flag in --version -v --help -h; do
        if command -v timeout >/dev/null 2>&1; then
            _raw=$(timeout 3 "$_bin" "$_flag" </dev/null 2>&1)
        else
            _raw=$("$_bin" "$_flag" </dev/null 2>&1)
        fi
        if [ $? -eq 0 ] && [ -n "$_raw" ]; then
            _out=$(printf '%s\n' "$_raw" | head -n 1)
            break
        fi
    done
    if [ -n "$_out" ]; then
        ok "$1 -> $_bin ($_out)"
    else
        ok "$1 -> $_bin"
    fi
}

# ---------------------------------------------------------------- run installs
msgf 'Ставлю в %s, способ: %s' 'Installing into %s, method: %s' "$PREFIX" "$MODE"

INSTALLED=""
FAILED=""
for _proj in $PROJECTS; do
    case "$MODE" in
        release) install_release "$_proj" ;;
        source)  install_source "$_proj" ;;
        crates)  install_crates "$_proj" ;;
    esac
    if [ $? -eq 0 ]; then
        verify "$_proj"
        INSTALLED="$INSTALLED $_proj"
    else
        FAILED="$FAILED $_proj"
    fi
done

# ---------------------------------------------------------------- aliases
make_alias() { # project
    _alias=$(alias_for "$1")
    _link="$PREFIX/$_alias"
    if [ -e "$_link" ] && [ ! -L "$_link" ]; then
        warn "$_alias: $_link exists and is not a symlink, skipping"
        return 1
    fi
    _existing=$(command -v "$_alias" 2>/dev/null || true)
    if [ -n "$_existing" ] && [ "$_existing" != "$_link" ]; then
        warn "$_alias: already found at $_existing, the new alias will shadow it if $PREFIX comes first in PATH"
    fi
    ln -sf "$1" "$_link" && ok "$_alias -> $1"
}

if [ -n "$INSTALLED" ]; then
    if [ "$YES" = 1 ]; then
        make_alias "$PROJECT"
    elif [ "$INTERACTIVE" = 1 ]; then
        if ask_yes "$(msgf 'Создать короткий алиас %s -> %s?' 'Create the short alias %s -> %s?' "$ALIAS" "$PROJECT")" y; then
            make_alias "$PROJECT"
        fi
    fi
fi

# ---------------------------------------------------------------- PATH
case ":$PATH:" in
    *":$PREFIX:"*)
        ;;
    *)
        printf '\n'
        msgf '%s нет в PATH. Добавь в конфиг шелла:' \
             '%s is not in PATH. Add this to your shell config:' "$PREFIX"
        case "${SHELL:-}" in
            *fish)
                printf '  fish_add_path %s\n' "$PREFIX"
                _rc="$HOME/.config/fish/config.fish"
                _line="fish_add_path $PREFIX"
                ;;
            *zsh)
                printf '  export PATH="%s:$PATH"\n' "$PREFIX"
                _rc="$HOME/.zshrc"
                _line="export PATH=\"$PREFIX:\$PATH\""
                ;;
            *bash)
                printf '  export PATH="%s:$PATH"\n' "$PREFIX"
                _rc="$HOME/.bashrc"
                _line="export PATH=\"$PREFIX:\$PATH\""
                ;;
            *)
                printf '  export PATH="%s:$PATH"\n' "$PREFIX"
                _rc="$HOME/.profile"
                _line="export PATH=\"$PREFIX:\$PATH\""
                ;;
        esac
        if [ "$INTERACTIVE" = 1 ]; then
            if ask_yes "$(msgf 'Дописать эту строку в %s?' 'Append this line to %s?' "$_rc")" n; then
                if [ -f "$_rc" ] && grep -Fq "$PREFIX" "$_rc"; then
                    msgf 'В %s уже есть упоминание %s, не трогаю.' \
                         '%s already mentions %s, leaving it alone.' "$_rc" "$PREFIX"
                else
                    mkdir -p "$(dirname "$_rc")"
                    printf '\n# omni-pipes\n%s\n' "$_line" >> "$_rc"
                    ok "$(msgf 'Дописал в %s, перезапусти шелл.' \
                               'Appended to %s, restart your shell.' "$_rc")"
                fi
            fi
        fi
        ;;
esac

# ---------------------------------------------------------------- summary
printf '\n'
if [ -n "$INSTALLED" ]; then
    msgf 'Готово:%s' 'Done:%s' "$INSTALLED"
fi
if [ -n "$FAILED" ]; then
    err "$(msgf 'Не получилось:%s' 'Failed:%s' "$FAILED")"
    exit 1
fi
exit 0
