#pragma once
#include <cstdint>

// Vulkan renderer interface, called from Rust through FFI
extern "C" {
    int pc4_vulkan_init(void);
    void pc4_vulkan_destroy(void);
    int pc4_vulkan_present(void);
    int pc4_submit_gcn_command(const uint32_t* cmd, size_t size);
}
