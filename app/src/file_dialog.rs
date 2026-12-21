//! A small dialog for choosing a graph file to open or save.

use std::path::{Path, PathBuf};

use eframe::egui;

use crate::theme;

/// Added to a name that has no `.ron` ending yet.
const EXTENSION: &str = ".fei.ron";

#[derive(Clone, Copy, PartialEq)]
pub enum Purpose {
    Open,
    Save,
}

/// What the user did with the dialog.
pub enum Outcome {
    Chosen(PathBuf),
    Cancelled,
}

struct Entry {
    name: String,
    is_dir: bool,
}

pub struct FileDialog {
    purpose: Purpose,
    dir: PathBuf,
    /// Folders first, then graph files. Read once per folder, not every frame.
    entries: Vec<Entry>,
    name: String,
    error: Option<String>,
    /// Set once the user tried to save over this file, so the next click replaces it.
    replacing: Option<PathBuf>,
    /// Puts the cursor into the name field on the next frame.
    focus_name: bool,
}

impl FileDialog {
    /// Starts in the folder of `current`, or in the working directory without one.
    pub fn new(purpose: Purpose, current: Option<&Path>) -> Self {
        let dir = current
            .and_then(Path::parent)
            .filter(|dir| dir.is_dir())
            .map(Path::to_path_buf)
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("/"));
        let name = match (purpose, current.and_then(Path::file_name)) {
            (Purpose::Open, _) => String::new(),
            (Purpose::Save, Some(name)) => name.to_string_lossy().into_owned(),
            (Purpose::Save, None) => format!("untitled{EXTENSION}"),
        };
        let mut dialog = FileDialog {
            purpose,
            dir: PathBuf::new(),
            entries: Vec::new(),
            name,
            error: None,
            replacing: None,
            focus_name: true,
        };
        dialog.enter(dir);
        dialog
    }

    pub fn purpose(&self) -> Purpose {
        self.purpose
    }

    fn enter(&mut self, dir: PathBuf) {
        match list(&dir) {
            Ok(entries) => {
                self.dir = dir;
                self.entries = entries;
                self.error = None;
                self.replacing = None;
            }
            Err(error) => self.error = Some(format!("Could not open the folder, {error}")),
        }
    }

    /// Draws the dialog. Returns something once the user is done with it.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Outcome> {
        let mut chosen = None;
        let mut cancelled = false;
        let mut enter = None;

        let modal = egui::Modal::new(egui::Id::unique("file dialog"))
            .frame(theme::dialog(&ctx.global_style()))
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.heading(match self.purpose {
                    Purpose::Open => "Open graph",
                    Purpose::Save => "Save graph as",
                });
                ui.horizontal(|ui| {
                    let parent = self.dir.parent();
                    if ui
                        .add_enabled(parent.is_some(), egui::Button::new("Up"))
                        .clicked()
                    {
                        enter = parent.map(Path::to_path_buf);
                    }
                    let dir = egui::RichText::new(self.dir.display().to_string()).weak();
                    ui.add(egui::Label::new(dir).truncate());
                });

                theme::card().inner_margin(4).show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(280.0)
                        .min_scrolled_height(280.0)
                        .auto_shrink(false)
                        .show(ui, |ui| {
                            if self.entries.is_empty() {
                                ui.weak("No folders or graph files here.");
                            }
                            ui.with_layout(
                                egui::Layout::top_down_justified(egui::Align::Min),
                                |ui| {
                                    ui.spacing_mut().item_spacing.y = 1.0;
                                    for entry in &self.entries {
                                        let selected = !entry.is_dir && entry.name == self.name;
                                        let text = if entry.is_dir {
                                            egui::RichText::new(format!("{}/", entry.name))
                                                .color(theme::ACCENT)
                                        } else {
                                            egui::RichText::new(&entry.name)
                                        };
                                        let row = ui.add(
                                            egui::Button::selectable(selected, text).truncate(),
                                        );
                                        if entry.is_dir {
                                            if row.clicked() {
                                                enter = Some(self.dir.join(&entry.name));
                                            }
                                            continue;
                                        }
                                        if row.clicked() {
                                            self.name.clone_from(&entry.name);
                                            self.replacing = None;
                                        }
                                        if row.double_clicked() && self.purpose == Purpose::Open {
                                            chosen = Some(self.dir.join(&entry.name));
                                        }
                                    }
                                },
                            );
                        });
                });

                let mut confirmed =
                    self.purpose == Purpose::Open && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if self.purpose == Purpose::Save {
                    ui.horizontal(|ui| {
                        ui.label("Name");
                        let field = ui.add(
                            egui::TextEdit::singleline(&mut self.name)
                                .desired_width(ui.available_width()),
                        );
                        if std::mem::take(&mut self.focus_name) {
                            field.request_focus();
                        }
                        if field.changed() {
                            self.replacing = None;
                        }
                        confirmed =
                            field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    });
                }
                if let Some(error) = &self.error {
                    ui.colored_label(theme::BAD, error);
                }
                if self.replacing.is_some() {
                    ui.colored_label(theme::WARN, "This file already exists. Replace it?");
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = match (self.purpose, &self.replacing) {
                        (Purpose::Open, _) => "Open",
                        (Purpose::Save, None) => "Save",
                        (Purpose::Save, Some(_)) => "Replace",
                    };
                    let ready = !self.name.trim().is_empty();
                    let button = egui::Button::new(label).fill(theme::ACCENT.gamma_multiply(0.5));
                    confirmed |= ui.add_enabled(ready, button).clicked();
                    cancelled = ui.button("Cancel").clicked();
                });
                if confirmed && !self.name.trim().is_empty() {
                    chosen = self.confirm();
                }
            });

        if let Some(dir) = enter {
            self.enter(dir);
        }
        if let Some(path) = chosen {
            return Some(Outcome::Chosen(path));
        }
        (cancelled || modal.should_close()).then_some(Outcome::Cancelled)
    }

    /// The chosen path, or `None` if an existing file still needs a second click.
    fn confirm(&mut self) -> Option<PathBuf> {
        if self.purpose == Purpose::Open {
            return Some(self.dir.join(&self.name));
        }
        let path = self.dir.join(with_extension(self.name.trim()));
        if path.exists() && self.replacing.as_ref() != Some(&path) {
            self.replacing = Some(path);
            // The field loses focus on Enter, and a second Enter should confirm.
            self.focus_name = true;
            return None;
        }
        Some(path)
    }
}

/// The visible folders and `.ron` files in `dir`, sorted by name.
fn list(dir: &Path) -> std::io::Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = std::fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|entry| Entry {
            name: entry.file_name().to_string_lossy().into_owned(),
            // Follows links, unlike the entry's own file type.
            is_dir: entry.path().is_dir(),
        })
        .filter(|entry| !entry.name.starts_with('.'))
        .filter(|entry| entry.is_dir || entry.name.ends_with(".ron"))
        .collect();
    entries.sort_by_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(entries)
}

fn with_extension(name: &str) -> String {
    if name.ends_with(".ron") {
        name.to_string()
    } else {
        format!("{name}{EXTENSION}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_gets_the_extension_only_when_it_has_none() {
        assert_eq!(with_extension("loop"), "loop.fei.ron");
        assert_eq!(with_extension("loop.fei.ron"), "loop.fei.ron");
        assert_eq!(with_extension("loop.ron"), "loop.ron");
    }
}
