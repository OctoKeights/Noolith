#!/bin/sh
# Compares the Rust port with the C++ library on a converted game's own files.
#
#   Rust/parity.sh <C++ build folder> <game folder> [more game folders...]
#
# The C++ build folder is where CMake built Converter (it has Tests/NoolithParityDump). A game
# folder is a game's install (its archives) or the converter's output for it (its configs/ or
# config/). Every .ltx file is loaded as an ini by both, and every archive (*.db*, *.xdb*) has
# its table read and each of its files unpacked by both, and a folder that is a game's install
# is mounted as a virtual file system by both (mount order, every resolved file and what
# reading it gives, the source fingerprint). The results are compared byte for byte.
set -u
if [ $# -lt 2 ]; then
    echo "usage: $0 <C++ build folder> <game folder>..." >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
cpp="$1/Tests/NoolithParityDump"
shift
[ -x "$cpp" ] || { echo "no $cpp: build Converter with CMake first" >&2; exit 2; }
(cd "$here" && cargo build --release -q -p noolith-parity) || exit 2
rust="$here/target/release/noolith-parity"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
total=0
bad=0
for game in "$@"; do
    files=0
    differ=0
    find -L "$game" -type f -iname '*.ltx' | sort > "$tmp/list"
    while IFS= read -r file; do
        files=$((files + 1))
        "$cpp" ini "$file" > "$tmp/cpp" 2>/dev/null
        "$rust" ini "$file" > "$tmp/rust" 2>/dev/null
        if ! cmp -s "$tmp/cpp" "$tmp/rust"; then
            differ=$((differ + 1))
            [ "$differ" -le 5 ] && echo "  differs: $file"
        fi
    done < "$tmp/list"
    echo "ini  $game: $files files, $differ differ"
    total=$((total + files))
    bad=$((bad + differ))
done
echo "ini: $total files, $bad differ"
archives=0
for game in "$@"; do
    files=0
    differ=0
    find -L "$game" -type f \( -iname '*.db' -o -iname '*.db?' -o -iname '*.db??' -o -iname '*.xdb' -o -iname '*.xdb?' -o -iname '*.xdb??' \) ! -iname 'thumbs.db' | sort > "$tmp/list"
    while IFS= read -r file; do
        files=$((files + 1))
        "$cpp" archive "$file" > "$tmp/cpp" 2>/dev/null
        "$rust" archive "$file" > "$tmp/rust" 2>/dev/null
        if ! cmp -s "$tmp/cpp" "$tmp/rust"; then
            differ=$((differ + 1))
            [ "$differ" -le 5 ] && echo "  differs: $file"
        fi
    done < "$tmp/list"
    [ "$files" -gt 0 ] && echo "archives  $game: $files archives, $differ differ"
    archives=$((archives + files))
    bad=$((bad + differ))
done
echo "archives: $archives archives"
installs=0
for game in "$@"; do
    "$cpp" vfs "$game" > "$tmp/cpp" 2>/dev/null
    "$rust" vfs "$game" > "$tmp/rust" 2>/dev/null
    [ "$(head -1 "$tmp/cpp")" = "not an install" ] && [ "$(head -1 "$tmp/rust")" = "not an install" ] && continue
    installs=$((installs + 1))
    if cmp -s "$tmp/cpp" "$tmp/rust"; then
        echo "vfs  $game: $(sed -n 1p "$tmp/rust"), $(grep -c "" "$tmp/rust") lines, the same"
    else
        echo "vfs  $game: differs"
        bad=$((bad + 1))
    fi
done
echo "vfs: $installs installs"
[ "$bad" -eq 0 ]
