cmake_minimum_required(VERSION 3.20)
project(Pc4Backend VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# This target is the C++ half of Pc4: the frame-scaling kernels and the AES-CBC
# payload decryption the Rust core calls through FFI. `cargo build` compiles it through build.rs; this file exists
# so the kernels can also be built and profiled on their own.

option(PC4_ENABLE_ASAN "Enable Address Sanitizer" OFF)
option(PC4_ENABLE_LTO "Enable Link Time Optimization" OFF)

if(PC4_ENABLE_LTO)
    include(CheckIPOSupported)
    check_ipo_supported(RESULT ipo_supported)
    if(ipo_supported)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION TRUE)
    endif()
endif()

if(MSVC)
    add_compile_options(/W4)
else()
    # No -mavx2 here: the kernels opt into AVX2 per function and pick the path
    # at runtime, so the library stays usable on CPUs without it.
    add_compile_options(-Wall -Wextra)
    if(PC4_ENABLE_ASAN)
        add_compile_options(-fsanitize=address,undefined)
        add_link_options(-fsanitize=address,undefined)
    endif()
endif()

add_library(pc4_backend STATIC
    cpp/perf/upscale_kernels.cpp
    cpp/crypto/aes_cbc.cpp
)

target_include_directories(pc4_backend PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/cpp
)

install(TARGETS pc4_backend
    ARCHIVE DESTINATION lib
)
