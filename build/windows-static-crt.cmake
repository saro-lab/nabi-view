# Match libaom and Rust's +crt-static when CMake builds libavif.
set(CMAKE_MSVC_RUNTIME_LIBRARY "MultiThreaded" CACHE STRING "" FORCE)
