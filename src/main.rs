mod render;

use std::io;

use computer_graphics_co2_lab::experiment::{EquipmentId, Experiment, ExperimentConfig};
use glfw::{Action, Context as _, Key, MouseButton, OpenGlProfileHint, WindowHint};

const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;
const WINDOW_TITLE: &str = "CO2 虚拟实验 - 制取二氧化碳";
const CLICK_DRAG_THRESHOLD: f64 = 4.0;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut glfw = glfw::init(|error, description| {
        eprintln!("GLFW error {error:?}: {description}");
    })?;

    glfw.window_hint(WindowHint::ContextVersion(3, 3));
    glfw.window_hint(WindowHint::OpenGlProfile(OpenGlProfileHint::Core));
    glfw.window_hint(WindowHint::DepthBits(Some(24)));
    glfw.window_hint(WindowHint::Resizable(true));

    let (mut window, events) = glfw
        .create_window(
            WINDOW_WIDTH,
            WINDOW_HEIGHT,
            WINDOW_TITLE,
            glfw::WindowMode::Windowed,
        )
        .ok_or_else(|| {
            io::Error::other(
                "failed to create a GLFW window; an OpenGL 3.3 Core context is required",
            )
        })?;

    window.set_key_polling(true);
    window.set_close_polling(true);
    window.set_cursor_pos_polling(true);
    window.set_mouse_button_polling(true);
    window.set_scroll_polling(true);
    window.make_current();
    glfw.set_swap_interval(glfw::SwapInterval::Sync(1));

    let experiment = Experiment::new(ExperimentConfig::default())?;
    let snapshot = experiment.snapshot();
    println!(
        "Initial stage: {:?}; flask liquid: {:.1} mL at {:.1} mm",
        snapshot.stage, snapshot.flask_liquid_ml, snapshot.flask_liquid_y_mm
    );
    println!("Controls: left-drag to orbit, scroll to zoom, left-click to pick, Esc to quit.");

    // SAFETY: `window.make_current()` established the context that the
    // renderer uses, and `renderer` is declared after `window` so it is
    // dropped while the context is still current.
    let mut renderer = unsafe {
        render::Renderer::new(
            |name| {
                window
                    .get_proc_address(name)
                    .map_or(std::ptr::null(), |function| {
                        function as *const std::ffi::c_void
                    })
            },
            experiment.config(),
        )
    }?;

    let mut framebuffer_size = window.get_framebuffer_size();
    let mut window_size = window.get_size();
    renderer.resize(framebuffer_size, window_size);

    let mut selected: Option<EquipmentId> = None;
    let mut last_selected: Option<EquipmentId> = None;
    let mut left_button_down = false;
    let mut drag_distance = 0.0;
    let mut last_cursor = window.get_cursor_pos();

    while !window.should_close() {
        glfw.poll_events();
        for (_, event) in glfw::flush_messages(&events) {
            match event {
                glfw::WindowEvent::Key(Key::Escape, _, Action::Press, _)
                | glfw::WindowEvent::Close => window.set_should_close(true),
                glfw::WindowEvent::MouseButton(MouseButton::Left, Action::Press, _) => {
                    left_button_down = true;
                    drag_distance = 0.0;
                    last_cursor = window.get_cursor_pos();
                }
                glfw::WindowEvent::MouseButton(MouseButton::Left, Action::Release, _) => {
                    if left_button_down && drag_distance <= CLICK_DRAG_THRESHOLD {
                        // 右栏接入后，这里先判断光标是否在场景视口内，再调用 pick_equipment。
                        let (x, y) = window.get_cursor_pos();
                        selected = renderer.pick_equipment(x, y);
                        println!("Selected: {selected:?}");
                    }
                    left_button_down = false;
                }
                glfw::WindowEvent::CursorPos(x, y) => {
                    if left_button_down {
                        let delta_x = x - last_cursor.0;
                        let delta_y = y - last_cursor.1;
                        renderer.orbit(delta_x as f32, delta_y as f32);
                        drag_distance += delta_x.abs() + delta_y.abs();
                    }
                    last_cursor = (x, y);
                }
                glfw::WindowEvent::Scroll(_, delta_y) => renderer.zoom(delta_y as f32),
                _ => {}
            }
        }

        if window.should_close() {
            break;
        }

        if selected != last_selected {
            let suffix = selected
                .map(|equipment| format!(" - {equipment:?}"))
                .unwrap_or_default();
            window.set_title(&format!("{WINDOW_TITLE}{suffix}"));
            last_selected = selected;
        }

        let current_framebuffer = window.get_framebuffer_size();
        let current_window = window.get_size();
        if current_framebuffer != framebuffer_size || current_window != window_size {
            framebuffer_size = current_framebuffer;
            window_size = current_window;
            renderer.resize(framebuffer_size, window_size);
        }

        if window.is_iconified() || framebuffer_size.0 == 0 || framebuffer_size.1 == 0 {
            // 最小化时暂缓绘制，等待窗口恢复或关闭事件，避免空转。
            glfw.wait_events();
            continue;
        }

        renderer.render(selected);
        window.swap_buffers();
    }

    Ok(())
}
