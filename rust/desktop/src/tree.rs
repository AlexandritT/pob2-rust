use super::*;
use pob_core::{Change, Id, Kind, Node};
use std::collections::HashSet;
include!(concat!(env!("OUT_DIR"), "/sprites.rs"));

pub struct TreeView {
    atlas: TextureHandle,
    art: TextureHandle,
    class: Id,
    center: Vec2,
    zoom: f32,
    attribute: u8,
    allocation: u8,
    query: String,
    matches: Vec<Id>,
    matched: HashSet<Id>,
    current: usize,
    choice: Option<Id>,
    hover: Option<Id>,
    change: Option<Change>,
}
fn pos(n: &Node) -> Vec2 {
    vec2(n.pos[0], n.pos[1])
}
fn radius(n: &Node, scale: f32) -> f32 {
    let r = match n.kind {
        Kind::Start => 50.,
        Kind::Keystone => 65.,
        Kind::Notable => 53.,
        Kind::Socket => 37.,
        Kind::Quest => 48.,
        _ => 35.,
    };
    (r * scale).clamp(2.0, 49.)
}
fn art(ctx: &Context, plan: &Plan) -> TextureHandle {
    ctx.load_texture(
        "Class",
        ColorImage::from_rgba_unmultiplied([512, 512], portrait(&plan.class().name.to_lowercase())),
        Default::default(),
    )
}
impl TreeView {
    pub fn new(ctx: &Context, plan: &Plan) -> Self {
        let atlas = ctx.load_texture(
            "Passives",
            ColorImage::from_rgba_unmultiplied(
                ATLAS,
                include_bytes!(concat!(env!("OUT_DIR"), "/atlas")),
            ),
            Default::default(),
        );
        let mut view = Self {
            atlas,
            art: art(ctx, plan),
            class: plan.class().id,
            center: Vec2::ZERO,
            zoom: 0.2,
            attribute: 1,
            allocation: 0,
            query: String::new(),
            matches: vec![],
            matched: HashSet::new(),
            current: 0,
            choice: None,
            hover: None,
            change: None,
        };
        view.home(plan);
        view
    }
    pub fn home(&mut self, plan: &Plan) {
        self.center = pos(game().node(plan.class().start).unwrap()) * 1.28;
        self.zoom = 0.205;
    }
    pub fn focus_start(&mut self, plan: &Plan) {
        if let Some(id) = plan.ascendancy_start() {
            self.center = pos(game().node(id).unwrap()) * 0.94;
            self.zoom = 0.23
        } else {
            self.home(plan)
        }
    }
    pub fn refresh(&mut self, plan: &Plan) {
        self.choice = None;
        self.hover = None;
        self.change = None;
        self.matches = plan.search(&self.query);
        self.current = 0;
        self.matched = self.matches.iter().copied().collect();
    }
    fn jump(&mut self) {
        if let Some(&id) = self.matches.get(self.current) {
            self.center = pos(game().node(id).unwrap());
            self.zoom = self.zoom.max(0.25);
        }
    }
    pub fn draw(&mut self, ui: &mut Ui, plan: &mut Plan, sets: u8) {
        if self.allocation > sets {
            self.allocation = 0;
            self.hover = None;
        }
        if self.class != plan.class().id {
            self.class = plan.class().id;
            self.art = art(ui.ctx(), plan);
            self.home(plan);
        }
        Frame::new()
            .fill(Color32::from_rgb(20, 25, 32))
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let search = ui.add(
                        TextEdit::singleline(&mut self.query)
                            .hint_text("Search passives or modifiers")
                            .desired_width((ui.available_width() - 665.).clamp(135., 380.)),
                    );
                    if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
                        search.request_focus()
                    }
                    if search.changed() {
                        self.refresh(plan)
                    }
                    let enter = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                    if !self.query.is_empty() {
                        if ui
                            .add_enabled(
                                !self.matches.is_empty(),
                                Button::new(format!("Find ({})", self.matches.len())),
                            )
                            .clicked()
                            || enter
                        {
                            self.jump();
                            self.current = (self.current + 1) % self.matches.len().max(1);
                            if enter {
                                search.request_focus()
                            }
                        }
                        if ui.button("Clear").clicked() {
                            self.query.clear();
                            self.refresh(plan)
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Reset tree").clicked() {
                            let asc = plan.ascendancy_id();
                            *plan = Plan::new(plan.class().id).unwrap();
                            plan.select_ascendancy(asc).unwrap();
                        }
                        if ui.button("Class start").clicked() {
                            self.home(plan)
                        }
                        if plan.ascendancy().is_some() && ui.button("Ascendancy").clicked() {
                            self.focus_start(plan)
                        }
                        let names = ["Shared", "Set I", "Set II", "Set III"];
                        ComboBox::from_id_salt("allocation")
                            .width(84.)
                            .selected_text(names[self.allocation as usize])
                            .show_ui(ui, |ui| {
                                for mode in 0..=sets {
                                    if ui
                                        .selectable_value(
                                            &mut self.allocation,
                                            mode,
                                            names[mode as usize],
                                        )
                                        .changed()
                                    {
                                        self.hover = None;
                                    }
                                }
                            })
                            .response
                            .on_hover_text("Allocate shared or weapon-set passives");
                        ComboBox::from_id_salt("attribute")
                            .width(99.)
                            .selected_text(
                                ["Strength", "Dexterity", "Intelligence"]
                                    [self.attribute as usize - 1],
                            )
                            .show_ui(ui, |ui| {
                                for (i, name) in
                                    ["Strength", "Dexterity", "Intelligence"].iter().enumerate()
                                {
                                    ui.selectable_value(&mut self.attribute, i as u8 + 1, *name);
                                }
                            })
                            .response
                            .on_hover_text("Attribute for newly allocated travel nodes");
                    });
                });
            });
        let (response, p) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        if response.dragged() {
            self.center -= response.drag_delta() / self.zoom
        }
        if let Some(cursor) = response.hover_pos() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            let old = self.zoom;
            self.zoom = (old * (scroll * 0.006).exp()).clamp(0.018, 0.8);
            self.center += (cursor - rect.center()) * (1. / old - 1. / self.zoom);
        }
        let scale = self.zoom;
        let origin = rect.center() - self.center * scale;
        let project = |n: &Node| origin + pos(n) * scale;
        let size = vec2(2840., 2840.) * scale;
        p.image(
            self.art.id(),
            Rect::from_center_size(origin, size),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            Color32::from_white_alpha(208),
        );
        let mut visible = vec![];
        let mut hovered = None;
        let mut nearest = f32::INFINITY;
        let cursor = response.hover_pos();
        for n in &game().nodes {
            let at = project(n);
            if !rect.expand(55.).contains(at) || !plan.visible(n) {
                continue;
            }
            visible.push((n, at));
            if let Some(mouse) = cursor {
                let d = mouse.distance(at);
                if d < nearest && d < radius(n, scale).max(6.) + 2. {
                    nearest = d;
                    hovered = Some(n.id)
                }
            }
        }
        if hovered != self.hover {
            self.hover = hovered;
            self.change = hovered.and_then(|id| plan.preview_in(id, self.allocation))
        }
        let path = match &self.change {
            Some(Change::Allocate(ids) | Change::Refund(ids)) => ids.as_slice(),
            None => &[],
        };
        let accent = if matches!(self.change, Some(Change::Refund(_))) {
            Color32::from_rgb(248, 124, 108)
        } else {
            Color32::from_rgb(110, 220, 216)
        };
        let active = |id| plan.contains(id) || path.contains(&id);
        for n in &game().nodes {
            let a = project(n);
            if !rect.expand(2000. * scale).contains(a) || !plan.visible(n) {
                continue;
            }
            for &id in &n.links {
                if id <= n.id {
                    continue;
                }
                let other = game().node(id).unwrap();
                if n.ascendancy != other.ascendancy || !plan.visible(other) {
                    continue;
                }
                let b = project(other);
                if !rect.intersects(Rect::from_two_pos(a, b)) {
                    continue;
                }
                let selected = active(id) && active(n.id);
                let stroke = if selected {
                    Stroke::new(
                        (scale * 11.).clamp(1.8, 5.),
                        if path.contains(&id) || path.contains(&n.id) {
                            accent
                        } else {
                            GOLD
                        },
                    )
                } else {
                    Stroke::new((scale * 6.).clamp(1., 3.), Color32::from_rgb(92, 84, 68))
                };
                let radius = n
                    .curves
                    .iter()
                    .find(|e| e.0 == id)
                    .map(|e| e.1)
                    .or_else(|| other.curves.iter().find(|e| e.0 == n.id).map(|e| -e.1))
                    .unwrap_or(0.)
                    * scale;
                let delta = b - a;
                let half = delta.length() * 0.5;
                if radius.abs() > half && half > 1. {
                    // Fit the midpoint of the shorter orbit arc from PassiveTree:BuildConnector.
                    let sag = radius.abs() - (radius * radius - half * half).sqrt();
                    let control = a + delta * 0.5 - delta.rot90() * (sag * radius.signum() / half);
                    p.add(epaint::QuadraticBezierShape::from_points_stroke(
                        [a, control, b],
                        false,
                        Color32::TRANSPARENT,
                        stroke,
                    ));
                } else {
                    p.line_segment([a, b], stroke);
                }
            }
        }
        for (n, at) in visible {
            let r = radius(n, scale);
            let allocated = plan.contains(n.id);
            let mark = self.matched.contains(&n.id);
            let color = if self.hover == Some(n.id) || path.contains(&n.id) {
                accent
            } else if allocated && plan.allocation_mode(n.id) > 0 {
                match plan.allocation_mode(n.id) {
                    1 => Color32::from_rgb(102, 202, 239),
                    2 => Color32::from_rgb(247, 139, 119),
                    _ => Color32::from_rgb(177, 154, 241),
                }
            } else if allocated || mark {
                GOLD
            } else if matches!(n.kind, Kind::Notable | Kind::Keystone) {
                Color32::from_rgb(181, 150, 99)
            } else {
                Color32::from_rgb(121, 115, 95)
            };
            if mark {
                p.circle_stroke(at, r + 5., Stroke::new(2.0_f32, GOLD));
            }
            let bold = allocated || mark || path.contains(&n.id);
            p.circle(
                at,
                r,
                INK,
                Stroke::new(if bold { 2.4_f32 } else { 1.2 }, color),
            );
            if n.kind == Kind::Start {
                p.circle_stroke(at, r + 4., Stroke::new(1.5_f32, GOLD));
                p.circle_filled(at, r * 0.45, GOLD);
            } else if n.kind == Kind::Quest {
                let symbol = n
                    .variants
                    .iter()
                    .position(|(id, _)| Some(*id) == plan.variant(n.id))
                    .map_or_else(
                        || if allocated { "✓" } else { "+" }.to_owned(),
                        |i| (i + 1).to_string(),
                    );
                p.text(
                    at,
                    Align2::CENTER_CENTER,
                    symbol,
                    FontId::proportional(r * 1.35),
                    color,
                );
            } else if r >= 4.
                && let Some([x, y, w, h]) = plan.effect(n).icon
            {
                let uv =
                    |x: u32, y: u32| pos2(x as f32 / ATLAS[0] as f32, y as f32 / ATLAS[1] as f32);
                let tint = if bold {
                    255
                } else if self.query.is_empty() {
                    184
                } else {
                    95
                };
                let bounds = Rect::from_center_size(at, Vec2::splat(2. * (r - 1.)));
                let tile = Rect::from_min_max(uv(x, y), uv(x + w, y + h));
                p.add(
                    epaint::RectShape::filled(bounds, r, Color32::from_gray(tint))
                        .with_texture(self.atlas.id(), tile),
                );
            }
        }
        if let Some(id) = hovered {
            let n = game().node(id).unwrap();
            let effect = plan.effect(n);
            let clicked = response.clicked();
            response
                .on_hover_cursor(CursorIcon::PointingHand)
                .on_hover_ui_at_pointer(|ui| {
                    ui.set_max_width(330.);
                    ui.label(RichText::new(&effect.name).color(GOLD).size(18.));
                    if game()
                        .node(id)
                        .is_some_and(|node| node.kind == Kind::Socket)
                    {
                        ui.small(format!("Socket {id} · Assign a jewel in Items"));
                    }
                    if n.kind == Kind::Quest {
                        ui.small("Quest reward · Costs no passive points");
                    }
                    let mode = plan.allocation_mode(id);
                    if mode > 0 {
                        ui.strong(format!("Weapon set {mode}"));
                    }
                    for line in &effect.stats {
                        ui.label(line);
                    }
                    if !n.variants.is_empty() && self.change.is_some() {
                        ui.separator();
                        ui.colored_label(
                            GOLD,
                            if plan.contains(id) {
                                "Change choice or refund"
                            } else {
                                "Choose an effect"
                            },
                        );
                    } else if let Some(change) = &self.change {
                        ui.separator();
                        let action = if matches!(change, Change::Allocate(_)) {
                            "Allocate"
                        } else {
                            "Refund"
                        };
                        ui.colored_label(
                            accent,
                            format!(
                                "{action} {}",
                                if n.kind == Kind::Quest {
                                    "quest reward".into()
                                } else {
                                    format!(
                                        "{} point{}",
                                        path.len(),
                                        if path.len() == 1 { "" } else { "s" }
                                    )
                                }
                            ),
                        );
                    }
                });
            if clicked && self.change.is_some() {
                if n.variants.is_empty() {
                    plan.toggle_in(id, self.attribute, self.allocation).unwrap();
                } else {
                    self.choice = Some(id);
                }
            }
        }
        if let Some(id) = self.choice {
            let node = game().node(id).unwrap();
            let modal = Modal::new("Choose passive effect".into()).show(ui.ctx(), |ui| {
                ui.set_width(390.);
                ui.heading(node.base_name());
                let has_branch = plan.allocated().any(|child| {
                    game().node(child).and_then(|n| n.requires_variant)
                        .is_some_and(|(parent, _)| parent == id)
                });
                if has_branch {
                    ui.label("Changing Warband refunds its branch and removes its skill. Linked supports are saved.");
                }
                ScrollArea::vertical().max_height(370.).show(ui, |ui| {
                    for (key, effect) in &node.variants {
                        ui.separator();
                        let selected = plan.variant(id) == Some(*key);
                        let label=if node.variants.iter().any(|(other,v)|other!=key && v.name==effect.name) {
                            effect.stats.iter().find_map(|s|s.strip_prefix("Grants Skill: ")).unwrap_or(&effect.name)
                        }else{&effect.name};
                        let name = RichText::new(label).color(GOLD).strong();
                        if ui.selectable_label(selected, name).clicked() {
                            if !plan.contains(id) {
                                plan.toggle(id, self.attribute).unwrap();
                            }
                            plan.choose_variant(id, *key).unwrap();
                            self.choice = None;
                        }
                        for line in &effect.stats {
                            ui.label(line);
                        }
                    }
                });
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button("Cancel").clicked() {
                        self.choice = None;
                    }
                    if plan.contains(id) && ui.button("Refund passive").clicked() {
                        plan.toggle(id, self.attribute).unwrap();
                        self.choice = None;
                    }
                });
            });
            if modal.should_close() {
                self.choice = None;
            }
        }
    }
}
