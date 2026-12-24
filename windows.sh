#!/bin/sh
# Builds the Windows program on Linux and puts it in dist/, with the licenses of the libraries in it.
# Needs the MinGW-w64 compiler: `pacman -S mingw-w64-gcc` or `apt install gcc-mingw-w64-x86-64`.
set -eu
cd "$(dirname "$0")"
target=x86_64-pc-windows-gnu
tool=x86_64-w64-mingw32

command -v $tool-gcc >/dev/null || { echo "windows.sh: $tool-gcc not found" >&2; exit 1; }
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=$tool-gcc

# Keeps the name of your home folder out of the program.
export RUSTFLAGS="--remap-path-prefix=$PWD=audio-switcher --remap-path-prefix=$HOME=~"

cargo build --release --locked --target $target "$@"
mkdir -p dist
cp target/$target/release/audio-switcher.exe dist/

cargo tree --locked --target $target -e normal,no-proc-macro --prefix none --format "{p}" | cut -d" " -f1,2 | sort -u |
    while read -r name version; do
        [ "$name" = audio-switcher ] && continue
        for file in "${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/"$name-${version#v}"/[Ll][Ii][Cc][Ee][Nn][Ss][Ee]-[Mm][Ii][Tt]; do
            [ -f "$file" ] || { echo "windows.sh: no license found for $name" >&2; exit 1; }
            printf '\n==== %s %s ====\n\n' "$name" "$version"
            cat "$file"
            break
        done
    done > dist/libraries.txt
{ cat LICENSE; printf '\n\nThe program also contains these libraries.\n'; cat dist/libraries.txt; } > dist/LICENSES.txt
rm dist/libraries.txt
ls -l dist
