# LuaJIT

OpenXRay's fork of LuaJIT 2.1 (https://github.com/OpenXRay/LuaJIT), commit
`5a5cd82e435a7b08d61b4e0af887493d24d9eca1`, the one xray-16's `Externals/LuaJIT` points to.
MIT licence (`COPYRIGHT`).

The fork adds `lj_allow_escape_sequences`, which X-Ray uses to read strings the way the original
scripts were written for (an unknown escape such as `\s` is kept as the letter).

On Windows x64, `src/ljamalg.c` is compiled with the interpreter from `lib/Win64/lj_vm.lib`:
by the game's build script (`Rust/noolith-bevy/build.rs`), by the C++ script harness
(`Converter/ScriptHarness`) and, before it was removed, by Unreal's NoolithScript module.

## Generated files

These come from LuaJIT's own build tools (`minilua`, `buildvm`), exactly as `msvcbuild.bat` makes
them for Windows x64 (GC64, JIT and FFI on, no other options, the same as xray-16):

- `lib/Win64/lj_vm.lib`: `buildvm -m peobj -o lj_vm.obj`, made into a library;
- `src/lj_bcdef.h`, `lj_ffdef.h`, `lj_libdef.h`, `lj_recdef.h`, `lj_folddef.h`, `src/jit/vmdef.lua`.

To make them again (on Linux or WSL, from a checkout of the fork):

```
cd src
cc -O2 host/minilua.c -lm -o minilua
./minilua ../dynasm/dynasm.lua -LN -D WIN -D JIT -D FFI -D P64 -o host/buildvm_arch.h vm_x64.dasc
cc -O2 -DLUAJIT_TARGET=LUAJIT_ARCH_X64 -DLUAJIT_OS=LUAJIT_OS_WINDOWS -I. -I../dynasm host/buildvm*.c -o buildvm
LIBS="lib_base.c lib_math.c lib_bit.c lib_string.c lib_table.c lib_io.c lib_os.c lib_package.c lib_debug.c lib_jit.c lib_ffi.c"
./buildvm -m peobj -o lj_vm.obj
./buildvm -m bcdef -o lj_bcdef.h $LIBS
./buildvm -m ffdef -o lj_ffdef.h $LIBS
./buildvm -m libdef -o lj_libdef.h $LIBS
./buildvm -m recdef -o lj_recdef.h $LIBS
./buildvm -m vmdef -o jit/vmdef.lua $LIBS
./buildvm -m folddef -o lj_folddef.h lj_opt_fold.c
llvm-lib /out:lj_vm.lib lj_vm.obj
```

On Windows, `msvcbuild.bat static` in a Visual Studio command prompt makes the same files (keep
`lj_vm.obj` and the headers before the script deletes them).
