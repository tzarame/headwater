# The same for the Windows build. cargo-zigbuild stands back when a file like this is named, so the
# compilers it has prepared are named here.
#
# Its own file would do, but then SDL tries every kind of processor instructions, and Zig builds
# the whole C library again for each of them, which adds many minutes to the first build.

include(${CMAKE_CURRENT_LIST_DIR}/sdl.cmake)
set(CMAKE_SYSTEM_NAME Windows)
set(CMAKE_SYSTEM_PROCESSOR AMD64)
if(DEFINED ENV{CC_x86_64_pc_windows_gnu})
    set(CMAKE_C_COMPILER $ENV{CC_x86_64_pc_windows_gnu})
    set(CMAKE_CXX_COMPILER $ENV{CXX_x86_64_pc_windows_gnu})
    set(CMAKE_AR $ENV{AR_x86_64_pc_windows_gnu} CACHE FILEPATH "")
    set(CMAKE_RANLIB $ENV{RANLIB_x86_64_pc_windows_gnu} CACHE FILEPATH "")
endif()
set(CMAKE_C_LINKER_DEPFILE_SUPPORTED FALSE)
set(CMAKE_CXX_LINKER_DEPFILE_SUPPORTED FALSE)
