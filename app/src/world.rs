//! The world view, a window of its own that shows the quadcopters above a ground grid.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, pos2, vec2};

use fei_loop::document::Document;
use fei_loop::driver::LiveDriver;
use fei_loop::math::{Quaternion, Vec3};
use fei_loop::nodes::NodeSpec;
use fei_loop::nodes::quadcopter::Quadcopter;

use crate::run::Run;
use crate::theme;

/// Nothing closer to the camera than this is drawn, in m.
const NEAR: f64 = 0.05;
/// How far the ground grid reaches around the camera's target, in cells of 1 m.
const GRID_CELLS: i32 = 25;
const UP: Vec3 = vec3(0.0, 0.0, 1.0);

const fn vec3(x: f64, y: f64, z: f64) -> Vec3 {
    Vec3 { x, y, z }
}

/// Looks at `target` from a point on a sphere around it. Angles in radians.
struct Camera {
    target: Vec3,
    azimuth: f64,
    elevation: f64,
    distance: f64,
}

/// A camera placed in the world, ready to project points onto `rect`.
struct Projection {
    eye: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    rect: Rect,
}

impl Camera {
    fn projection(&self, rect: Rect) -> Projection {
        let outward = vec3(
            self.elevation.cos() * self.azimuth.cos(),
            self.elevation.cos() * self.azimuth.sin(),
            self.elevation.sin(),
        );
        let forward = -outward;
        let right = forward.cross(UP);
        let right = right * (1.0 / right.length());
        Projection {
            eye: self.target + outward * self.distance,
            forward,
            right,
            up: right.cross(forward),
            rect,
        }
    }
}

impl Projection {
    fn depth(&self, point: Vec3) -> f64 {
        (point - self.eye).dot(self.forward)
    }

    /// Only for points in front of the camera.
    fn screen(&self, point: Vec3) -> Pos2 {
        let offset = point - self.eye;
        let scale = f64::from(self.rect.height()) / self.depth(point);
        self.rect.center()
            + vec2(
                (offset.dot(self.right) * scale) as f32,
                -(offset.dot(self.up) * scale) as f32,
            )
    }

    /// Both ends on screen, cut off at the camera. None if the line is behind it.
    fn line(&self, a: Vec3, b: Vec3) -> Option<[Pos2; 2]> {
        let (depth_a, depth_b) = (self.depth(a), self.depth(b));
        if depth_a < NEAR && depth_b < NEAR {
            return None;
        }
        let cut = || a + (b - a) * ((NEAR - depth_a) / (depth_b - depth_a));
        let a_visible = if depth_a < NEAR { cut() } else { a };
        let b_visible = if depth_b < NEAR { cut() } else { b };
        Some([self.screen(a_visible), self.screen(b_visible)])
    }
}

/// Draws lines given in world coordinates.
struct Scene<'a> {
    painter: &'a egui::Painter,
    projection: Projection,
}

impl Scene<'_> {
    fn line(&self, a: Vec3, b: Vec3, width: f32, color: Color32) {
        if let Some(ends) = self.projection.line(a, b) {
            self.painter.line_segment(ends, Stroke::new(width, color));
        }
    }

    /// A grid on the ground that fades out with the distance from `center`.
    fn ground(&self, center: Vec3) {
        let (x0, y0) = (center.x.round(), center.y.round());
        for i in -GRID_CELLS..=GRID_CELLS {
            for j in -GRID_CELLS..GRID_CELLS {
                let (i, j) = (f64::from(i), f64::from(j));
                let distance = i.hypot(j + 0.5) / f64::from(GRID_CELLS);
                if distance >= 1.0 {
                    continue;
                }
                let color = theme::TEXT_WEAK.gamma_multiply(0.5 * (1.0 - distance) as f32);
                let across = |along: f64| vec3(x0 + i, y0 + along, 0.0);
                let along = |across: f64| vec3(x0 + across, y0 + i, 0.0);
                self.line(across(j), across(j + 1.0), 1.0, color);
                self.line(along(j), along(j + 1.0), 1.0, color);
            }
        }
        // The world axes at the origin, x red, y green and z blue.
        self.line(Vec3::ZERO, vec3(1.0, 0.0, 0.0), 3.0, theme::BAD);
        self.line(Vec3::ZERO, vec3(0.0, 1.0, 0.0), 3.0, theme::GOOD);
        self.line(Vec3::ZERO, UP, 3.0, theme::ACCENT);
    }

    fn quadcopter(&self, pose: &Pose) {
        let at = |body: Vec3| pose.position + pose.attitude.rotate_vec(body);
        let arm = pose.arm_length;
        let offset = arm * std::f64::consts::FRAC_1_SQRT_2;

        // The pole and the cross show the height and the point below.
        let ground = vec3(pose.position.x, pose.position.y, 0.0);
        let size = arm * 0.5;
        self.line(ground, pose.position, 1.0, theme::TEXT_WEAK);
        for half in [vec3(size, 0.0, 0.0), vec3(0.0, size, 0.0)] {
            self.line(ground - half, ground + half, 2.0, theme::TEXT_WEAK);
        }

        for (x, y) in [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            // The front rotors have their own color.
            let color = if x > 0.0 { theme::WARN } else { theme::ACCENT };
            let hub = vec3(x * offset, y * offset, 0.0);
            self.line(at(Vec3::ZERO), at(hub), 4.0, theme::TEXT);
            let rim = |step: i32| {
                let angle = f64::from(step) * std::f64::consts::TAU / 24.0;
                at(hub + vec3(angle.cos(), angle.sin(), 0.0) * (arm * 0.55))
            };
            for step in 0..24 {
                self.line(rim(step), rim(step + 1), 2.5, color);
            }
        }
        self.line(
            at(Vec3::ZERO),
            at(vec3(arm * 0.8, 0.0, 0.0)),
            4.0,
            theme::WARN,
        );
    }
}

/// Where one quadcopter is, taken from its recorded outputs.
struct Pose {
    position: Vec3,
    velocity: Vec3,
    attitude: Quaternion,
    arm_length: f64,
    path: Vec<Vec3>,
}

fn pose(driver: &LiveDriver, node: usize, arm_length: f64) -> Option<Pose> {
    let vector = |port| {
        driver
            .history_of(node, port)
            .map(|(_, signal)| signal.vec3())
            .filter(|value| value.is_finite())
    };
    let path: Vec<Vec3> = vector(Quadcopter::OUT_POSITION).collect();
    Some(Pose {
        position: *path.last()?,
        velocity: vector(Quadcopter::OUT_VELOCITY).last()?,
        attitude: driver
            .history_of(node, Quadcopter::OUT_ATTITUDE)
            .map(|(_, signal)| signal.quaternion())
            .filter(|attitude| attitude.is_finite())
            .last()?,
        arm_length,
        path,
    })
}

fn poses(run: &Run, document: &Document) -> Vec<Pose> {
    let Run::Running {
        driver,
        quadcopters,
        ids,
        ..
    } = run
    else {
        return Vec::new();
    };
    quadcopters
        .iter()
        .filter_map(|&node| match document.spec(ids.id_of(node)) {
            Some(NodeSpec::Quadcopter(params)) => pose(driver, node, params.arm_length),
            _ => None,
        })
        .collect()
}

pub struct WorldView {
    pub open: bool,
    fullscreen: bool,
    camera: Camera,
}

impl WorldView {
    pub fn new() -> Self {
        WorldView {
            open: false,
            fullscreen: false,
            // Behind the start position and a little to the side, looking forward.
            camera: Camera {
                target: UP,
                azimuth: 200_f64.to_radians(),
                elevation: 20_f64.to_radians(),
                distance: 3.0,
            },
        }
    }

    /// Shows the window while it is open.
    pub fn show(&mut self, ctx: &egui::Context, run: &Run, document: &Document) {
        if !self.open {
            return;
        }
        let window = egui::ViewportBuilder::default()
            .with_title("World - fei-loop")
            .with_inner_size([1280.0, 800.0]);
        ctx.show_viewport_immediate(
            egui::ViewportId::from_hash_of("world view"),
            window,
            |ui, _| {
                egui::CentralPanel::no_frame().show(ui, |ui| self.draw(ui, run, document));
                let (closed, toggled) = ui.input(|input| {
                    (
                        input.viewport().close_requested(),
                        input.key_pressed(egui::Key::F11),
                    )
                });
                if closed {
                    self.open = false;
                    self.fullscreen = false;
                }
                if toggled {
                    self.fullscreen = !self.fullscreen;
                    let command = egui::ViewportCommand::Fullscreen(self.fullscreen);
                    ui.ctx().send_viewport_cmd(command);
                }
            },
        );
    }

    fn draw(&mut self, ui: &mut egui::Ui, run: &Run, document: &Document) {
        let (response, painter) =
            ui.allocate_painter(ui.available_size(), egui::Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0.0, theme::CANVAS);
        let scroll = ui.input(|input| input.smooth_scroll_delta().y);
        self.camera.orbit(response.drag_delta(), scroll);

        let poses = poses(run, document);
        if let Some(first) = poses.first() {
            self.camera.target = first.position;
        }
        let scene = Scene {
            painter: &painter,
            projection: self.camera.projection(rect),
        };
        scene.ground(self.camera.target);
        for pose in &poses {
            for step in pose.path.windows(2) {
                scene.line(step[0], step[1], 1.5, theme::GOOD);
            }
            scene.quadcopter(pose);
        }
        let text = match poses.first() {
            Some(pose) => format!(
                "altitude {:7.2} m\nspeed    {:7.2} m/s\nx        {:7.2} m\ny        {:7.2} m",
                pose.position.z,
                pose.velocity.length(),
                pose.position.x,
                pose.position.y,
            ),
            None => "No quadcopter is flying.".to_string(),
        };
        let font = egui::FontId::monospace(14.0);
        painter.text(
            rect.min + vec2(16.0, 14.0),
            egui::Align2::LEFT_TOP,
            text,
            font,
            theme::TEXT,
        );
        painter.text(
            pos2(rect.left() + 16.0, rect.bottom() - 12.0),
            egui::Align2::LEFT_BOTTOM,
            "Drag to look around, scroll to zoom, F11 for full screen",
            egui::FontId::proportional(12.0),
            theme::TEXT_WEAK,
        );
    }
}

impl Camera {
    fn orbit(&mut self, drag: egui::Vec2, scroll: f32) {
        self.azimuth -= f64::from(drag.x) * 0.008;
        // Stays above the ground, and off the pole where right and left are undefined.
        self.elevation = (self.elevation + f64::from(drag.y) * 0.008).clamp(0.02, 1.5);
        self.distance = (self.distance * f64::from(-scroll * 0.003).exp()).clamp(0.5, 60.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Behind the origin, looking along x.
    fn projection() -> Projection {
        let camera = Camera {
            target: Vec3::ZERO,
            azimuth: std::f64::consts::PI,
            elevation: 0.0,
            distance: 5.0,
        };
        camera.projection(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)))
    }

    #[test]
    fn target_is_in_the_middle() {
        assert!((projection().screen(Vec3::ZERO) - pos2(400.0, 300.0)).length() < 1e-3);
    }

    #[test]
    fn left_and_up_in_the_world_are_left_and_up_on_screen() {
        let left = projection().screen(vec3(0.0, 1.0, 0.0));
        let up = projection().screen(UP);

        assert!(left.x < 399.0 && (left.y - 300.0).abs() < 1e-3, "{left}");
        assert!(up.y < 299.0 && (up.x - 400.0).abs() < 1e-3, "{up}");
    }

    #[test]
    fn farther_things_look_smaller() {
        let near = projection().screen(vec3(0.0, -1.0, 0.0)).x;
        let far = projection().screen(vec3(5.0, -1.0, 0.0)).x;

        assert!(near > far && far > 400.0, "{near} {far}");
    }

    #[test]
    fn lines_are_cut_off_at_the_camera() {
        let behind = vec3(-10.0, 1.0, 0.0);
        let farther_behind = vec3(-20.0, 1.0, 0.0);
        let ahead = vec3(5.0, 1.0, 0.0);

        assert!(projection().line(behind, farther_behind).is_none());
        for ends in [
            projection().line(behind, ahead),
            projection().line(ahead, behind),
        ] {
            let ends = ends.expect("partly visible");
            assert!(ends.iter().all(|end| end.x < 400.0), "{ends:?}");
        }
    }

    #[test]
    fn camera_stays_above_the_ground() {
        let mut camera = WorldView::new().camera;
        camera.orbit(vec2(0.0, -10_000.0), -10_000.0);
        assert!(camera.elevation > 0.0 && camera.distance <= 60.0);
        camera.orbit(vec2(0.0, 10_000.0), 10_000.0);
        assert!(camera.elevation < 1.55 && camera.distance >= 0.5);
    }
}
