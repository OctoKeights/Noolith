add_executable(NoolithConverter main.cpp)
target_link_libraries(NoolithConverter PRIVATE NoolithData)

if(MSVC)
    set_property(DIRECTORY ${CMAKE_SOURCE_DIR} PROPERTY VS_STARTUP_PROJECT NoolithConverter)
endif()
