# Test videos

The test videos of [theora_nrp](https://github.com/OctoKeights/theora_nrp) (its `tests/data`,
where `make.sh` makes them again), kept here for Noolith's own checks of its videos:
`parity.sh`'s `video` compares the C++ and the Rust on them, and `noolith-ffi`'s tests play
them through the C interface. Every pixel format, sizes from 20 by 18 to 2560 by 1600, and
streams no game has: a dropped first frame, no key frame, setup headers to refuse.
