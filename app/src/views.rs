//! The panels that observe the simulation, which are the plots and the plant view.

use eframe::egui::{self, Rect, Stroke, UiBuilder, pos2, vec2};
use egui_plot::{Corner, Legend, Line, Plot};

use fei_loop::driver::LiveDriver;
use fei_loop::nodes::plant::Plant;
use fei_loop::signal::Signal;

use crate::editor::Editor;
use crate::run::{Run, ViewerPlot};
use crate::theme;

/// Which Viewer the plot panel shows.
#[derive(Clone, Copy, PartialEq)]
pub enum View {
    All,
    One(usize),
}

const GAP: f32 = 8.0;
/// Plots only stack while each keeps this height. After that they go side by side.
const MIN_PLOT_HEIGHT: f32 = 150.0;

/// Draws the plots into the space the panel has. The plots adapt to the panel and never the
/// other way around, so adding a Viewer can't push the editor away.
pub fn plots(ui: &mut egui::Ui, run: &Run, editor: &Editor, view: &mut View) {
    let Run::Running { driver, plots, .. } = run else {
        problems(ui, run);
        return;
    };
    if plots.is_empty() {
        hint(ui, "Add a Viewer and wire signals into it to plot them.");
        return;
    }

    if let View::One(index) = *view
        && index >= plots.len()
    {
        *view = View::All;
    }
    if plots.len() > 1 {
        egui::ScrollArea::horizontal()
            .id_salt("viewer tabs")
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.selectable_value(view, View::All, "All");
                    for index in 0..plots.len() {
                        let name = format!("Viewer {}", index + 1);
                        ui.selectable_value(view, View::One(index), name);
                    }
                });
            });
    }

    let shown: Vec<usize> = match *view {
        View::All => (0..plots.len()).collect(),
        View::One(index) => vec![index],
    };
    let area = ui.available_rect_before_wrap();
    for (rect, index) in tiles(area, shown.len()).into_iter().zip(shown) {
        // A child of its own takes no space in the panel, whatever size its content has.
        let mut tile = ui.new_child(UiBuilder::new().id_salt(("plot", index)).max_rect(rect));
        tile.set_clip_rect(rect.intersect(ui.clip_rect()));
        let title = (plots.len() > 1).then(|| format!("Viewer {}", index + 1));
        plot(&mut tile, driver, &plots[index], index, title, editor);
    }
    ui.allocate_rect(area, egui::Sense::hover());
}

/// Splits `area` into `count` equal tiles, filled column by column.
fn tiles(area: Rect, count: usize) -> Vec<Rect> {
    if count == 0 {
        return Vec::new();
    }
    let fitting = ((area.height() + GAP) / (MIN_PLOT_HEIGHT + GAP)).floor() as usize;
    let rows = fitting.clamp(1, count);
    let columns = count.div_ceil(rows);
    let width = (area.width() - GAP * (columns - 1) as f32) / columns as f32;

    (0..count)
        .map(|index| {
            let (column, row) = (index / rows, index % rows);
            // The last column may hold fewer plots, which then share its full height.
            let in_column = rows.min(count - column * rows);
            let height = (area.height() - GAP * (in_column - 1) as f32) / in_column as f32;
            let min = pos2(
                area.left() + column as f32 * (width + GAP),
                area.top() + row as f32 * (height + GAP),
            );
            Rect::from_min_size(min, vec2(width.max(1.0), height.max(1.0)))
        })
        .collect()
}

fn plot(
    ui: &mut egui::Ui,
    driver: &LiveDriver,
    plot: &ViewerPlot,
    index: usize,
    title: Option<String>,
    editor: &Editor,
) {
    let since = driver.time() - plot.window.as_secs_f64();
    let lines: Vec<Line> = plot
        .lines
        .iter()
        .map(|line| {
            let points: Vec<[f64; 2]> = driver
                .history_of(line.node, line.port)
                .filter(|&(time, _)| time >= since)
                .map(|(time, Signal::Scalar(value))| [time, value])
                // egui refuses non-finite points, so never hand it one.
                .filter(|point| point.iter().all(|v| v.is_finite()))
                .collect();
            Line::new(line.label.as_str(), points)
                .color(editor.signal_color(line.source, line.port))
                .width(1.8)
        })
        .collect();

    theme::card().show(ui, |ui| {
        if let Some(title) = title {
            ui.label(theme::caption(&title));
        }
        Plot::new(("viewer", index))
            .height(ui.available_height())
            .legend(
                Legend::default()
                    .position(Corner::RightTop)
                    .background_alpha(0.8),
            )
            .show_background(false)
            .grid_color(theme::BORDER)
            .x_axis_formatter(|mark, _| format!("{} s", mark.value))
            .show(ui, |plot_ui| {
                for line in lines {
                    plot_ui.line(line);
                }
            });
    });
}

/// Why the graph doesn't run, one line per problem.
fn problems(ui: &mut egui::Ui, run: &Run) {
    if let Run::Invalid(errors) = run {
        ui.label(theme::caption("Problems"));
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .show(ui, |ui| {
                for error in errors {
                    ui.horizontal(|ui| {
                        dot(ui, theme::BAD);
                        ui.label(error);
                    });
                }
            });
    }
}

/// Each Plant as a beam rotating by its angle around a pivot. An observer only.
pub fn plant_view(ui: &mut egui::Ui, run: &Run) {
    ui.label(theme::caption("Plant view"));
    let Run::Running { driver, plants, .. } = run else {
        hint(ui, "Not running.");
        return;
    };
    if plants.is_empty() {
        hint(ui, "No Plant in the graph.");
        return;
    }
    egui::ScrollArea::vertical()
        .auto_shrink(false)
        .show(ui, |ui| {
            for (number, &plant) in plants.iter().enumerate() {
                let angle = driver
                    .history_of(plant, Plant::OUT_ANGLE)
                    .last()
                    .map(|(_, Signal::Scalar(angle))| angle)
                    .filter(|angle| angle.is_finite())
                    .unwrap_or(0.0);
                theme::card().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("Plant {}", number + 1));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.monospace(format!("{:.1}°", angle.to_degrees()));
                        });
                    });
                    dial(ui, angle);
                });
            }
        });
}

/// A beam at `angle` radians in a circle with a tick every 30 degrees.
fn dial(ui: &mut egui::Ui, angle: f64) {
    let side = ui.available_width();
    let size = vec2(side, side.min(180.0));
    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let painter = ui.painter_at(rect);
    let center = rect.center();
    let radius = rect.width().min(rect.height()) * 0.5 - 4.0;
    // Screen y points down, so a positive angle turns counterclockwise.
    let direction = |angle: f64| vec2(angle.cos() as f32, -(angle.sin() as f32));

    painter.circle_stroke(center, radius, Stroke::new(1.0, theme::BORDER));
    for step in 0..12 {
        let out = direction(f64::from(step) * std::f64::consts::FRAC_PI_6);
        let length = if step % 3 == 0 { 9.0 } else { 5.0 };
        painter.line_segment(
            [center + out * (radius - length), center + out * radius],
            Stroke::new(1.0, theme::TEXT_WEAK),
        );
    }
    let level = vec2(radius - 14.0, 0.0);
    painter.line_segment(
        [center - level, center + level],
        Stroke::new(1.0, theme::BORDER),
    );
    let tip = direction(angle) * (radius - 14.0);
    painter.line_segment(
        [center - tip, center + tip],
        Stroke::new(4.0, theme::ACCENT),
    );
    // Marks the end that points along the angle, so 0 and 180 degrees look different.
    painter.circle_filled(center + tip, 5.0, theme::ACCENT);
    painter.circle_filled(center, 4.0, theme::TEXT);
}

fn hint(ui: &mut egui::Ui, text: &str) {
    ui.centered_and_justified(|ui| ui.weak(text));
}

/// A small filled circle, inline with text.
pub fn dot(ui: &mut egui::Ui, color: egui::Color32) {
    // As tall as a line of text, so the circle lines up with its middle.
    let height = ui.text_style_height(&egui::TextStyle::Body);
    let (rect, _) = ui.allocate_exact_size(vec2(8.0, height), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(width: f32, height: f32) -> Rect {
        Rect::from_min_size(pos2(10.0, 20.0), vec2(width, height))
    }

    #[test]
    fn tiles_stay_inside_the_area_and_never_overlap() {
        for height in [40.0, 160.0, 320.0, 700.0] {
            let area = area(900.0, height);
            for count in 1..=9 {
                let tiles = tiles(area, count);
                assert_eq!(tiles.len(), count);
                for (i, tile) in tiles.iter().enumerate() {
                    assert!(
                        area.expand(0.01).contains_rect(*tile),
                        "{count} in {height}"
                    );
                    for other in &tiles[i + 1..] {
                        assert!(!tile.shrink(0.01).intersects(*other));
                    }
                }
            }
        }
    }

    #[test]
    fn plots_stack_while_they_fit_and_then_go_side_by_side() {
        let stacked = tiles(area(900.0, 320.0), 2);
        assert_eq!(stacked[0].left(), stacked[1].left());
        let beside = tiles(area(900.0, 200.0), 2);
        assert_eq!(beside[0].top(), beside[1].top());
    }
}
