# Third-party code

## OpenXRay

Parts of `NoolithData` are ported from [OpenXRay](https://github.com/OpenXRay/xray-16):

| Noolith file | OpenXRay source |
|---|---|
| `src/Archive.cpp` | `src/xrCore/LocatorAPI.cpp` (archive chunks, file table layout) |
| `src/LzHuf.cpp` | `src/xrCore/LzHuf.cpp` (based on LZHUF.C by Haruyasu Yoshizaki) |
| `src/TrivialEncryptor.cpp` | `src/xrCore/Crypto/trivial_encryptor.cpp`, `src/xrCore/Math/Random32.hpp` |

OpenXRay is a fan-created modification of the X-Ray Engine by GSC Game World. Modifications and new code by the OpenXRay team and contributors are released under the MIT License:

```
Copyright © 2014-2025 OpenXRay and contributors

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and
associated documentation files (the "Software"), to deal in the Software without restriction,
including without limitation the rights to use, copy, modify, merge, publish, distribute,
sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or
substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND
NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM,
DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT
OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

Use of X-Ray-derived code follows GSC Game World's [EULA](https://www.gsc-game.com/eula/) and [Fan Content Guidelines](https://www.gsc-game.com/guidelines/): non-commercial only.

## LZO1X

`src/Lzo1x.cpp` is an independent implementation of the LZO1X stream format. It contains no code from the LZO library.

## bc7enc_rdo (rgbcx, bc7enc, bc7decomp)

`NoolithData/third_party/bc7enc_rdo/` holds `rgbcx.*`, `rgbcx_table4*.h`, `bc7enc.*` and `bc7decomp.*` from
[bc7enc_rdo](https://github.com/richgel999/bc7enc_rdo) (commit b9438627), by Richard Geldreich, Jr., used by
`src/TextureEnhance.cpp` to decode and re-encode BC1-BC5 and BC7 textures. Available under the MIT License or
public domain (Unlicense), at your choice; see `NoolithData/third_party/bc7enc_rdo/LICENSE`. Only these files
are included (not `bc7e.ispc`, which is Apache 2.0, or LodePNG).

## stb_vorbis

`NoolithData/third_party/stb/stb_vorbis.c` is [stb_vorbis](https://github.com/nothings/stb) (commit d14d46f6) by Sean
Barrett, used by `src/Sound.cpp` to decode the games' Ogg Vorbis sounds. Available under the MIT License or public
domain (Unlicense), at your choice; the licence text is at the end of the file.
