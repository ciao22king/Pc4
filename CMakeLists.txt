cmake_minimum_required(VERSION 3.20)
project(Pc4Backend VERSION 0.1.0 LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

# Options
option(PC4_USE_VULKAN "Enable Vulkan GPU backend" ON)
option(PC4_USE_OPENGL "Enable OpenGL fallback backend" OFF)
option(PC4_ENABLE_ASAN "Enable Address Sanitizer" OFF)
option(PC4_ENABLE_LTO "Enable Link Time Optimization" OFF)

# Dependencies
find_package(Vulkan REQUIRED)
find_package(SDL2 QUIET)

if(PC4_ENABLE_LTO)
    include(CheckIPOSupported)
    check_ipo_supported(RESULT ipo_supported)
    if(ipo_supported)
        set(CMAKE_INTERPROCEDURAL_OPTIMIZATION TRUE)
    endif()
endif()

# Compiler flags
if(MSVC)
    add_compile_options(/W4 /WX /arch:AVX2)
else()
    add_compile_options(-Wall -Wextra -mavx2 -msse4.2)
    if(PC4_ENABLE_ASAN)
        add_compile_options(-fsanitize=address,undefined)
        add_link_options(-fsanitize=address,undefined)
    endif()
endif()

# Sources - Vulkan Backend
set(VULKAN_BACKEND_SOURCES
    cpp/vulkan_backend/vulkan_renderer.cpp
    cpp/vulkan_backend/vulkan_swapchain.cpp
    cpp/vulkan_backend/vulkan_pipeline.cpp
    cpp/vulkan_backend/vulkan_memory.cpp
    cpp/vulkan_backend/gcn_translator.cpp
)

# Sources - Shader Compiler  
set(SHADER_SOURCES
    cpp/shader_compiler/gcn_decoder.cpp
    cpp/shader_compiler/spirv_emitter.cpp
    cpp/shader_compiler/shader_cache.cpp
)

# Sources - Audio Backend
set(AUDIO_SOURCES
    cpp/audio_backend/audio_output.cpp
    cpp/audio_backend/snd_formats.cpp
)

# Build shared library for Rust FFI
add_library(pc4_backend STATIC
    ${VULKAN_BACKEND_SOURCES}
    ${SHADER_SOURCES}
    ${AUDIO_SOURCES}
)

target_include_directories(pc4_backend PUBLIC
    ${CMAKE_CURRENT_SOURCE_DIR}/cpp
    ${Vulkan_INCLUDE_DIRS}
)

target_link_libraries(pc4_backend PUBLIC
    ${Vulkan_LIBRARIES}
)

if(SDL2_FOUND)
    target_link_libraries(pc4_backend PUBLIC SDL2::SDL2)
endif()

# Install
install(TARGETS pc4_backend
    LIBRARY DESTINATION lib
    ARCHIVE DESTINATION lib
)
