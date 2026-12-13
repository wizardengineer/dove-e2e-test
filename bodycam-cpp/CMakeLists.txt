cmake_minimum_required(VERSION 3.20)
project(bodycam LANGUAGES C CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)
set(CMAKE_EXPORT_COMPILE_COMMANDS ON)

include(FetchContent)

set(BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(BUILD_GAMES OFF CACHE BOOL "" FORCE)
set(BUILD_SHARED_LIBS OFF CACHE BOOL "" FORCE)
set(CUSTOMIZE_BUILD OFF CACHE BOOL "" FORCE)
set(SUPPORT_MODULE_RAUDIO ON CACHE BOOL "" FORCE)

FetchContent_Declare(raylib
    GIT_REPOSITORY https://github.com/raysan5/raylib.git
    GIT_TAG 5.5
    GIT_SHALLOW TRUE)
FetchContent_MakeAvailable(raylib)

add_executable(bodycam
    src/main.cpp
    src/level.cpp
    src/enemies.cpp
    src/postfx.cpp
    src/audio.cpp)

target_include_directories(bodycam PRIVATE src)
target_link_libraries(bodycam PRIVATE raylib)

if(APPLE)
    target_link_libraries(bodycam PRIVATE
        "-framework Cocoa"
        "-framework IOKit"
        "-framework CoreVideo"
        "-framework OpenGL"
        "-framework CoreAudio"
        "-framework AVFoundation"
        "-framework CoreFoundation")
endif()

set_target_properties(bodycam PROPERTIES OUTPUT_NAME "bodycam")
