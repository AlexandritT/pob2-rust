use super::*;
use pob_core::CharacterImport;
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

#[derive(Default)]
pub(super) enum State {
    #[default]
    Idle,
    Waiting {
        message: &'static str,
        result: Receiver<Result<State, String>>,
        _cancel: Sender<()>,
    },
    Select(poe::Account, usize),
    Preview(Box<CharacterImport>, String),
    Error(String),
}

impl State {
    fn request(
        message: &'static str,
        task: impl FnOnce(Receiver<()>) -> Result<Self, String> + Send + 'static,
    ) -> Self {
        let (tx, result) = mpsc::channel();
        let (cancel, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(task(rx));
        });
        Self::Waiting {
            message,
            result,
            _cancel: cancel,
        }
    }
    fn preview(data: CharacterImport) -> Self {
        let b = &data.build;
        let (points, asc) = b.plan.points();
        let counts = format!(
            "{points} passives   ·   {asc} ascendancy points   ·   {} items   ·   {} skill groups",
            b.items().len(),
            b.skills().len()
        );
        Self::Preview(Box::new(data), counts)
    }
    fn poll(&mut self, ctx: &Context) {
        if let Self::Waiting { result, .. } = self {
            match result.try_recv() {
                Ok(value) => *self = value.unwrap_or_else(Self::Error),
                Err(TryRecvError::Disconnected) => {
                    *self = Self::Error("The import stopped unexpectedly.".into())
                }
                Err(TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100))
                }
            }
        }
    }
}

impl App {
    pub(super) fn preview_character(&mut self, data: &str) {
        self.notice.clear();
        self.character = CharacterImport::parse(data)
            .map(State::preview)
            .unwrap_or_else(State::Error);
    }

    fn character_picker(&mut self, ui: &mut Ui) {
        self.character.poll(ui.ctx());
        ui.strong("Path of Exile 2 character");
        match &mut self.character {
            State::Idle | State::Error(_) => {
                if let State::Error(message) = &self.character {
                    ui.colored_label(Color32::LIGHT_RED, message);
                }
                if let Some(client) = &self.poe {
                    if client.local_testing() {
                        ui.colored_label(
                            GOLD,
                            "Local test • Your browser will ask you to authorize Path of Building.",
                        );
                    }
                    if ui.button("Sign in with Path of Exile").clicked() {
                        let client = client.clone();
                        self.character =
                            State::request("Finish sign-in in your browser…", move |cancel| {
                                client.login(cancel).map(|a| State::Select(a, 0))
                            });
                        ui.ctx().request_repaint();
                    }
                    ui.label("Only character access is requested. The session ends after downloading one character.");
                } else {
                    ui.colored_label(GOLD, "Direct sign-in needs a registered Path of Exile app.");
                    ui.label("In this checkout’s original planner, sign in, choose a character and click Copy character JSON. Paste it below or open a JSON file.");
                    ui.label("Using a released version of PoB? Import the tree and items there, then paste the generated build code below.");
                }
            }
            State::Waiting { message, .. } => {
                let message = *message;
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(message);
                    if ui.button("Cancel").clicked() {
                        self.character = State::Idle;
                    }
                });
            }
            State::Select(account, index) => {
                ComboBox::from_id_salt("poe_character")
                    .width(ui.available_width().min(500.))
                    .selected_text(&account.characters[*index].1)
                    .show_ui(ui, |ui| {
                        for (i, (_, label)) in account.characters.iter().enumerate() {
                            ui.selectable_value(index, i, label);
                        }
                    });
                ui.horizontal(|ui| {
                    if ui.button("Download character").clicked() {
                        if let State::Select(account, index) = std::mem::take(&mut self.character) {
                            self.character =
                                State::request("Downloading character…", move |_| {
                                    account.download(index).map(State::preview)
                                });
                            ui.ctx().request_repaint();
                        }
                    } else if ui.button("Sign out").clicked() {
                        self.character = State::Idle;
                    }
                });
            }
            State::Preview(data, counts) => {
                let b = &data.build;
                let class = b
                    .plan
                    .ascendancy()
                    .map_or(&b.plan.class().name, |a| &a.name);
                ui.colored_label(
                    GOLD,
                    format!(
                        "{}   ·   Level {} {}   ·   {}",
                        data.name,
                        b.level(),
                        class,
                        data.league
                    ),
                );
                ui.label(counts.as_str());
                for warning in &data.warnings {
                    ui.colored_label(GOLD, warning);
                }
                ui.label("Review weapon sets in Skills and the default −60% resistance penalty in Configuration.");
                let (open, cancel) = ui
                    .horizontal(|ui| {
                        (
                            ui.button("Open character").clicked(),
                            ui.button("Cancel").clicked(),
                        )
                    })
                    .inner;
                if open && self.confirm() {
                    let State::Preview(data, _) = std::mem::take(&mut self.character) else {
                        unreachable!()
                    };
                    self.load_build(data.build, None);
                    self.saved = None;
                    self.notice = format!("Imported {}. Use Save as to keep a copy.", data.name);
                } else if cancel {
                    self.character = State::Idle;
                }
            }
        }
        ui.label(
            RichText::new("This product isn’t affiliated with or endorsed by Grinding Gear Games.")
                .small()
                .color(MUTED),
        );
    }

    pub(super) fn import_tab(&mut self, ui: &mut Ui) {
        self.character_picker(ui);
        ui.separator();
        if matches!(self.character, State::Idle | State::Error(_)) {
            ui.strong("Import from clipboard or file");
            ScrollArea::vertical()
                .id_salt("import_text")
                .max_height(120.)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add(
                        TextEdit::multiline(&mut self.import)
                            .desired_width(f32::INFINITY)
                            .desired_rows(6)
                            .hint_text("Paste character JSON, a PoB share code or XML here"),
                    );
                });
            ui.horizontal_wrapped(|ui| {
                let json = self.import.trim_start().starts_with('{');
                let label = if json {
                    "Preview character"
                } else {
                    "Import build"
                };
                if ui
                    .add_enabled(!self.import.trim().is_empty(), Button::new(label))
                    .clicked()
                {
                    if json {
                        let data = std::mem::take(&mut self.import);
                        self.preview_character(&data);
                        if matches!(self.character, State::Error(_)) {
                            self.import = data;
                        }
                    } else {
                        match Build::import(&self.import) {
                            Ok(b) => self.replace(b, None),
                            Err(err) => self.character = State::Error(err),
                        }
                    }
                }
                if ui.button("Open build or character…").clicked()
                    && let Some(path) = rfd::FileDialog::new()
                        .add_filter("Character or build", &["json", "xml", "txt"])
                        .pick_file()
                {
                    self.open(path);
                }
                if ui.button("Clear").clicked() {
                    self.import.clear();
                    self.character = State::Idle;
                }
            });
            ui.separator();
        }
        ui.strong("Export current build");
        ui.label("Save a separate copy while checking compatibility with the original planner.");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Copy share code").clicked() {
                ui.ctx().copy_text(self.build.code());
                self.notice = "Share code copied".into()
            }
            if ui.button("Copy XML").clicked() {
                ui.ctx().copy_text(self.build.xml());
                self.notice = "Build XML copied".into()
            }
            if ui.button("Save as").clicked() {
                self.save()
            }
        });
    }
}
