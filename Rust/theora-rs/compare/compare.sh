#!/bin/sh
# Compares the Rust port with libtheora, the C library.
#
#   compare/compare.sh <folder with libtheora's sources> <folder with libogg's sources> [seeds] <video>...
#
# The folders are checkouts of https://github.com/xiph/theora (the port is of its version
# 1.1.1) and https://github.com/xiph/ogg. Builds compare/dump.c against the decoder's source
# files (the plain C, without the assembly), and for each video (an Ogg file with a Theora
# stream) runs both sides at each of the eight post-processing levels, and then with the
# video's packets damaged in [seeds] different ways (20 when not given) at two levels.
# Both print what they make of the headers and a hash of each plane of each picture; the two
# printouts have to be the same byte for byte.
theora=$1
ogg=$2
if [ ! -f "$theora/lib/decode.c" ] || [ ! -f "$ogg/src/framing.c" ]; then
    echo "usage: compare/compare.sh <folder with libtheora's sources> <folder with libogg's sources> [seeds] <video>..." >&2
    exit 2
fi
shift 2
seeds=20
case "$1" in
    ''|*[!0-9]*) ;;
    *) seeds=$1; shift ;;
esac
here=$(cd "$(dirname "$0")/.." && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# ogg/config_types.h is what libogg's configure step writes.
mkdir -p "$work/include/ogg"
cat > "$work/include/ogg/config_types.h" <<'TYPES'
#ifndef __CONFIG_TYPES_H__
#define __CONFIG_TYPES_H__
#include <stdint.h>
typedef int16_t ogg_int16_t;
typedef uint16_t ogg_uint16_t;
typedef int32_t ogg_int32_t;
typedef uint32_t ogg_uint32_t;
typedef int64_t ogg_int64_t;
typedef uint64_t ogg_uint64_t;
#endif
TYPES
lib=$theora/lib
cc -O2 -w -I"$work/include" -I"$ogg/include" -I"$theora/include" -I"$lib" -o "$work/dump" "$here/compare/dump.c" \
    "$lib/bitpack.c" "$lib/decinfo.c" "$lib/decode.c" "$lib/dequant.c" "$lib/fragment.c" "$lib/huffdec.c" "$lib/idct.c" \
    "$lib/info.c" "$lib/internal.c" "$lib/quant.c" "$lib/state.c" "$ogg/src/framing.c" "$ogg/src/bitwise.c" -lm || exit 2
(cd "$here" && cargo build --release -q --example theora-dump) || exit 2
rust=$(cd "$here" && cargo metadata --format-version 1 --no-deps 2>/dev/null | sed 's/.*"target_directory":"\([^"]*\)".*/\1/')/release/examples/theora-dump

failed=0
for video in "$@"; do
    runs=0
    differ=0
    one() {
        "$work/dump" "$video" "$1" "$2" > "$work/c.txt" 2>/dev/null
        cstatus=$?
        "$rust" "$video" "$1" "$2" > "$work/rust.txt" 2>/dev/null
        runs=$((runs + 1))
        if [ "$cstatus" -ne 0 ]; then
            echo "$video level $1 seed $2: the C library stopped with status $cstatus"
        fi
        if ! cmp -s "$work/c.txt" "$work/rust.txt"; then
            differ=$((differ + 1))
            [ "$differ" -le 3 ] && echo "$video level $1 seed $2 differs: $(cmp "$work/c.txt" "$work/rust.txt" 2>&1 | head -1)"
        fi
    }
    for level in 0 1 2 3 4 5 6 7; do
        one "$level" 0
    done
    frames=$(grep -c '^frame' "$work/rust.txt")
    seed=1
    while [ "$seed" -le "$seeds" ]; do
        one 0 "$seed"
        one 7 "$seed"
        seed=$((seed + 1))
    done
    echo "$(basename "$video"): $frames frames, $runs runs, $differ differ"
    [ "$differ" -ne 0 ] && failed=1
done
exit $failed
