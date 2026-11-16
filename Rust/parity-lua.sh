#!/bin/sh
# Compares the Rust script engine with the C++ one (real luabind) on the Lua reports in
# noolith-script/tests: each <name>.lua is run by both and the reports compared.
#
#   Rust/parity-lua.sh <C++ harness> <converted game folder> <level> [--record]
#
# The harness is the C++ NoolithScriptHarness (Converter/ScriptHarness); the game and level are
# what it starts on. A report named game_* is about that game a second into a new game (the
# actor's object and thirty frames), run by this harness and by the Rust one
# (noolith-script-harness); one named newgame_* is about the new game the engine makes: that one
# the harness runs as soon as its new game is made (--new-game-lua). Both engines have the same
# seed for the scripts' random numbers.
# The others use no game data. NOOLITH_LUAJIT_LIB_DIR must be set for the Rust build. With
# --record the C++ reports of the last kind are written as <name>.expected, which `cargo test`
# then holds the Rust engine to.
set -u
if [ $# -lt 3 ]; then
    echo "usage: $0 <C++ harness> <converted game folder> <level> [--record]" >&2
    exit 2
fi
here=$(cd "$(dirname "$0")" && pwd)
harness=$1
game=$2
level=$3
record=${4:-}
(cd "$here" && cargo build --release -q -p noolith-script) || exit 2
rust="$here/target/release/noolith-lua-run"
rust_harness="$here/target/release/noolith-script-harness"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
bad=0
for file in "$here"/noolith-script/tests/*.lua; do
    name=$(basename "$file" .lua)
    # A report named game_* or newgame_* is about the game it is run on: the Rust engine is
    # started on the game too, and its report is not one `cargo test` can hold the engine to.
    case "$name" in
        newgame_*)
            NOOLITH_LUA_REPORT="$tmp/cpp" "$harness" "$game" "$level" 0 --quiet --assume-sounds --seed 12345 --new-game-lua "$(cat "$file")" > "$tmp/cpp.log" 2>&1
            NOOLITH_LUA_REPORT="$tmp/rust" "$rust" "$file" "$game" "$level" 12345 > "$tmp/rust.log" 2>&1 ;;
        game_*)
            NOOLITH_LUA_REPORT="$tmp/cpp" "$harness" "$game" "$level" 1 --quiet --assume-sounds --seed 12345 --lua "$(cat "$file")" > "$tmp/cpp.log" 2>&1
            NOOLITH_LUA_REPORT="$tmp/rust" "$rust_harness" "$game" "$level" 1 --quiet --assume-sounds --seed 12345 --lua "$(cat "$file")" > "$tmp/rust.log" 2>&1 ;;
        *)
            NOOLITH_LUA_REPORT="$tmp/cpp" "$harness" "$game" "$level" 1 --quiet --assume-sounds --lua "$(cat "$file")" > "$tmp/cpp.log" 2>&1
            NOOLITH_LUA_REPORT="$tmp/rust" "$rust" "$file" > "$tmp/rust.log" 2>&1 ;;
    esac
    if [ ! -f "$tmp/cpp" ]; then
        echo "$name: the C++ engine made no report"
        grep -A3 "error:" "$tmp/cpp.log" | head -5
        bad=$((bad + 1))
    elif [ ! -f "$tmp/rust" ]; then
        echo "$name: the Rust engine made no report"
        head -5 "$tmp/rust.log"
        bad=$((bad + 1))
    elif cmp -s "$tmp/cpp" "$tmp/rust"; then
        echo "$name: the same ($(wc -l < "$tmp/cpp") lines)"
    else
        echo "$name: differs"
        diff "$tmp/cpp" "$tmp/rust" | head -10
        bad=$((bad + 1))
    fi
    case "$name" in
        game_* | newgame_*) ;;
        *) [ "$record" = "--record" ] && [ -f "$tmp/cpp" ] && cp "$tmp/cpp" "$here/noolith-script/tests/$name.expected" ;;
    esac
    rm -f "$tmp/cpp" "$tmp/rust"
done
[ "$bad" -eq 0 ]
