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
