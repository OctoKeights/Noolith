#!/bin/sh
# Compares the Rust port with the C++ library on a game's own files.
#
#   Rust/parity.sh <C++ build folder> <game folder> [more game folders...]
#
# The C++ build folder is where CMake built Converter (it has Tests/NoolithParityDump). A game
# folder is a game's install (its archives) or the converter's output for it. Both programs
# print what they make of each file, and the two are compared byte for byte:
#
#   ini       every .ltx file loaded as a config
#   text      every .ltx, .xml and .script file through the encodings and the minimal ltx reader
#   json      every .json file through the JSON reader
#   console   every user.ltx as the console's commands
#   save      every saved game (*.scop, *.sav) read and written again
#   scheduler the object scheduler over a made-up level, 50 times (needs no files)
#   archives  every archive (*.db*, *.xdb*): its table, and each of its files unpacked
#   vfs       a folder that is a game's install mounted as a virtual file system: mount order,
#             every resolved file and what reading it gives, the source fingerprint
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
bad=0

# compare <dump> <label>: runs both programs' <dump> over every file listed in $tmp/list.
compare() {
    files=0
    differ=0
    while IFS= read -r file; do
        files=$((files + 1))
        "$cpp" "$1" "$file" > "$tmp/cpp" 2>/dev/null
        "$rust" "$1" "$file" > "$tmp/rust" 2>/dev/null
        if ! cmp -s "$tmp/cpp" "$tmp/rust"; then
            differ=$((differ + 1))
            [ "$differ" -le 5 ] && echo "  differs: $file"
        fi
    done < "$tmp/list"
    [ "$files" -gt 0 ] && echo "$1  $2: $files files, $differ differ"
    total=$((total + files))
    bad=$((bad + differ))
}

total=0
for game in "$@"; do
    find -L "$game" -type f -iname '*.ltx' | sort > "$tmp/list"
    compare ini "$game"
done
echo "ini: $total files"
total=0
for game in "$@"; do
    find -L "$game" -type f \( -iname '*.ltx' -o -iname '*.xml' -o -iname '*.script' \) | sort > "$tmp/list"
    compare text "$game"
done
echo "text: $total files"
total=0
for game in "$@"; do
    find -L "$game" -type f -iname '*.json' | sort > "$tmp/list"
    compare json "$game"
done
echo "json: $total files"
total=0
for game in "$@"; do
    find -L "$game" -type f -iname 'user.ltx' | sort > "$tmp/list"
    compare console "$game"
done
echo "console: $total files"
total=0
for game in "$@"; do
    find -L "$game" -type f \( -iname '*.scop' -o -iname '*.sav' \) | sort > "$tmp/list"
    compare save "$game"
done
echo "save: $total files"
differ=0
seed=1
while [ "$seed" -le 50 ]; do
    "$cpp" scheduler "$seed" > "$tmp/cpp" 2>/dev/null
    "$rust" scheduler "$seed" > "$tmp/rust" 2>/dev/null
    cmp -s "$tmp/cpp" "$tmp/rust" || differ=$((differ + 1))
    seed=$((seed + 1))
done
echo "scheduler: 50 runs, $differ differ"
bad=$((bad + differ))
total=0
for game in "$@"; do
    find -L "$game" -type f \( -iname '*.db' -o -iname '*.db?' -o -iname '*.db??' -o -iname '*.xdb' -o -iname '*.xdb?' -o -iname '*.xdb??' \) ! -iname 'thumbs.db' | sort > "$tmp/list"
    compare archive "$game"
done
echo "archives: $total archives"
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
