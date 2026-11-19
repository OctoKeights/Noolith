# libtheora and libogg

The Theora video decoder and the Ogg container library from the Xiph.Org Foundation, used by
`Converter/NoolithData/src/Video.cpp` to play the games' `.ogm` videos (the main menu's
backgrounds, the credits).

- `include/`: the public headers (libtheora 1.1, libogg 1.3); `ogg/config_types.h`, which libogg's
  configure step writes on other platforms, is written by hand from `<stdint.h>`.
- `lib/Win64/`: static libraries for Windows x64, built with the dynamic C runtime (`/MD`) as
  Unreal is; taken from OpenXRay's `sdk/libraries/x64`.

On other platforms the CMake build links the system's libtheoradec and libogg when they are
there; without them videos don't play and everything else works.

## License

Both libraries are under the BSD-style license of the Xiph.Org Foundation:

Copyright (c) 2002-2009 Xiph.org Foundation (libtheora), 2002 Xiph.org Foundation (libogg)

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:

- Redistributions of source code must retain the above copyright notice, this list of conditions
  and the following disclaimer.
- Redistributions in binary form must reproduce the above copyright notice, this list of
  conditions and the following disclaimer in the documentation and/or other materials provided
  with the distribution.
- Neither the name of the Xiph.org Foundation nor the names of its contributors may be used to
  endorse or promote products derived from this software without specific prior written
  permission.

THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE FOUNDATION OR CONTRIBUTORS
BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
(INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR
PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF
THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
