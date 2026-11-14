#!/bin/sh
# Compares the Rust port with the C++ library on a converted game's own files.
#
#   Rust/parity.sh <C++ build folder> <converted game folder> [more game folders...]
#
# The C++ build folder is where CMake built Converter (it has Tests/NoolithParityDump); the
# game folders are the converter's output (they hold configs/ or config/). Every .ltx file is
# loaded as an ini by both and the results compared byte for byte.
set -u
if [ $# -lt 2 ]; then
    echo "usage: $0 <C++ build folder> <converted game folder>..." >&2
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
    find "$game" -type f -iname '*.ltx' | sort > "$tmp/list"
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
[ "$bad" -eq 0 ]
