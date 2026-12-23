//! fei-loop desktop app: a node editor with live plots.
//!
//! The editor changes the core document. After every structural edit the document is built,
//! validated and run in a fresh engine. Every Viewer node gets one plot, with one line per
//! wire into it. This file holds the window, which is the menus, the toolbar and the panels.

mod demo;
mod editor;
mod file_dialog;
mod params;
mod run;
mod theme;
mod views;
mod world;

use std::path::{Path, PathBuf};
use std::time::Instant;

use eframe::egui::{self, Key, KeyboardShortcut, Modifiers};

use fei_loop::document::Document;
use fei_loop::file;
use fei_loop::node::ParamChange;

use editor::{Changes, Editor, NODE_GROUPS};
use file_dialog::{FileDialog, Outcome, Purpose};
use run::Run;
use views::View;
use world::WorldView;

fn main() -> eframe::Result {
    eframe::run_native(
        "fei-loop",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_inner_size([1280.0, 800.0])
                .with_min_inner_size([800.0, 500.0]),
            ..Default::default()
        },
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            // Ctrl with plus and minus zooms the graph here, not the whole interface.
            cc.egui_ctx
                .options_mut(|options| options.zoom_with_keyboard = false);
            Ok(Box::new(FeiLoopApp::new()))
        }),
    )
}

const NEW: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::N);
const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const QUIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Q);
const ZOOM_IN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Plus);
/// The same key as plus on many layouts, without shift.
const ZOOM_IN_EQUALS: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Equals);
const ZOOM_OUT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Minus);
const FIT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Num0);

const ZOOM_STEP: f32 = 1.25;

/// What a menu entry or shortcut asks for.
#[derive(Clone, Copy, PartialEq)]
enum Command {
    New,
    Open,
    Save,
    SaveAs,
    Quit,
    ZoomIn,
    ZoomOut,
    Fit,
}

impl Command {
    /// Whether the current graph is gone afterwards, so unsaved changes would be lost.
    fn discards_graph(self) -> bool {
        matches!(self, Command::New | Command::Open | Command::Quit)
    }
}

/// The outcome of the last file action, shown in the status bar.
struct Message {
    text: String,
    is_error: bool,
}

/// Which panels around the editor are open.
struct Panels {
    nodes: bool,
    plots: bool,
    plant: bool,
}

struct FeiLoopApp {
    editor: Editor,
    run: Run,
    view: View,
    panels: Panels,
    world: WorldView,
    /// The graph's file, or `None` before it is saved for the first time.
    path: Option<PathBuf>,
    /// The document as it is in the file, to tell whether there are unsaved changes.
    saved: Document,
    dialog: Option<FileDialog>,
    /// A command waiting for the user to decide about unsaved changes.
    confirming: Option<Command>,
    /// A command to continue with once the graph is saved.
    after_save: Option<Command>,
    message: Option<Message>,
    /// Set when the window may close without asking again.
    quitting: bool,
    window_title: String,
    last_frame: Instant,
}

impl FeiLoopApp {
    fn new() -> Self {
        let editor = Editor::new(demo::closed_loop());
        FeiLoopApp {
            run: Run::start(editor.document()),
            saved: editor.document().clone(),
            editor,
            view: View::All,
            panels: Panels {
                nodes: true,
                plots: true,
                plant: true,
            },
            world: WorldView::new(),
            path: None,
            dialog: None,
            confirming: None,
            after_save: None,
            message: None,
            quitting: false,
            window_title: String::new(),
            last_frame: Instant::now(),
        }
    }

    fn restart(&mut self) {
        self.run = Run::start(self.editor.document());
    }

    /// Structural edits rebuild. Parameter edits go live into the running engine, unless a
    /// node asks for a restart.
    fn handle(&mut self, changes: Changes) {
        let mut restart = changes.structural;
        for (id, spec) in &changes.params {
            match &mut self.run {
                Run::Running { driver, ids, .. } => match ids.position_of(*id) {
                    Some(position) => {
                        restart |= driver.set_params(position, spec) == ParamChange::NeedsRestart;
                    }
                    None => restart = true,
                },
                // Nothing runs, so rebuilding just refreshes the errors.
                Run::Invalid(_) => restart = true,
            }
        }
        if restart {
            self.restart();
        }
    }

    fn has_unsaved_changes(&self) -> bool {
        self.saved != *self.editor.document()
    }

    fn file_name(&self) -> String {
        self.path
            .as_deref()
            .and_then(Path::file_name)
            .map_or("Untitled".to_string(), |name| {
                name.to_string_lossy().into_owned()
            })
    }

    /// Runs `command`, or asks first if it would lose unsaved changes.
    fn request(&mut self, command: Command, ctx: &egui::Context) {
        if command.discards_graph() && self.has_unsaved_changes() {
            self.confirming = Some(command);
        } else {
            self.execute(command, ctx);
        }
    }

    fn execute(&mut self, command: Command, ctx: &egui::Context) {
        match command {
            Command::New => {
                self.show_document(Document::new(), None);
                self.message = None;
            }
            Command::Open => {
                self.dialog = Some(FileDialog::new(Purpose::Open, self.path.as_deref()));
            }
            Command::Save => match self.path.clone() {
                Some(path) => self.save(path, ctx),
                None => self.execute(Command::SaveAs, ctx),
            },
            Command::SaveAs => {
                self.dialog = Some(FileDialog::new(Purpose::Save, self.path.as_deref()));
            }
            Command::Quit => {
                self.quitting = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            Command::ZoomIn => self.editor.zoom(ZOOM_STEP),
            Command::ZoomOut => self.editor.zoom(1.0 / ZOOM_STEP),
            Command::Fit => self.editor.fit(),
        }
    }

    fn show_document(&mut self, document: Document, path: Option<PathBuf>) {
        let wires = self.editor.wires;
        self.editor = Editor::new(document);
        self.editor.wires = wires;
        self.saved = self.editor.document().clone();
        self.path = path;
        self.restart();
    }

    fn save(&mut self, path: PathBuf, ctx: &egui::Context) {
        let after = self.after_save.take();
        match std::fs::write(&path, file::save(self.editor.document())) {
            Ok(()) => {
                self.inform(format!("Saved {}", path.display()));
                self.path = Some(path);
                self.saved = self.editor.document().clone();
                if let Some(command) = after {
                    self.execute(command, ctx);
                }
            }
            Err(error) => self.fail(format!("Could not save {}, {error}", path.display())),
        }
    }

    /// Replaces the graph with the file's, or leaves everything as it was on any error.
    fn load(&mut self, path: PathBuf) {
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => return self.fail(format!("Could not read the file, {error}")),
        };
        match file::load(&text) {
            Ok(document) => {
                self.inform(format!("Opened {}", path.display()));
                self.show_document(document, Some(path));
            }
            Err(error) => self.fail(format!("Could not open {}, {error}", path.display())),
        }
    }

    fn inform(&mut self, text: String) {
        self.message = Some(Message {
            text,
            is_error: false,
        });
    }

    fn fail(&mut self, text: String) {
        self.message = Some(Message {
            text,
            is_error: true,
        });
    }

    /// The command of a pressed shortcut. None while a dialog is open.
    fn shortcut(&self, ctx: &egui::Context) -> Option<Command> {
        if self.dialog.is_some() || self.confirming.is_some() {
            return None;
        }
        // Save as comes before Save, which would match with shift held as well.
        let shortcuts = [
            (NEW, Command::New),
            (OPEN, Command::Open),
            (SAVE_AS, Command::SaveAs),
            (SAVE, Command::Save),
            (QUIT, Command::Quit),
            (ZOOM_IN, Command::ZoomIn),
            (ZOOM_IN_EQUALS, Command::ZoomIn),
            (ZOOM_OUT, Command::ZoomOut),
            (FIT, Command::Fit),
        ];
        ctx.input_mut(|input| {
            shortcuts
                .iter()
                .find(|(shortcut, _)| input.consume_shortcut(shortcut))
                .map(|&(_, command)| command)
        })
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) -> Option<Command> {
        let mut command = None;
        let mut entry = |ui: &mut egui::Ui, text: &str, shortcut: &KeyboardShortcut, chosen| {
            let shortcut = ui.ctx().format_shortcut(shortcut);
            if ui
                .add(egui::Button::new(text).shortcut_text(shortcut))
                .clicked()
            {
                command = Some(chosen);
            }
        };
        egui::MenuBar::new().ui(ui, |ui| {
            ui.menu_button("File", |ui| {
                ui.set_min_width(190.0);
                entry(ui, "New", &NEW, Command::New);
                entry(ui, "Open…", &OPEN, Command::Open);
                ui.separator();
                entry(ui, "Save", &SAVE, Command::Save);
                entry(ui, "Save As…", &SAVE_AS, Command::SaveAs);
                ui.separator();
                entry(ui, "Quit", &QUIT, Command::Quit);
            });
            ui.menu_button("View", |ui| {
                ui.set_min_width(190.0);
                entry(ui, "Zoom In", &ZOOM_IN, Command::ZoomIn);
                entry(ui, "Zoom Out", &ZOOM_OUT, Command::ZoomOut);
                entry(ui, "Fit Graph", &FIT, Command::Fit);
                ui.separator();
                ui.checkbox(&mut self.panels.nodes, "Node library");
                ui.checkbox(&mut self.panels.plots, "Plots");
                ui.checkbox(&mut self.panels.plant, "Plant view");
                ui.checkbox(&mut self.world.open, "World window");
                ui.separator();
                ui.checkbox(&mut self.editor.wires.right_angles, "Right-angle wires");
                ui.checkbox(&mut self.editor.wires.above_nodes, "Wires above nodes");
            });
            ui.menu_button("Help", |ui| {
                ui.set_min_width(280.0);
                for (action, how) in [
                    ("Add a node", "Right-click the canvas"),
                    ("Remove a node", "Right-click the node"),
                    ("Connect", "Drag from pin to pin"),
                    ("Pan", "Drag the canvas or scroll"),
                    ("Zoom", "Ctrl + scroll"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(action);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.weak(how);
                        });
                    });
                }
            });
        });
        command
    }

    /// Run controls on the left, and the zoom on the right.
    fn toolbar(&mut self, ui: &mut egui::Ui) -> Option<Command> {
        let mut restart = false;
        let mut command = None;
        ui.horizontal(|ui| {
            // The same height with and without the run buttons, so the panels stay put.
            ui.set_min_height(26.0);
            match &mut self.run {
                Run::Running { driver, .. } => {
                    let label = if driver.is_paused() {
                        "▶ Resume"
                    } else {
                        "⏸ Pause"
                    };
                    let size = egui::vec2(88.0, 26.0);
                    if ui.add_sized(size, egui::Button::new(label)).clicked() {
                        if driver.is_paused() {
                            driver.resume();
                        } else {
                            driver.pause();
                        }
                    }
                    restart = ui.add_sized(size, egui::Button::new("⏮ Restart")).clicked();
                    ui.add_space(8.0);
                    let (color, state) = if driver.diverged_at().is_some() {
                        (theme::BAD, "Diverged")
                    } else if driver.is_paused() {
                        (theme::WARN, "Paused")
                    } else {
                        (theme::GOOD, "Running")
                    };
                    views::dot(ui, color);
                    ui.label(state);
                    ui.monospace(format!("{:8.2} s", driver.time()));
                }
                Run::Invalid(_) => {
                    views::dot(ui, theme::BAD);
                    ui.label("Not running, the graph is invalid");
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Fit").on_hover_text("Show all nodes").clicked() {
                    command = Some(Command::Fit);
                }
                if ui.button("+").on_hover_text("Zoom in").clicked() {
                    command = Some(Command::ZoomIn);
                }
                let percent = format!("{:.0}%", self.editor.scale() * 100.0);
                ui.add_sized([42.0, 22.0], egui::Label::new(percent));
                if ui.button("−").on_hover_text("Zoom out").clicked() {
                    command = Some(Command::ZoomOut);
                }
                ui.separator();
                ui.toggle_value(&mut self.world.open, "World")
                    .on_hover_text("Show the quadcopter in a window of its own");
            });
        });
        if restart {
            self.restart();
        }
        command
    }

    /// One line, so messages of any length never move the panels.
    fn status_bar(&self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let document = self.editor.document();
                ui.weak(format!("Step {} ms", run::DT * 1000.0));
                ui.separator();
                ui.weak(format!("{} wires", document.wires().len()));
                ui.separator();
                ui.weak(format!("{} nodes", document.node_ids().count()));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    let (text, color) = self.status();
                    ui.add(egui::Label::new(egui::RichText::new(text).color(color)).truncate());
                });
            });
        });
    }

    /// The most important thing to say right now, with its color.
    fn status(&self) -> (String, egui::Color32) {
        if let Some(message) = self.message.as_ref().filter(|message| message.is_error) {
            return (message.text.clone(), theme::BAD);
        }
        match &self.run {
            Run::Invalid(errors) => {
                let first = errors.first().map_or("", String::as_str);
                let more = match errors.len() {
                    0 | 1 => String::new(),
                    count => format!(" (and {} more)", count - 1),
                };
                (format!("{first}{more}"), theme::BAD)
            }
            Run::Running { driver, .. } => match (driver.diverged_at(), &self.message) {
                (Some(time), _) => (
                    format!(
                        "The simulation diverged at t = {time:.2} s, because a value became \
                         infinite. Change the parameters, then restart."
                    ),
                    theme::BAD,
                ),
                (None, Some(message)) => (message.text.clone(), theme::TEXT_WEAK),
                (None, None) => ("Ready".to_string(), theme::TEXT_WEAK),
            },
        }
    }

    /// The node types by group. A click adds one to the middle of the view.
    fn node_library(&mut self, ui: &mut egui::Ui) {
        let mut added = None;
        for (group, names) in NODE_GROUPS {
            ui.label(theme::caption(group));
            for name in *names {
                let (rect, response) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 26.0),
                    egui::Sense::click(),
                );
                let visuals = ui.style().interact(&response);
                let painter = ui.painter_at(rect);
                painter.rect_filled(rect, 4.0, visuals.weak_bg_fill);
                let left = rect.left_center();
                painter.circle_filled(left + egui::vec2(13.0, 0.0), 4.0, editor::type_color(name));
                painter.text(
                    left + egui::vec2(26.0, 0.0),
                    egui::Align2::LEFT_CENTER,
                    name,
                    egui::TextStyle::Button.resolve(ui.style()),
                    theme::TEXT,
                );
                if response.on_hover_text("Click to add").clicked() {
                    added = Some(*name);
                }
            }
            ui.add_space(8.0);
        }
        if let Some(name) = added {
            let changes = self.editor.add_node(name);
            self.handle(changes);
        }
    }

    /// Asks what to do with unsaved changes before a command that would lose them.
    fn confirm_unsaved(&mut self, ctx: &egui::Context) {
        let Some(command) = self.confirming else {
            return;
        };
        let (mut save, mut discard, mut cancel) = (false, false, false);
        let modal = egui::Modal::new(egui::Id::unique("unsaved changes"))
            .frame(theme::dialog(&ctx.global_style()))
            .show(ctx, |ui| {
                ui.set_width(360.0);
                ui.heading("Save changes?");
                ui.label(format!(
                    "{} has changes that are not saved yet.",
                    self.file_name()
                ));
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let button = egui::Button::new("Save").fill(theme::ACCENT.gamma_multiply(0.5));
                    save = ui.add(button).clicked();
                    discard = ui.button("Discard").clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if save {
            self.confirming = None;
            self.after_save = Some(command);
            self.execute(Command::Save, ctx);
        } else if discard {
            self.confirming = None;
            self.execute(command, ctx);
        } else if cancel || modal.should_close() {
            self.confirming = None;
        }
    }

    fn file_dialog(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let purpose = dialog.purpose();
        match dialog.show(ctx) {
            Some(Outcome::Chosen(path)) => {
                self.dialog = None;
                match purpose {
                    Purpose::Open => self.load(path),
                    Purpose::Save => self.save(path, ctx),
                }
            }
            Some(Outcome::Cancelled) => {
                self.dialog = None;
                self.after_save = None;
            }
            None => {}
        }
    }

    /// Keeps the window title current, and asks before the window closes on unsaved changes.
    fn window(&mut self, ctx: &egui::Context) {
        let mark = if self.has_unsaved_changes() { "*" } else { "" };
        let title = format!("{}{mark} - fei-loop", self.file_name());
        if title != self.window_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.window_title = title;
        }
        let closing = ctx.input(|input| input.viewport().close_requested());
        if closing && !self.quitting && self.has_unsaved_changes() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirming = Some(Command::Quit);
        }
    }
}

impl eframe::App for FeiLoopApp {
    // Stepping happens here rather than in ui, because eframe also calls logic while the
    // window is hidden, so the simulation keeps running when minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let now = Instant::now();
        let elapsed = now - self.last_frame;
        self.last_frame = now;

        if let Run::Running { driver, .. } = &mut self.run {
            driver.advance(elapsed);
            if !driver.is_paused() {
                ctx.request_repaint();
            }
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.window(&ctx);
        let mut command = self.shortcut(&ctx);

        let bar = |x, y| {
            egui::Frame::new()
                .fill(theme::PANEL)
                .inner_margin(egui::Margin::symmetric(x, y))
        };
        egui::Panel::top("menu bar")
            .frame(bar(6, 3))
            .show(ui, |ui| command = self.menu_bar(ui).or(command));
        egui::Panel::top("toolbar")
            .frame(bar(10, 6))
            .show(ui, |ui| command = self.toolbar(ui).or(command));
        egui::Panel::bottom("status bar")
            .frame(bar(10, 3))
            .show(ui, |ui| self.status_bar(ui));

        if self.panels.nodes {
            egui::Panel::left("node library")
                .frame(bar(10, 10))
                .resizable(true)
                .default_size(160.0)
                .size_range(120.0..=280.0)
                .show(ui, |ui| {
                    egui::ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(ui, |ui| self.node_library(ui));
                });
        }
        if self.panels.plots {
            // At most 70 % of the height, so the editor always stays usable.
            let max_height = ui.available_height() * 0.7;
            egui::Panel::bottom("plots")
                .frame(bar(8, 8))
                .resizable(true)
                .default_size(280.0)
                .size_range(120.0..=max_height.max(120.0))
                .show(ui, |ui| {
                    views::plots(ui, &self.run, &self.editor, &mut self.view);
                });
        }
        if self.panels.plant {
            egui::Panel::right("plant view")
                .frame(bar(10, 10))
                .resizable(true)
                .default_size(220.0)
                .size_range(160.0..=360.0)
                .show(ui, |ui| views::plant_view(ui, &self.run));
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let changes = self.editor.show(ui);
            self.handle(changes);
        });

        if let Some(command) = command {
            self.request(command, &ctx);
        }
        self.confirm_unsaved(&ctx);
        self.file_dialog(&ctx);
        self.world.show(&ctx, &self.run, self.editor.document());
    }
}
