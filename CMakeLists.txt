cmake_minimum_required(VERSION 3.16)
project(skate3 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(NOT CMAKE_BUILD_TYPE AND NOT CMAKE_CONFIGURATION_TYPES)
  set(CMAKE_BUILD_TYPE Debug)
endif()

include(FetchContent)

set(BUILD_EXAMPLES OFF CACHE BOOL "" FORCE)
set(BUILD_GAMES OFF CACHE BOOL "" FORCE)
set(PLATFORM Desktop CACHE STRING "" FORCE)

FetchContent_Declare(
  raylib
  GIT_REPOSITORY https://github.com/raysan5/raylib.git
  GIT_TAG 5.5
  GIT_SHALLOW TRUE
)
FetchContent_MakeAvailable(raylib)

add_executable(skate3
  src/main.cpp
  src/park.cpp
  src/skater.cpp
  src/scoring.cpp
  src/hud.cpp
)

target_include_directories(skate3 PRIVATE src)
target_link_libraries(skate3 PRIVATE raylib)

if(APPLE)
  target_link_libraries(skate3 PRIVATE "-framework OpenGL")
endif()
