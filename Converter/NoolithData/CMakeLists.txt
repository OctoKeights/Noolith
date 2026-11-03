add_library(NoolithData STATIC
    include/NoolithData/Compression.h
    include/NoolithData/GameInstall.h
    src/Crc32.cpp
    src/GameInstall.cpp
    src/LzHuf.cpp
    src/Lzo1x.cpp
    src/TrivialEncryptor.cpp
)

target_include_directories(NoolithData PUBLIC include)

find_package(Threads REQUIRED)
target_link_libraries(NoolithData PUBLIC Threads::Threads)

if(WIN32)
    target_link_libraries(NoolithData PRIVATE advapi32)
endif()
