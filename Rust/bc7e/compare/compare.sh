#!/bin/sh
# Compares the Rust port with bc7e.ispc itself.
#
#   compare/compare.sh <folder with bc7e.ispc> [blocks] [seeds]
#
# Needs the ISPC compiler (https://github.com/ispc/ispc/releases): `ispc` on the path, or its
# path in $ISPC. Builds bc7e.ispc the strict way (for SSE2, without fast-math: no fused
# multiply-add, no reordered arithmetic), which gives the same blocks on every machine;
# builds compare/dump.cpp against it and examples/dump.rs against the port; runs both dumps
# of both for each seed and compares what they print byte for byte.
#
# (A build of bc7e.ispc with --opt=fast-math, or for AVX2 without --opt=disable-fma, packs
# some blocks differently from this one, and so from the port.)
set -u
if [ $# -lt 1 ]; then
    echo "usage: $0 <folder with bc7e.ispc> [blocks] [seeds]" >&2
    exit 2
fi
here=$(cd "$(dirname "$0")/.." && pwd)
source=$1
blocks=${2:-20000}
seeds=${3:-3}
tmp=${TMPDIR:-/tmp}/bc7e-compare
mkdir -p "$tmp" || exit 2
"${ISPC:-ispc}" -O2 --pic --target=sse2-i32x4 --opt=disable-assertions "$source/bc7e.ispc" -o "$tmp/bc7e.o" -h "$tmp/bc7e_ispc.h" 2> "$tmp/ispc.log" || { cat "$tmp/ispc.log" >&2; exit 2; }
${CXX:-c++} -O2 -I "$tmp" "$here/compare/dump.cpp" "$tmp/bc7e.o" -o "$tmp/dump-ispc" || exit 2
(cd "$here" && cargo build --release -q --example dump) || exit 2
rust=$(cd "$here" && cargo metadata --format-version 1 --no-deps 2>/dev/null | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/examples/dump
bad=0
for what in presets settings; do
    seed=1
    while [ "$seed" -le "$seeds" ]; do
        "$tmp/dump-ispc" "$what" "$seed" "$blocks" > "$tmp/ispc.txt"
        "$rust" "$what" "$seed" "$blocks" > "$tmp/rust.txt"
        if cmp -s "$tmp/ispc.txt" "$tmp/rust.txt"; then
            echo "$what, seed $seed: the same ($(tail -1 "$tmp/rust.txt"))"
        else
            echo "$what, seed $seed: DIFFERENT"
            bad=$((bad + 1))
        fi
        seed=$((seed + 1))
    done
done
[ "$bad" -eq 0 ]
