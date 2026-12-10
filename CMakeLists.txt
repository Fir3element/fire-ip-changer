cmake_minimum_required(VERSION 3.24)

project(FireIpChanger VERSION 0.1.0 DESCRIPTION "Fire IP Changer" LANGUAGES CXX)

# Rust links the release C runtime (/MD) even in its debug profile, so a C++ Debug build (/MDd) cannot link
# against the bridge. The dev preset (RelWithDebInfo) keeps symbols for debugging.
if(CMAKE_BUILD_TYPE STREQUAL "Debug")
    message(FATAL_ERROR "Debug builds are not supported; use the dev preset (RelWithDebInfo).")
endif()
set(CMAKE_MSVC_RUNTIME_LIBRARY MultiThreadedDLL)

# The version is written in two places (here and the Cargo workspace); refuse to build if they disagree.
file(STRINGS "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml" cargo_version_line REGEX "^version = \"[^\"]+\"$")
string(REGEX REPLACE "^version = \"([^\"]+)\"$" "\\1" cargo_version "${cargo_version_line}")
if(NOT cargo_version STREQUAL PROJECT_VERSION)
    message(FATAL_ERROR "Version mismatch: CMakeLists.txt has ${PROJECT_VERSION}, Cargo.toml has '${cargo_version}'.")
endif()

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_AUTOMOC ON)
set(CMAKE_AUTOUIC ON)
set(CMAKE_AUTORCC ON)
set(CMAKE_AUTOUIC_SEARCH_PATHS "${CMAKE_CURRENT_SOURCE_DIR}/app/ui")

find_package(Qt6 6.8 REQUIRED COMPONENTS Widgets Svg Concurrent Network)

include(FetchContent)
FetchContent_Declare(
    Corrosion
    GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git
    GIT_TAG v0.6.1
)
FetchContent_MakeAvailable(Corrosion)

corrosion_import_crate(MANIFEST_PATH "${CMAKE_CURRENT_SOURCE_DIR}/Cargo.toml" CRATES fire-bridge)
corrosion_add_cxxbridge(fire_bridge_cxx CRATE fire_bridge FILES lib.rs)
# Generated bridge code has no Qt in it; keep the Qt code generators off it.
set_target_properties(fire_bridge_cxx PROPERTIES AUTOMOC OFF AUTOUIC OFF AUTORCC OFF)

set(FIRE_RC_ICON "${CMAKE_CURRENT_SOURCE_DIR}/app/resources/app.ico")
configure_file(app/resources/app.rc.in "${CMAKE_CURRENT_BINARY_DIR}/app.rc" @ONLY)

add_executable(fire-ip-changer WIN32
    app/src/client_dialog.cpp
    app/src/client_dialog.h
    app/src/main.cpp
    app/src/main_window.cpp
    app/src/main_window.h
    app/src/rust_text.h
    app/src/settings_dialog.cpp
    app/src/settings_dialog.h
    app/src/single_instance.cpp
    app/src/single_instance.h
    app/src/tray.cpp
    app/src/tray.h
    app/resources/app.qrc
    "${CMAKE_CURRENT_BINARY_DIR}/app.rc"
)
target_compile_definitions(fire-ip-changer PRIVATE NOMINMAX WIN32_LEAN_AND_MEAN UNICODE _UNICODE)
target_link_libraries(fire-ip-changer PRIVATE Qt6::Widgets Qt6::Svg Qt6::Concurrent Qt6::Network fire_bridge_cxx)

enable_testing()
string(REPLACE "." "\\." version_regex "${PROJECT_VERSION}")
add_test(NAME smoke-version COMMAND fire-ip-changer --version)
set_tests_properties(smoke-version PROPERTIES
    PASS_REGULAR_EXPRESSION "^Fire IP Changer ${version_regex}"
    ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:${QT6_INSTALL_PREFIX}/${QT6_INSTALL_BINS}"
)
