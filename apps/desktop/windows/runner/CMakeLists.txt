cmake_minimum_required(VERSION 3.14)
project(runner LANGUAGES CXX)

# Define the application target. To change its name, change BINARY_NAME in the
# top-level CMakeLists.txt, not the value here, or `flutter run` will no longer
# work.
#
# Any new source files that you add to the application should be added here.
add_executable(${BINARY_NAME} WIN32
  "flutter_window.cpp"
  "main.cpp"
  "utils.cpp"
  "win32_window.cpp"
  "${FLUTTER_MANAGED_DIR}/generated_plugin_registrant.cc"
  "Runner.rc"
  "runner.exe.manifest"
)

# Apply the standard set of build settings. This can be removed for applications
# that need different build settings.
apply_standard_settings(${BINARY_NAME})

# Add preprocessor definitions for the build version.
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION=\"${FLUTTER_VERSION}\"")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_MAJOR=${FLUTTER_VERSION_MAJOR}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_MINOR=${FLUTTER_VERSION_MINOR}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_PATCH=${FLUTTER_VERSION_PATCH}")
target_compile_definitions(${BINARY_NAME} PRIVATE "FLUTTER_VERSION_BUILD=${FLUTTER_VERSION_BUILD}")

# Disable Windows macros that collide with C++ standard library functions.
target_compile_definitions(${BINARY_NAME} PRIVATE "NOMINMAX")

# Add dependency libraries and include directories. Add any application-specific
# dependencies here.
target_link_libraries(${BINARY_NAME} PRIVATE flutter flutter_wrapper_app)
target_link_libraries(${BINARY_NAME} PRIVATE "dwmapi.lib")
target_include_directories(${BINARY_NAME} PRIVATE "${CMAKE_SOURCE_DIR}")

# Run the Flutter tool portions of the build. This must not be removed.
add_dependencies(${BINARY_NAME} flutter_assemble)

# === Rust core (flutter_rust_bridge) ===
# cargo 产 rust_lib_spacepilot_desktop.dll（workspace 根 target/），POST_BUILD
# 拷到 exe 同目录（runner/Release/）。放在本文件因为 add_custom_command(TARGET)
# 要求目标（${BINARY_NAME}）定义在同一目录；变量由上级 windows/CMakeLists.txt 传入。
set(RUST_LIB_SOURCE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../crates/ffi")
if(DEFINED ENV{CARGO_TARGET_DIR})
  # CI 的 Swatinem/rust-cache 会把 cargo 的 target 重定向到缓存目录。
  set(RUST_WORKSPACE_TARGET_DIR "$ENV{CARGO_TARGET_DIR}")
else()
  set(RUST_WORKSPACE_TARGET_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../../../target")
endif()
set(RUST_LIB_NAME rust_lib_spacepilot_desktop)
set(RUST_LIB_PATH "${RUST_WORKSPACE_TARGET_DIR}/release/${RUST_LIB_NAME}.dll")

add_custom_target(cargo_build_frb ALL
  COMMAND cargo build --release --lib --manifest-path "${RUST_LIB_SOURCE_DIR}/Cargo.toml"
  BYPRODUCTS "${RUST_LIB_PATH}"
  COMMENT "Building Rust core: cargo build --release -p ffi"
)

add_dependencies(${BINARY_NAME} cargo_build_frb)
add_custom_command(TARGET ${BINARY_NAME} POST_BUILD
  COMMAND ${CMAKE_COMMAND} -E copy_if_different "${RUST_LIB_PATH}" "$<TARGET_FILE_DIR:${BINARY_NAME}>/"
  COMMENT "Bundling Rust cdylib next to the executable"
)
