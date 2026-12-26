# Settings for the build of SDL that its Rust package cannot pass on. `.cargo/config.toml` names
# this file, CMake reads it first. After a change here: `cargo clean -p sdl3-sys`.

# SDL becomes a part of the program. On Windows the separate library also needs `windres`.
set(SDL_SHARED OFF CACHE BOOL "" FORCE)
# Only speeds up copying of pixels, which SDL does not do here.
set(SDL_ASSEMBLY OFF CACHE BOOL "" FORCE)
# Not needed, so their development packages are not needed either.
set(SDL_X11_XTEST OFF CACHE BOOL "" FORCE)
set(SDL_X11_XSCRNSAVER OFF CACHE BOOL "" FORCE)
