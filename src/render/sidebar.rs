//! Lightweight OpenGL teaching panel; all coordinates are logical window pixels.
use super::{RenderError, create_program, f32_as_bytes};
use computer_graphics_co2_lab::experiment::{
    CheckStatus, ExperimentIssue, ExperimentSnapshot, ExperimentStage,
};
use glow::HasContext as _;

const CHARS: &str = include_str!("ui/chars.txt");
const ADVANCES: &[u8] = include_bytes!("ui/advances.bin");
const ATLAS: &[u8] = include_bytes!("ui/atlas.bin");
const WHITE: [f32; 4] = [0.90, 0.94, 0.98, 1.0];
const MUTED: [f32; 4] = [0.55, 0.65, 0.74, 1.0];
const ACCENT: [f32; 4] = [0.32, 0.85, 0.74, 1.0];
const ERROR: [f32; 4] = [1.0, 0.57, 0.48, 1.0];

#[derive(Clone, Copy)]
pub struct Layout {
    pub scene_width: i32,
    scale: f32,
}
impl Layout {
    pub fn new(window: (i32, i32)) -> Self {
        let scale = (window.1 as f32 / 720.0)
            .min(window.0 as f32 / 800.0)
            .max(0.01);
        Self {
            scene_width: (window.0 - (340.0 * scale).round() as i32).max(1),
            scale,
        }
    }
    pub fn in_scene(self, x: f64, y: f64, height: i32) -> bool {
        x >= 0.0 && x < self.scene_width as f64 && y >= 0.0 && y < height as f64
    }
    pub fn reset_hit(self, x: f64, y: f64) -> bool {
        let x = (x as f32 - self.scene_width as f32) / self.scale;
        let y = y as f32 / self.scale;
        (24.0..=316.0).contains(&x) && (638.0..=684.0).contains(&y)
    }
    pub fn scene_framebuffer(self, framebuffer: (i32, i32), window: (i32, i32)) -> (i32, i32) {
        (
            (framebuffer.0 as f64 * self.scene_width as f64 / window.0.max(1) as f64).round()
                as i32,
            framebuffer.1,
        )
    }
}

pub struct Sidebar {
    program: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    atlas: glow::Texture,
}

impl Sidebar {
    pub unsafe fn new(gl: &glow::Context) -> Result<Self, RenderError> {
        unsafe {
            let program = create_program(gl,
                "#version 330 core
layout(location=0) in vec2 p; layout(location=1) in vec2 uv; layout(location=2) in vec4 c; out vec2 v; out vec4 color; void main(){gl_Position=vec4(p,0,1);v=uv;color=c;}",
                "#version 330 core
in vec2 v; in vec4 color; uniform sampler2D atlas; out vec4 frag; void main(){frag=vec4(color.rgb,color.a*texture(atlas,v).r);}")?;
            let vao = gl.create_vertex_array().map_err(RenderError::new)?;
            let vbo = gl.create_buffer().map_err(RenderError::new)?;
            let atlas = gl.create_texture().map_err(RenderError::new)?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            for (index, count, offset) in [(0, 2, 0), (1, 2, 8), (2, 4, 16)] {
                gl.enable_vertex_attrib_array(index);
                gl.vertex_attrib_pointer_f32(index, count, glow::FLOAT, false, 32, offset);
            }
            gl.bind_texture(glow::TEXTURE_2D, Some(atlas));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::R8 as i32,
                512,
                512,
                0,
                glow::RED,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(ATLAS)),
            );
            for name in [glow::TEXTURE_MIN_FILTER, glow::TEXTURE_MAG_FILTER] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, glow::LINEAR as i32);
            }
            gl.bind_vertex_array(None);
            Ok(Self {
                program,
                vao,
                vbo,
                atlas,
            })
        }
    }
    pub unsafe fn draw(
        &self,
        gl: &glow::Context,
        s: &ExperimentSnapshot,
        window: (i32, i32),
        framebuffer: (i32, i32),
        cursor: (f64, f64),
    ) {
        let layout = Layout::new(window);
        let mut canvas = Canvas {
            vertices: Vec::new(),
            layout,
            window,
        };
        canvas.rect(0.0, 0.0, 340.0, 720.0, [0.075, 0.10, 0.14, 1.0]);
        canvas.rect(0.0, 0.0, 2.0, 720.0, [0.18, 0.25, 0.30, 1.0]);
        canvas.text(24.0, 24.0, "CO2 / 虚拟实验", 24.0, ACCENT);
        canvas.text(24.0, 64.0, "大理石与稀盐酸", 20.0, WHITE);
        canvas.text(24.0, 94.0, "制取并检验二氧化碳", 16.0, MUTED);
        canvas.text(24.0, 142.0, "操作步骤", 18.0, WHITE);
        let active = match s.stage {
            ExperimentStage::AwaitReagent => 0,
            ExperimentStage::AwaitFlask => 1,
            ExperimentStage::Pouring => 2,
            ExperimentStage::Reacting => 3,
            ExperimentStage::Completed => 4,
            ExperimentStage::Failed => 1,
        };
        for (i, text) in [
            "1  点击稀盐酸瓶",
            "2  点击锥形瓶，检查装置",
            "3  倒入稀盐酸",
            "4  观察气泡与石灰水",
        ]
        .iter()
        .enumerate()
        {
            let y = 180.0 + i as f32 * 35.0;
            if i == active {
                canvas.rect(16.0, y - 4.0, 308.0, 31.0, [0.11, 0.22, 0.25, 1.0]);
            }
            canvas.text(
                24.0,
                y,
                text,
                17.0,
                if i <= active { ACCENT } else { MUTED },
            );
        }
        canvas.text(24.0, 334.0, "装置检查", 18.0, WHITE);
        for (y, label, status) in [
            (370.0, "液封", s.validation.liquid_seal),
            (401.0, "容量与导管净空", s.validation.capacity),
        ] {
            let (text, color) = match status {
                CheckStatus::NotChecked => ("未检查", MUTED),
                CheckStatus::Passed => ("通过", ACCENT),
                CheckStatus::Failed => ("失败", ERROR),
            };
            canvas.text(24.0, y, label, 16.0, MUTED);
            canvas.text(255.0, y, text, 16.0, color);
        }
        canvas.text(
            24.0,
            449.0,
            &format!("锥形瓶液量  {:.1} mL", s.flask_liquid_ml),
            17.0,
            WHITE,
        );
        let (label, value) = if s.stage == ExperimentStage::Pouring {
            ("倒液", s.pour_progress)
        } else {
            ("反应", s.reaction_progress)
        };
        canvas.text(
            24.0,
            482.0,
            &format!("{}进度  {:.0}%", label, value * 100.0),
            16.0,
            MUTED,
        );
        canvas.rect(24.0, 514.0, 292.0, 5.0, [0.18, 0.25, 0.30, 1.0]);
        canvas.rect(24.0, 514.0, 292.0 * value, 5.0, ACCENT);
        let hint = match s.issue {
            Some(ExperimentIssue::UnexpectedEquipment) => "请按当前步骤选择器材",
            Some(ExperimentIssue::LiquidSealMissing) => "液封失败：漏斗管尖未被液面淹没",
            Some(ExperimentIssue::CapacityExceeded) => "容量失败：检查加酸量与导管净空",
            None => match s.stage {
                ExperimentStage::AwaitReagent => "请点击场景中的稀盐酸瓶",
                ExperimentStage::AwaitFlask => "已选择试剂，请点击锥形瓶",
                ExperimentStage::Pouring => "正在倒液，请观察液面上升",
                ExperimentStage::Reacting => "产生气泡，澄清石灰水逐渐变浑浊",
                ExperimentStage::Completed => "实验完成：石灰水变浑浊",
                ExperimentStage::Failed => "实验失败，请重置后重试",
            },
        };
        canvas.text(
            24.0,
            546.0,
            hint,
            15.0,
            if s.issue.is_some() { ERROR } else { WHITE },
        );
        canvas.text(24.0, 579.0, "左键拖动旋转 · 滚轮缩放", 14.0, MUTED);
        canvas.text(24.0, 603.0, "按 R 重置 · Esc 退出", 14.0, MUTED);
        canvas.rect(
            24.0,
            638.0,
            292.0,
            46.0,
            if layout.reset_hit(cursor.0, cursor.1) {
                [0.24, 0.48, 0.47, 1.0]
            } else {
                [0.15, 0.33, 0.34, 1.0]
            },
        );
        canvas.text(115.0, 649.0, "重新开始", 20.0, WHITE);
        unsafe {
            gl.viewport(0, 0, framebuffer.0, framebuffer.1);
            gl.disable(glow::DEPTH_TEST);
            gl.enable(glow::BLEND);
            gl.blend_func(glow::SRC_ALPHA, glow::ONE_MINUS_SRC_ALPHA);
            gl.use_program(Some(self.program));
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
            gl.uniform_1_i32(gl.get_uniform_location(self.program, "atlas").as_ref(), 0);
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                f32_as_bytes(&canvas.vertices),
                glow::STREAM_DRAW,
            );
            gl.draw_arrays(glow::TRIANGLES, 0, (canvas.vertices.len() / 8) as i32);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);
            gl.disable(glow::BLEND);
            gl.enable(glow::DEPTH_TEST);
        }
    }
    pub unsafe fn dispose(&self, gl: &glow::Context) {
        unsafe {
            gl.delete_texture(self.atlas);
            gl.delete_buffer(self.vbo);
            gl.delete_vertex_array(self.vao);
            gl.delete_program(self.program);
        }
    }
}
struct Canvas {
    vertices: Vec<f32>,
    layout: Layout,
    window: (i32, i32),
}
impl Canvas {
    fn quad(&mut self, x: f32, y: f32, w: f32, h: f32, uv: [f32; 4], c: [f32; 4]) {
        let x0 = (self.layout.scene_width as f32 + x * self.layout.scale) / self.window.0 as f32
            * 2.0
            - 1.0;
        let y0 = 1.0 - y * self.layout.scale / self.window.1 as f32 * 2.0;
        let x1 = x0 + w * self.layout.scale / self.window.0 as f32 * 2.0;
        let y1 = y0 - h * self.layout.scale / self.window.1 as f32 * 2.0;
        for (x, y, u, v) in [
            (x0, y0, uv[0], uv[1]),
            (x0, y1, uv[0], uv[3]),
            (x1, y1, uv[2], uv[3]),
            (x0, y0, uv[0], uv[1]),
            (x1, y1, uv[2], uv[3]),
            (x1, y0, uv[2], uv[1]),
        ] {
            self.vertices
                .extend_from_slice(&[x, y, u, v, c[0], c[1], c[2], c[3]]);
        }
    }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: [f32; 4]) {
        self.quad(x, y, w, h, [511.5 / 512.0; 4], c);
    }
    fn text(&mut self, mut x: f32, y: f32, text: &str, size: f32, c: [f32; 4]) {
        for ch in text.chars() {
            if let Some(i) = CHARS.chars().position(|v| v == ch) {
                let u = (i % 16) as f32 * 32.0 / 512.0;
                let v = (i / 16) as f32 * 32.0 / 512.0;
                self.quad(
                    x,
                    y,
                    size,
                    size,
                    [
                        u + 0.5 / 512.0,
                        v + 0.5 / 512.0,
                        u + 31.5 / 512.0,
                        v + 31.5 / 512.0,
                    ],
                    c,
                );
                // Match spacing to the glyph's measured font advance and visible ink.
                x += if ch.is_ascii() {
                    size * ADVANCES[i] as f32 / 31.0
                } else {
                    size
                };
            } else {
                x += size;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_does_not_pick_scene_and_button_scales() {
        for window in [
            (1280, 720),
            (1000, 600),
            (800, 500),
            (1920, 1080),
            (3200, 1860),
        ] {
            let l = Layout::new(window);
            if window.1 > 720 {
                assert!(l.scale > 1.0);
                assert!(window.0 - l.scene_width > 340);
            }
            assert!(684.0 * l.scale <= window.1 as f32);
            assert!(!l.in_scene(l.scene_width as f64, 200.0, window.1));
            assert!(l.in_scene(10.0, 10.0, window.1));
            assert!(l.reset_hit(
                (l.scene_width as f32 + 50.0 * l.scale) as f64,
                (650.0 * l.scale) as f64
            ));
            assert!(!l.reset_hit(10.0, 10.0));
            assert_eq!(
                l.scene_framebuffer((window.0 * 2, window.1 * 2), window),
                (l.scene_width * 2, window.1 * 2)
            );
        }
    }
    #[test]
    fn embedded_atlas_has_expected_size() {
        assert_eq!(ATLAS.len(), 512 * 512);
        assert_eq!(ADVANCES.len(), CHARS.chars().count());
        assert!(CHARS.chars().count() <= 255);
    }
}
