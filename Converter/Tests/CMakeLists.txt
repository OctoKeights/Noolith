add_executable(NoolithDataTests NoolithDataTests.cpp)
target_link_libraries(NoolithDataTests PRIVATE NoolithData)

# Unit tests always run. Set NOOLITH_TEST_GAME to a game folder to also verify every file in it.
add_test(NAME NoolithDataTests COMMAND NoolithDataTests)

# The graphics card particle simulation (Shaders/NoolithParticles.usf) run on the CPU against
# Particles.h. Needs a particles.xr: NoolithParticlesGpuTests <particles.xr> [frames]
add_executable(NoolithParticlesGpuTests NoolithParticlesGpuTests.cpp NoolithParticlesSim.cpp)
target_link_libraries(NoolithParticlesGpuTests PRIVATE NoolithData)
target_compile_features(NoolithParticlesGpuTests PRIVATE cxx_std_17)

# The C++ half of the Rust rewrite's parity check (Rust/parity.sh, docs/RUST_REWRITE.md).
add_executable(NoolithParityDump NoolithParityDump.cpp)
target_link_libraries(NoolithParityDump PRIVATE NoolithData)
