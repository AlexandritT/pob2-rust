#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
mod import;
mod poe;
mod tabs;
mod tree;
use eframe::egui::*;
use pob_core::{Build, Plan, Stats, game};
use std::{fs, path::PathBuf};
use tree::TreeView;
const GOLD: Color32 = Color32::from_rgb(234, 193, 125);
const MUTED: Color32 = Color32::from_rgb(169, 181, 195);
const PANEL: Color32 = Color32::from_rgb(25, 30, 38);
const INK: Color32 = Color32::from_rgb(13, 17, 23);
const LINE: Color32 = Color32::from_rgb(52, 61, 73);
const TABS: [&str; 7] = [
    "Tree",
    "Skills",
    "Items",
    "Calcs",
    "Configuration",
    "Notes",
    "Import / Export",
];

// Keep slow triggers distinguishable from inactive casts.
fn format_rate(value: f64, decimals: usize) -> String {
    if value > 0. && value < 0.0001 {
        return "<0.0001".into();
    }
    let precision = if value > 0. && value < 0.01 {
        4
    } else {
        decimals
    };
    format!("{value:.precision$}")
}

fn cast_costs(costs: &pob_core::Costs, mut show: impl FnMut(&str, String)) {
    for (label, amount) in [
        ("Mana per cast", costs.mana),
        ("Life per cast", costs.life),
        ("ES per cast", costs.es),
        ("Ward per cast", costs.ward),
        ("Rage per cast", costs.rage),
    ] {
        if amount != 0 {
            show(label, amount.to_string());
        }
    }
    for (label, amount) in [
        ("Mana per cast", costs.mana_percent),
        ("Life per cast", costs.life_percent),
    ] {
        if amount != 0. {
            show(label, format!("{amount}%"));
        }
    }
}

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_inner_size([1340., 840.])
            .with_min_inner_size([990., 640.]),
        ..Default::default()
    };
    eframe::run_native(
        "Path of Building 2 · Rust",
        options,
        Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))),
    )
}

struct App {
    build: Build,
    saved: Option<Build>,
    character: import::State,
    poe: Option<poe::Client>,
    undo: Vec<Build>,
    redo: Vec<Build>,
    stats: Stats,
    path: Option<PathBuf>,
    tab: usize,
    tree: TreeView,
    notice: String,
    import: String,
    gem_search: String,
    monster_search: String,
    gems: Option<Vec<&'static pob_core::Gem>>,
    uniques: Option<Vec<&'static str>>,
    item_search: String,
    paste: String,
    group: usize,
    support: bool,
    history_changed: bool,
}
impl App {
    fn new(ctx: &Context) -> Self {
        let mut style = (*ctx.style()).clone();
        style.visuals = Visuals::dark();
        let v = &mut style.visuals;
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::from_rgb(31, 38, 48);
        v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.noninteractive.fg_stroke.color = Color32::from_rgb(221, 226, 233);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, LINE);
        v.widgets.inactive.bg_fill = LINE;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(39, 47, 58);
        v.widgets.inactive.fg_stroke.color = Color32::from_rgb(219, 226, 237);
        v.widgets.hovered.weak_bg_fill = Color32::from_rgb(61, 72, 85);
        v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, GOLD);
        v.selection.bg_fill = Color32::from_rgb(93, 72, 45);
        v.selection.stroke = Stroke::new(1.0_f32, GOLD);
        style.spacing.item_spacing = vec2(8., 8.);
        style.spacing.button_padding = vec2(10., 6.);
        style.spacing.interact_size.y = 28.;
        style
            .text_styles
            .insert(TextStyle::Body, FontId::proportional(15.));
        style
            .text_styles
            .insert(TextStyle::Button, FontId::proportional(14.));
        style
            .text_styles
            .insert(TextStyle::Small, FontId::proportional(13.));
        style.interaction.tooltip_delay = 0.12;
        ctx.set_style(style);
        let build = Build::default();
        let (poe, character) = match poe::Client::configured() {
            Ok(client) => (client, import::State::Idle),
            Err(message) => (None, import::State::Error(message)),
        };
        let mut app = Self {
            saved: Some(build.clone()),
            character,
            poe,
            undo: vec![],
            redo: vec![],
            stats: build.calculate(),
            tree: TreeView::new(ctx, &build.plan),
            build,
            path: None,
            tab: 0,
            notice: String::new(),
            import: String::new(),
            gem_search: String::new(),
            monster_search: String::new(),
            gems: None,
            uniques: None,
            item_search: String::new(),
            paste: String::new(),
            group: 0,
            support: false,
            history_changed: false,
        };
        if let Some(path) = std::env::args_os().nth(1) {
            app.open(path.into());
        }
        app
    }
    fn confirm(&self) -> bool {
        self.saved.as_ref() == Some(&self.build)
            || rfd::MessageDialog::new()
                .set_title("Unsaved build")
                .set_description("Discard the changes to this build?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }
    fn replace(&mut self, b: Build, path: Option<PathBuf>) {
        if self.confirm() {
            self.load_build(b, path);
        }
    }
    fn load_build(&mut self, b: Build, path: Option<PathBuf>) {
        self.character = Default::default();
        self.import.clear();
        self.build = b;
        self.saved = Some(self.build.clone());
        self.path = path;
        self.tab = 0;
        self.group = self.build.main_skill();
        self.undo.clear();
        self.redo.clear();
        self.tree.home(&self.build.plan);
        self.notice.clear();
        self.history_changed = true;
        self.stats = self.build.calculate();
        self.tree.refresh(&self.build.plan);
    }
    fn open(&mut self, path: PathBuf) {
        match fs::read_to_string(&path) {
            Ok(data)
                if data.trim_start().starts_with('{')
                    || path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("json")) =>
            {
                self.tab = 6;
                self.preview_character(&data);
            }
            Ok(data) => match Build::import(&data) {
                Ok(b) => self.replace(b, Some(path)),
                Err(e) => self.notice = e,
            },
            Err(e) => self.notice = e.to_string(),
        }
    }
    fn save(&mut self) {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| self.build.plan.class().name.clone());
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PoB build", &["xml"])
            .set_file_name(format!("{name}.xml"))
            .save_file()
        else {
            return;
        };
        // Use the exact destination confirmed in the native dialog.
        let save = || -> std::io::Result<()> {
            use std::io::Write;
            let mut file = tempfile::NamedTempFile::new_in(path.parent().unwrap())?;
            file.write_all(self.build.xml().as_bytes())?;
            file.as_file().sync_all()?;
            file.persist(&path)?;
            Ok(())
        };
        match save() {
            Ok(()) => {
                self.path = Some(path);
                self.saved = Some(self.build.clone());
                self.notice = "Saved build".into()
            }
            Err(e) => self.notice = e.to_string(),
        }
    }
    fn history(&mut self, redo: bool) {
        let (src, dst) = if redo {
            (&mut self.redo, &mut self.undo)
        } else {
            (&mut self.undo, &mut self.redo)
        };
        if let Some(b) = src.pop() {
            dst.push(std::mem::replace(&mut self.build, b));
            self.history_changed = true;
        }
    }
    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.label(
                RichText::new("Path of Building 2")
                    .size(19.)
                    .color(GOLD)
                    .strong(),
            );
            ui.separator();
            if ui.button("New").clicked() {
                self.replace(Build::default(), None)
            }
            if ui.button("Open").clicked()
                && let Some(p) = rfd::FileDialog::new()
                    .add_filter("PoB build or PoE character", &["xml", "json", "txt"])
                    .pick_file()
            {
                self.open(p)
            }
            if ui.button("Save as").on_hover_text("Ctrl+S").clicked() {
                self.save()
            }
            ui.separator();
            let mut level = self.build.level();
            ui.label("Level");
            if ui.add(DragValue::new(&mut level).range(1..=100)).changed() {
                self.build.set_level(level)
            }
            let mut class = self.build.plan.class().id;
            ComboBox::from_id_salt("class")
                .width(114.)
                .selected_text(&self.build.plan.class().name)
                .show_ui(ui, |ui| {
                    for c in &game().classes {
                        ui.selectable_value(&mut class, c.id, &c.name);
                    }
                });
            if class != self.build.plan.class().id {
                self.build.plan = Plan::new(class).unwrap();
                self.tree.home(&self.build.plan);
                self.notice =
                    "Class changed and passives reset. Undo restores the previous tree.".into();
            }
            let mut asc = self.build.plan.ascendancy_id();
            ComboBox::from_id_salt("asc")
                .width(163.)
                .selected_text(
                    self.build
                        .plan
                        .ascendancy()
                        .map_or("Ascendancy", |a| a.name.as_str()),
                )
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut asc, 0, "None");
                    for (i, a) in self.build.plan.class().ascendancies.iter().enumerate() {
                        ui.selectable_value(&mut asc, i + 1, &a.name);
                    }
                });
            if asc != self.build.plan.ascendancy_id() {
                if let Err(e) = self.build.plan.select_ascendancy(asc) {
                    self.notice = e
                }
                self.tree.focus_start(&self.build.plan);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .add_enabled(!self.redo.is_empty(), Button::new("Redo"))
                    .clicked()
                {
                    self.history(true)
                }
                if ui
                    .add_enabled(!self.undo.is_empty(), Button::new("Undo"))
                    .clicked()
                {
                    self.history(false)
                }
            });
        });
    }
    fn sidebar(&mut self, ui: &mut Ui) {
        let name = self
            .path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|s| s.to_str())
            .unwrap_or("Untitled build");
        ui.add(
            Label::new(
                RichText::new(format!(
                    "{name}{}",
                    if self.saved.as_ref() != Some(&self.build) {
                        " *"
                    } else {
                        ""
                    }
                ))
                .size(18.),
            )
            .truncate(),
        );
        let points = self.stats.passives;
        let color = |used, max| if used > max { Color32::LIGHT_RED } else { GOLD };
        ui.horizontal(|ui| {
            ui.colored_label(
                color(points.used, points.maximum()),
                format!("{}/{} passives", points.used, points.maximum()),
            );
            ui.colored_label(MUTED, "·");
            ui.colored_label(
                color(points.ascendancy, 8),
                format!("{}/8 ascendancy", points.ascendancy),
            );
        });
        ui.small(format!("Required level {}   ·   {} extra points", points.required_level(), points.extra))
            .on_hover_text("Estimated from the tree and quest rewards. Only the largest weapon set allocation counts toward the total.");
        ui.horizontal(|ui| {
            ui.label("Weapons");
            let mut set = self.build.item_weapon_set();
            for n in 1..=self.stats.weapon_set_count {
                if ui.selectable_value(&mut set, n, n.to_string()).clicked() {
                    self.build.set_item_weapon_set(n);
                }
            }
        });
        if points.sets != [0; 3] || points.converted > 0 {
            let maximum = points.set_maximum();
            let count = if points.sets[2] > 0 {
                3
            } else {
                usize::from(self.stats.weapon_set_count)
            };
            ui.horizontal(|ui| {
                for (index, &used) in points.sets[..count].iter().enumerate() {
                    let label = format!("Set {}  {used}/{maximum}", index + 1);
                    ui.label(RichText::new(label).small().color(color(used, maximum)));
                }
            });
        }
        if self.stats.weapon_set != self.build.item_weapon_set() {
            ui.small(format!(
                "Main skill uses weapon set {}",
                self.stats.weapon_set
            ));
        }
        ui.add_space(4.);
        Grid::new("tabs").spacing([6., 6.]).show(ui, |ui| {
            for (i, tab) in TABS.iter().enumerate() {
                let text = RichText::new(*tab);
                if ui
                    .add_sized(
                        [115., 31.],
                        Button::new(if self.tab == i {
                            text.color(GOLD)
                        } else {
                            text
                        })
                        .selected(i == self.tab),
                    )
                    .clicked()
                {
                    self.tab = i
                }
                if i % 2 == 1 {
                    ui.end_row();
                }
            }
        });
        ui.add_space(6.);
        ui.separator();
        ui.label(RichText::new("Main skill").color(MUTED));
        let skills = self.build.skills();
        let mut main = self.build.main_skill();
        if skills.is_empty() {
            if let Some(hit) = &self.stats.attack {
                ui.label(format!("{}  ·  Level {}  ·  Default", hit.name, hit.level));
            }
            if ui
                .add_sized([ui.available_width(), 30.], Button::new("Add a skill"))
                .clicked()
            {
                self.tab = 1
            }
        } else {
            let title = |i: usize| {
                skills
                    .get(i)
                    .and_then(|s| s.gems.first())
                    .map_or("Empty group", |g| g.name.as_str())
            };
            ComboBox::from_id_salt("main")
                .width(ui.available_width())
                .selected_text(title(main))
                .show_ui(ui, |ui| {
                    for i in 0..skills.len() {
                        ui.selectable_value(&mut main, i, title(i));
                    }
                });
            if main != self.build.main_skill() {
                self.build.select_skill(main)
            }
            if let Some(loading) = skills.get(main).and_then(|s| s.loading) {
                ui.horizontal(|ui| {
                    for (action, label) in [(false, "Fire"), (true, "Load ammunition")] {
                        if ui.selectable_label(loading == action, label).clicked() {
                            self.build.set_loading(main, action);
                        }
                    }
                });
            }
        }
        if let Some(damage) = self.stats.damage_summary()
            && !damage.per_use
            && damage.dot_dps > 0.
        {
            ui.horizontal(|ui| {
                ui.colored_label(GOLD, "Combined DPS");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.strong(format!("{:.2}", damage.combined));
                });
            });
        }
        ui.add_space(6.);
        ui.separator();
        ui.horizontal(|ui| {
            ui.strong("Character");
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui
                    .link(RichText::new("Partial results").color(GOLD))
                    .clicked()
                {
                    self.tab = 3
                }
            });
        });
        let s = &self.stats;
        ui.spacing_mut().interact_size.y = 19.;
        ui.spacing_mut().item_spacing.y = 2.;
        let mut row = |name: &str, value: String, color: Color32| {
            ui.horizontal(|ui| {
                ui.colored_label(color, name);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(value).strong());
                });
            });
        };
        let red = Color32::from_rgb(245, 143, 128);
        let blue = Color32::from_rgb(139, 182, 251);
        for (((name, color), value), required) in [
            ("Strength", red),
            ("Dexterity", Color32::from_rgb(136, 209, 155)),
            ("Intelligence", blue),
        ]
        .into_iter()
        .zip(s.attributes)
        .zip(s.required_attributes)
        {
            if required > value {
                row(name, format!("{value} / {required} req."), red);
            } else {
                row(name, value.to_string(), color)
            }
        }
        if s.tribute != 0 {
            row("Tribute", s.tribute.to_string(), GOLD);
        }
        let pool = |total: i32, available: i32| {
            if total == available {
                total.to_string()
            } else {
                format!("{available} / {total}")
            }
        };
        row("Life", pool(s.life, s.life_reservation.available), red);
        row("Mana", s.mana.to_string(), blue);
        row(
            "Spirit",
            pool(s.spirit, s.spirit_reservation.available),
            if s.spirit_reservation.available < 0 {
                red
            } else {
                GOLD
            },
        );
        row("Energy shield", s.energy_shield.to_string(), blue);
        row("Armour", s.armour.to_string(), MUTED);
        row("Evasion", s.evasion.to_string(), MUTED);
        if s.ward > 0 {
            row("Runic Ward", s.ward.to_string(), MUTED);
        }
        for (name, value) in [
            "Fire resistance",
            "Cold resistance",
            "Lightning resistance",
            "Chaos resistance",
        ]
        .into_iter()
        .zip(s.resistances)
        {
            row(name, format!("{value}%"), MUTED)
        }
        if let Some(hit) = &s.defence.incoming {
            row("Effective HP", format!("{:.0}", hit.ehp), GOLD);
        }
        if let Some(hit) = &s.spell {
            if let Some(dot) = &hit.dot {
                if let Some(duration) = dot.duration {
                    row("Duration", format!("{duration:.3} s"), MUTED);
                }
                row("Skill DoT", format!("{:.2} {}", dot.dps, hit.element), GOLD);
            } else {
                row("Average hit", format!("{:.2}", hit.average_hit), MUTED);
                row("Direct hit DPS", format!("{:.2}", hit.dps), GOLD);
            }
            row("Mana per cast", hit.mana_cost.to_string(), blue);
        } else if let Some(cast) = &s.utility {
            row("Casts per second", format_rate(cast.speed, 2), MUTED);
            if let Some(duration) = cast.duration {
                row("Duration", format!("{duration:.3} s"), GOLD);
            } else if let Some(cd) = cast.cooldown {
                row("Cooldown", format!("{cd:.3} s"), GOLD);
            }
            cast_costs(&cast.costs, |label, amount| row(label, amount, blue));
        } else if let Some(hit) = &s.attack {
            let chance = match &hit.off {
                Some(off) => format!("{:.0}% / {:.0}%", hit.main.hit_chance, off.hit_chance),
                None => format!("{:.0}%", hit.main.hit_chance),
            };
            row("Hit chance", chance, MUTED);
            if hit.crossbow.is_some() {
                row("Sustained shots / s", format_rate(hit.speed, 2), MUTED);
                row("Sustained DPS", format!("{:.2}", hit.dps), GOLD);
            } else {
                row("Attacks per second", format_rate(hit.speed, 2), MUTED);
                row("Direct hit DPS", format!("{:.2}", hit.dps), GOLD);
            }
        } else if let Some(m) = &s.minion {
            row("Minion life", m.life.to_string(), red);
            row("Hit DPS per minion", format!("{:.2}", m.dps), GOLD);
            if !m.periodic.is_empty() {
                let rate = m.periodic_dps();
                row("DoT per minion", format!("{rate:.2}"), GOLD);
            }
        } else if let Some(t) = &s.totem {
            row("Totem life", format!("{:.0}", t.life), red);
            row("Placement DPS", "0.00".into(), GOLD);
        } else if let Some(load) = &s.loading {
            row("Loading DPS", format!("{:.2}", load.dps), GOLD);
        } else {
            row("Direct hit DPS", "Unavailable".into(), GOLD);
        }
        if let Some(full) = &s.full_dps {
            row(
                if full.unavailable.is_empty() {
                    "Full DPS"
                } else {
                    "Partial DPS"
                },
                format!("{:.2}", full.total),
                GOLD,
            );
        }
        ui.separator();
        ui.label(
            RichText::new("See Calcs for details and limits.")
                .small()
                .color(MUTED),
        );
        if !s.omitted.is_empty()
            && ui
                .link(format!("Review {} omitted lines", s.omitted.len()))
                .clicked()
        {
            self.tab = 3
        }
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.confirm() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose)
        }
        let before = self.build.clone();
        self.history_changed = false;
        if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S)) {
            self.save()
        }
        if !ctx.wants_keyboard_input() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z)) {
                self.history(false)
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Y)) {
                self.history(true)
            }
        }
        TopBottomPanel::top("header")
            .exact_height(56.)
            .frame(
                Frame::new()
                    .fill(PANEL)
                    .inner_margin(Margin::symmetric(16, 0)),
            )
            .show(ctx, |ui| self.header(ui));
        TopBottomPanel::bottom("status")
            .exact_height(31.)
            .frame(Frame::new().fill(PANEL).inner_margin(Margin::symmetric(14,0)))
            .show(ctx,|ui|{
                ui.horizontal_centered(|ui|{
                    ui.colored_label(MUTED,format!("Tree {}   ·   Rust preview",game().version.replace('_',".")));
                    ui.separator();
                    if self.notice.is_empty(){
                        let hint=if self.tab==0{
                            "Drag to pan    ·    Scroll to zoom    ·    Click to allocate or refund    ·    Ctrl+F to search"
                        }else{
                            "Ctrl+S to save a copy    ·    Ctrl+Z to undo    ·    Ctrl+Y to redo"
                        };
                        ui.colored_label(MUTED,hint);
                    }else if ui.button("Dismiss").clicked(){
                        self.notice.clear()
                    }else{
                        ui.add(Label::new(RichText::new(&self.notice).color(GOLD)).truncate()).on_hover_text(&self.notice);
                    }
                });
            });
        SidePanel::left("build")
            .exact_width(280.)
            .resizable(false)
            .frame(Frame::new().fill(PANEL).inner_margin(16))
            .show(ctx, |ui| {
                ui.spacing_mut().scroll = style::ScrollStyle::solid();
                ScrollArea::vertical().show(ui, |ui| self.sidebar(ui));
            });
        CentralPanel::default()
            .frame(Frame::new().fill(INK))
            .show(ctx, |ui| {
                if self.tab == 0 {
                    self.tree
                        .draw(ui, &mut self.build.plan, self.stats.weapon_set_count)
                } else {
                    Frame::new().inner_margin(22).show(ui, |ui| {
                        self.tabs(ui);
                    });
                }
            });
        if self.build != before {
            if self.build.plan != before.plan {
                self.build.sync_tree_skills();
                self.tree.refresh(&self.build.plan)
            }
            self.stats = self.build.calculate();
            if !self.history_changed {
                if self.undo.len() >= 100 {
                    self.undo.remove(0);
                }
                self.undo.push(before);
                self.redo.clear();
            }
            ctx.request_repaint();
        }
    }
}
