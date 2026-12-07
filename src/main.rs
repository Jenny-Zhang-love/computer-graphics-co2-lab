mod render;

use std::{io, time::Duration};

use computer_graphics_co2_lab::experiment::{
    Experiment, ExperimentAction, ExperimentConfig, ExperimentSnapshot,
};
use glfw::{Action, Context as _, Key, MouseButton, OpenGlProfileHint, WindowHint};

use render::sidebar::Layout;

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
    window.set_focus_polling(true);
    window.make_current();
    glfw.set_swap_interval(glfw::SwapInterval::Sync(1));

    let mut experiment = Experiment::new(ExperimentConfig::default())?;
    let snapshot = experiment.snapshot();
    print_snapshot(&snapshot);
    println!(
        "Controls: click bottle then flask, drag to orbit, scroll to zoom, R reset, Esc quit."
    );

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
    let layout = Layout::new(window_size);
    renderer.resize(
        layout.scene_framebuffer(framebuffer_size, window_size),
        (layout.scene_width, window_size.1),
    );

    let mut left_button_down = false;
    let mut drag_distance = 0.0;
    let mut last_cursor = window.get_cursor_pos();
    let mut last_press = last_cursor;
    let mut last_title_state = (snapshot.stage, snapshot.selected_equipment);
    let mut last_time = glfw.get_time();

    while !window.should_close() {
        glfw.poll_events();
        let current_framebuffer = window.get_framebuffer_size();
        let current_window = window.get_size();
        let layout = Layout::new(current_window);
        if current_framebuffer != framebuffer_size || current_window != window_size {
            framebuffer_size = current_framebuffer;
            window_size = current_window;
            renderer.resize(
                layout.scene_framebuffer(framebuffer_size, window_size),
                (layout.scene_width, window_size.1),
            );
            left_button_down = false;
        }
        let mut reset_frame = false;
        for (_, event) in glfw::flush_messages(&events) {
            match event {
                glfw::WindowEvent::Key(Key::Escape, _, Action::Press, _)
                | glfw::WindowEvent::Close => window.set_should_close(true),
                glfw::WindowEvent::Key(Key::R, _, Action::Press, _) => {
                    reset_frame = true;
                }
                glfw::WindowEvent::MouseButton(MouseButton::Left, Action::Press, _) => {
                    let cursor = window.get_cursor_pos();
                    left_button_down = layout.in_scene(cursor.0, cursor.1, window_size.1)
                        || layout.reset_hit(cursor.0, cursor.1);
                    drag_distance = 0.0;
                    last_cursor = window.get_cursor_pos();
                    last_press = last_cursor;
                }
                glfw::WindowEvent::MouseButton(MouseButton::Left, Action::Release, _) => {
                    if left_button_down && drag_distance <= CLICK_DRAG_THRESHOLD {
                        let (x, y) = window.get_cursor_pos();
                        if layout.reset_hit(last_press.0, last_press.1) && layout.reset_hit(x, y) {
                            reset_frame = true;
                        } else if layout.in_scene(last_press.0, last_press.1, window_size.1)
                            && layout.in_scene(x, y, window_size.1)
                        {
                            if let Some(equipment) = renderer.pick_equipment(x, y) {
                                experiment.dispatch(ExperimentAction::SelectEquipment(equipment));
                            }
                        }
                    }
                    left_button_down = false;
                }
                glfw::WindowEvent::CursorPos(x, y) => {
                    if left_button_down {
                        let delta_x = x - last_cursor.0;
                        let delta_y = y - last_cursor.1;
                        if layout.in_scene(last_press.0, last_press.1, window_size.1)
                            && layout.in_scene(x, y, window_size.1)
                        {
                            renderer.orbit(delta_x as f32, delta_y as f32);
                        }
                        drag_distance += delta_x.abs() + delta_y.abs();
                    }
                    last_cursor = (x, y);
                }
                glfw::WindowEvent::Scroll(_, delta_y) => {
                    let (x, y) = window.get_cursor_pos();
                    if layout.in_scene(x, y, window_size.1) {
                        renderer.zoom(delta_y as f32);
                    }
                }
                glfw::WindowEvent::Focus(false) => left_button_down = false,
                _ => {}
            }
        }

        if window.should_close() {
            break;
        }

        if window.is_iconified() || framebuffer_size.0 == 0 || framebuffer_size.1 == 0 {
            // 最小化时暂缓绘制，等待窗口恢复或关闭事件，避免空转。
            glfw.wait_events();
            last_time = glfw.get_time();
            continue;
        }

        let now = glfw.get_time();
        let dt = (now - last_time).clamp(0.0, 0.1) as f32;
        last_time = now;

        let dt = if reset_frame {
            experiment.dispatch(ExperimentAction::Reset);
            renderer.reset_effects();
            0.0
        } else {
            experiment.tick(Duration::from_secs_f32(dt));
            dt
        };
        let snapshot = experiment.snapshot();
        let title_state = (snapshot.stage, snapshot.selected_equipment);
        if title_state != last_title_state {
            let selection = snapshot
                .selected_equipment
                .map(|equipment| format!(" - {equipment:?}"))
                .unwrap_or_default();
            window.set_title(&format!("{WINDOW_TITLE} - {:?}{selection}", snapshot.stage));
            last_title_state = title_state;
        }

        renderer.render(&snapshot, dt);
        renderer.draw_sidebar(
            &snapshot,
            window_size,
            framebuffer_size,
            window.get_cursor_pos(),
        );
        window.swap_buffers();
    }

    Ok(())
}

fn print_snapshot(snapshot: &ExperimentSnapshot) {
    println!(
        "Stage: {:?}; flask liquid: {:.1} mL at {:.1} mm; turbidity: {:.2}; gas: {}",
        snapshot.stage,
        snapshot.flask_liquid_ml,
        snapshot.flask_liquid_y_mm,
        snapshot.limewater_turbidity,
        snapshot.gas_active
    );
}
