add_library(NoolithData STATIC
    include/NoolithData/GameInstall.h
    src/GameInstall.cpp
)

target_include_directories(NoolithData PUBLIC include)

find_package(Threads REQUIRED)
target_link_libraries(NoolithData PUBLIC Threads::Threads)

if(WIN32)
    target_link_libraries(NoolithData PRIVATE advapi32)
endif()
