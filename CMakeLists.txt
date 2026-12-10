cmake_minimum_required(VERSION 3.20)
project(snake LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

if(APPLE)
  list(APPEND CMAKE_PREFIX_PATH "/opt/homebrew" "/usr/local")
endif()

find_package(SDL3 3.2 REQUIRED CONFIG)

add_executable(snake
  src/main.cpp
  src/game.cpp
  src/gfx.cpp
  src/font.cpp
  src/audio.cpp
  src/profile.cpp
)

target_link_libraries(snake PRIVATE SDL3::SDL3)
target_compile_options(snake PRIVATE -Wall -Wextra)
