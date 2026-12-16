//! Keeps the window opaque. Translucent drawing leaves alpha below one in the framebuffer, and
//! macOS then lets the desktop show through the window, washing the picture out to grey.
//! Once a frame, after everything else, the alpha channel alone is set back to one.

use macroquad::prelude::*;

const VERTEX: &str = r"#version 100
attribute vec3 position;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
}
";

const FRAGMENT: &str = r"#version 100
void main() {
    gl_FragColor = vec4(0.0, 0.0, 0.0, 1.0);
}
";

fn load() -> Option<Material> {
    let params = MaterialParams {
        pipeline_params: PipelineParams { color_write: (false, false, false, true), ..Default::default() },
        ..Default::default()
    };
    load_material(ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT }, params)
        .map_err(|e| eprintln!("opaque window pass is off: {e}"))
        .ok()
}

thread_local! {
    static MATERIAL: std::cell::OnceCell<Option<Material>> = const { std::cell::OnceCell::new() };
}

/// Call last in a frame, in screen space.
pub fn seal() {
    let Some(material) = MATERIAL.with(|cell| cell.get_or_init(load).clone()) else { return };
    set_default_camera();
    gl_use_material(&material);
    draw_rectangle(0.0, 0.0, screen_width(), screen_height(), WHITE);
    gl_use_default_material();
}
