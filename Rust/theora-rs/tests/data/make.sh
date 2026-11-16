#!/bin/sh
# Makes the test videos of this folder again: test patterns encoded with ffmpeg's libtheora,
# and the five that examples/craft.rs makes out of one of them.
#
#   tests/data/make.sh
#
# Needs ffmpeg built with libtheora. The golden values in tests/golden.rs are for the files as
# they are in the repository: another version of the encoder writes other files, and the
# values then have to be taken again (see that file).
cd "$(dirname "$0")" || exit 2
enc() {
    out=$1
    shift
    # (+bitexact: the same file every time, without the muxer's random stream number.)
    ffmpeg -hide_banner -loglevel error -y "$@" -fflags +bitexact -flags:v +bitexact "$out" || exit 2
}
# 4:2:0, a size that is not whole blocks, key frames now and then.
enc p420.ogv -f lavfi -i "testsrc2=size=178x100:rate=25" -t 1.6 -c:v libtheora -q:v 5 -pix_fmt yuv420p -g 12
# 4:2:2 and 4:4:4.
enc p422.ogv -f lavfi -i "mandelbrot=size=120x88:rate=15" -t 1.4 -c:v libtheora -q:v 3 -pix_fmt yuv422p -g 8
enc p444.ogv -f lavfi -i "testsrc2=size=96x70:rate=30,rotate=t" -t 1 -c:v libtheora -q:v 8 -pix_fmt yuv444p -g 250
# Things moving every way, at the lowest quality (the filters at their strongest).
enc moving.ogv -f lavfi -i "life=size=80x60:rate=20:mold=10:seed=7:life_color=#00ff00:death_color=#aa0000,scale=168:124" -t 1.5 -c:v libtheora -q:v 0 -pix_fmt yuv420p -g 64
# A bit rate to keep to.
enc bitrate.ogv -f lavfi -i "testsrc2=size=160x120:rate=30,rotate=t/3" -t 1 -c:v libtheora -b:v 60k -pix_fmt yuv420p -g 20
# A picture smaller than two blocks; and one in which next to nothing happens, large enough
# for the longest runs of super blocks there are.
enc tiny.ogv -f lavfi -i "testsrc2=size=20x18:rate=10" -t 1 -c:v libtheora -q:v 10 -pix_fmt yuv420p
enc still.ogv -f lavfi -i "color=c=gray:size=2560x1600:rate=5[bg];testsrc2=size=32x32:rate=5[fg];[bg][fg]overlay=x=16:y=16" -t 0.8 -c:v libtheora -q:v 0 -pix_fmt yuv420p
# The source of the made-up ones.
enc /tmp/theora-rs-vga.ogv -f lavfi -i "testsrc2=size=640x480:rate=10" -t 0.5 -c:v libtheora -q:v 1 -pix_fmt yuv420p -g 3
(cd ../.. && cargo run --release -q --example theora-craft -- /tmp/theora-rs-vga.ogv tests/data/crafted.ogv tests/data/dropped.ogv tests/data/nokey.ogv tests/data/toolong.ogv tests/data/nomatrix.ogv) || exit 2
rm -f /tmp/theora-rs-vga.ogv
ls -l ./*.ogv
