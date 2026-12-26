#version 450

// Must match `Sizes` in `overlay.rs`: 1 divided by those of the picture and of the sheet.
layout(push_constant) uniform Sizes {
    vec2 picture;
    vec2 sheet;
} sizes;

layout(location = 0) in vec2 place;
layout(location = 1) in vec2 on_sheet;
layout(location = 2) in vec4 color;

layout(location = 0) out vec2 out_uv;
layout(location = 1) out vec4 out_color;

void main() {
    gl_Position = vec4(place * sizes.picture * 2.0 - 1.0, 0.0, 1.0);
    out_uv = on_sheet * sizes.sheet;
    out_color = color;
}
