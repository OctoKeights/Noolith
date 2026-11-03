add_executable(NoolithDataTests NoolithDataTests.cpp)
target_link_libraries(NoolithDataTests PRIVATE NoolithData)

# Unit tests always run. Set NOOLITH_TEST_GAME to a game folder to also verify every file in it.
add_test(NAME NoolithDataTests COMMAND NoolithDataTests)
