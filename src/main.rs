mod render;

use std::io;

use glfw::{Action, Context as _, Key, OpenGlProfileHint, WindowHint};

const WINDOW_WIDTH: u32 = 1280;
const WINDOW_HEIGHT: u32 = 720;
const WINDOW_TITLE: &str = "CO2 虚拟实验 - 制取二氧化碳";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // GLFW 的错误通过回调打印；初始化或创建窗口失败时直接返回错误。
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
    window.make_current();
    glfw.set_swap_interval(glfw::SwapInterval::Sync(1));

    // SAFETY: `window.make_current()` established the context that the
    // renderer uses, and `renderer` is declared after `window` so it is
    // dropped while the context is still current.
    let renderer = unsafe {
        render::Renderer::new(|name| {
            window
                .get_proc_address(name)
                .map_or(std::ptr::null(), |function| {
                    function as *const std::ffi::c_void
                })
        })
    }?;

    let mut framebuffer_size = window.get_framebuffer_size();
    renderer.resize(framebuffer_size.0, framebuffer_size.1);

    while !window.should_close() {
        glfw.poll_events();
        for (_, event) in glfw::flush_messages(&events) {
            match event {
                glfw::WindowEvent::Key(Key::Escape, _, Action::Press, _)
                | glfw::WindowEvent::Close => window.set_should_close(true),
                _ => {}
            }
        }

        if window.should_close() {
            break;
        }

        let (width, height) = window.get_framebuffer_size();
        if window.is_iconified() || width == 0 || height == 0 {
            // 最小化时暂缓绘制，等待窗口恢复或关闭事件，避免空转。
            glfw.wait_events();
            continue;
        }

        if (width, height) != framebuffer_size {
            framebuffer_size = (width, height);
            renderer.resize(width, height);
        }

        renderer.render();
        window.swap_buffers();
    }

    Ok(())
}
