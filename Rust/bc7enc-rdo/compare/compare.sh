#!/bin/sh
# Compares the Rust port with bc7enc_rdo itself.
#
#   compare/compare.sh <folder with bc7enc_rdo's sources> [blocks] [seeds]
#
# Builds compare/dump.cpp against the C++ library (bc7decomp.cpp, bc7enc.cpp, rgbcx.cpp) and
# examples/dump.rs against the port, runs every dump of both for each seed, and compares what
# they print byte for byte.
set -u
if [ $# -lt 1 ]; then
    echo "usage: $0 <folder with bc7enc_rdo's sources> [blocks] [seeds]" >&2
    exit 2
fi
here=$(cd "$(dirname "$0")/.." && pwd)
source=$1
blocks=${2:-200000}
seeds=${3:-3}
tmp=${TMPDIR:-/tmp}
# (No contraction of a multiply and an add into one instruction: Rust never does it.)
${CXX:-c++} -O2 -ffp-contract=off -I "$source" "$here/compare/dump.cpp" "$source/bc7decomp.cpp" "$source/bc7enc.cpp" "$source/rgbcx.cpp" -o "$tmp/bc7enc-rdo-dump-cpp" || exit 2
(cd "$here" && cargo build --release -q --example dump) || exit 2
rust=$(cd "$here" && cargo metadata --format-version 1 --no-deps 2>/dev/null | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/examples/dump
bad=0
for what in bc7decomp unpack bc1 bc345 bc7enc bc7block; do
    seed=1
    while [ "$seed" -le "$seeds" ]; do
        "$tmp/bc7enc-rdo-dump-cpp" "$what" "$seed" "$blocks" > "$tmp/bc7enc-rdo-compare.cpp.txt"
        "$rust" "$what" "$seed" "$blocks" > "$tmp/bc7enc-rdo-compare.rust.txt"
        if cmp -s "$tmp/bc7enc-rdo-compare.cpp.txt" "$tmp/bc7enc-rdo-compare.rust.txt"; then
            echo "$what, seed $seed: the same ($(tail -1 "$tmp/bc7enc-rdo-compare.rust.txt"))"
        else
            echo "$what, seed $seed: DIFFERENT"
            bad=$((bad + 1))
        fi
        seed=$((seed + 1))
    done
done
[ "$bad" -eq 0 ]
