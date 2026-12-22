use super::*;
impl App {
    pub fn tabs(&mut self, ui: &mut Ui) {
        ui.heading(TABS[self.tab]);
        ui.add_space(5.);
        match self.tab {
            1 => self.skills(ui),
            2 => self.items(ui),
            3 => {
                ScrollArea::vertical().show(ui, |ui| {
                    self.calculations(ui);
                    for (label, rows) in [
                        ("Applied modifiers", &self.stats.applied),
                        ("Inactive modifiers", &self.stats.inactive),
                        ("Unapplied or partially supported", &self.stats.omitted),
                    ] {
                        ui.add_space(8.);
                        ui.strong(format!("{label} ({})", rows.len()));
                        for (source, line) in rows {
                            ui.horizontal_wrapped(|ui| {
                                ui.add_sized(
                                    [205., 20.],
                                    Label::new(RichText::new(source).color(MUTED)).truncate(),
                                )
                                .on_hover_text(source);
                                ui.label(line);
                            });
                        }
                    }
                });
            }
            4 => {
                let mut enemy = self.build.enemy().to_owned();
                ui.horizontal(|ui| {
                    ui.label("Enemy");
                    ComboBox::from_id_salt("boss")
                        .selected_text(&enemy)
                        .show_ui(ui, |ui| {
                            for kind in ["None", "Boss", "Pinnacle", "Uber"] {
                                ui.selectable_value(&mut enemy, kind.to_owned(), kind);
                            }
                        });
                });
                if enemy != self.build.enemy() {
                    self.build.set_enemy(&enemy);
                }
                if self.stats.slower_poison > 0. || self.build.pob_poison_rate() {
                    let mut compat = self.build.pob_poison_rate();
                    if ui
                        .checkbox(&mut compat, "PoB compatibility · Ignore slower poison")
                        .on_hover_text(
                            "Matches upstream PoB. The extra poison stack still applies.",
                        )
                        .changed()
                    {
                        self.build.set_pob_poison_rate(compat);
                    }
                }
                ui.label(
                    RichText::new("Imported resistance overrides take precedence.")
                        .color(MUTED)
                        .small(),
                );
                for (index, (label, (life, share))) in ["Spectre", "Totem", "Companion"]
                    .into_iter()
                    .zip(self.stats.defence.allies)
                    .enumerate()
                {
                    if share <= 0. {
                        continue;
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label(format!("{label} life"));
                        let mut n = life as u32;
                        if ui.add(DragValue::new(&mut n)).changed() {
                            self.build.set_ally_life(index, Some(n));
                        }
                        if ui.small_button("Automatic").clicked() {
                            self.build.set_ally_life(index, None);
                        }
                    });
                }
                if let Some(life) = self.stats.spell.as_ref().and_then(|h| h.corpse_life) {
                    ui.horizontal(|ui| {
                        ui.label("Corpse life");
                        let mut n = life as u32;
                        if ui.add(DragValue::new(&mut n).range(1..=u32::MAX)).changed() {
                            self.build.set_corpse_life(Some(n));
                        }
                        if ui.small_button("Use enemy level").clicked() {
                            self.build.set_corpse_life(None);
                        }
                    });
                }
                if let Some((_, summoned)) = self.stats.totem_counts() {
                    ui.horizontal(|ui| {
                        ui.label("Summoned totems");
                        let mut count = summoned as u32;
                        if ui.add(DragValue::new(&mut count)).changed() {
                            self.build.set_summoned_totems(Some(count));
                        }
                        if ui.small_button("Use limit").clicked() {
                            self.build.set_summoned_totems(None);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let mut rage = self.build.rage();
                    ui.label("Rage");
                    if ui.add(DragValue::new(&mut rage)).changed() {
                        self.build.set_rage(rage);
                    }
                    ui.small("Requires a source of Rage");
                });
                if self.stats.minion.as_ref().is_some_and(|m| m.rage.is_some()) {
                    ui.horizontal(|ui| {
                        let mut rage = self.build.minion_rage();
                        ui.label("Minion Rage");
                        if ui.add(DragValue::new(&mut rage)).changed() {
                            self.build.set_minion_rage(rage);
                        }
                    });
                }
                ui.horizontal(|ui| {
                    let mut count = self.stats.minions_in_presence;
                    ui.label("Minions in presence");
                    if ui.add(DragValue::new(&mut count)).changed() {
                        self.build.set_minions_in_presence(Some(count));
                    }
                    if ui
                        .selectable_label(self.build.minions_in_presence().is_none(), "Automatic")
                        .clicked()
                    {
                        self.build.set_minions_in_presence(None);
                    }
                });
                if let Some(limit) = self.stats.whirlwind_limit {
                    ui.horizontal(|ui| {
                        ui.label("Whirlwind stages");
                        let mut stages = self.build.whirlwind_stages().min(limit);
                        if ui
                            .add(DragValue::new(&mut stages).range(1..=limit))
                            .changed()
                        {
                            self.build.set_whirlwind_stages(stages);
                        }
                    });
                    ui.horizontal(|ui| {
                        let mut buffs = self.build.whirlwind_buffs();
                        ui.label("Whirlwind elements");
                        for (label, active) in
                            ["Cold", "Fire", "Lightning"].into_iter().zip(&mut buffs)
                        {
                            ui.checkbox(active, label);
                        }
                        if buffs != self.build.whirlwind_buffs() {
                            self.build.set_whirlwind_buffs(buffs);
                        }
                    });
                }
                ui.collapsing("Warcries", |ui| {
                    ui.horizontal(|ui| {
                        let power=self.build.warcry_power();
                        let mut n=power.unwrap_or_else(|| if self.build.enemy()=="None" {0} else {20});
                        ui.label("Power");
                        if ui.add(DragValue::new(&mut n)).changed() {
                            self.build.set_warcry_power(Some(n));
                        }
                        if ui.add_enabled(power.is_some(),Button::new("Default")).clicked() {
                            self.build.set_warcry_power(None);
                        }
                    });
                    let mut averaged=self.build.average_cooldown();
                    if ui.checkbox(&mut averaged,"Average chance to preserve cooldowns").changed(){
                        self.build.set_average_cooldown(averaged);
                    }
                    let mut ruthless=self.build.ruthless_max_hit();
                    if ui.checkbox(&mut ruthless,"Count only Ruthless blows").on_hover_text("Use maximum stun buildup and count only Ruthless hits in sustained DPS.").changed(){
                        self.build.set_ruthless_max_hit(ruthless);
                    }
                    let mut max=self.build.warcry_max_hit();
                    if ui.checkbox(&mut max,"Calculate a fully empowered hit").changed() {
                        self.build.set_warcry_max_hit(max);
                    }
                    ui.small("Zero power uses the enemy default. Infernal Cry averages its fire damage over time unless a fully empowered hit is selected.");
                });
                ui.collapsing("Enemy debuffs", |ui| {
                    if self.build.condition("EnemyBlinded"){
                        ui.horizontal(|ui|{
                            let mut value=self.build.blind_override();
                            let mut limited=value.is_some();
                            if ui.checkbox(&mut limited,"Limit Blind effect").changed(){
                                value=limited.then_some(100);
                                self.build.set_blind_override(value);
                            }
                            if let Some(mut amount)=value && ui.add(DragValue::new(&mut amount).suffix("%")).changed(){
                                self.build.set_blind_override(Some(amount));
                            }
                        });
                    }
                    if self.build.condition("EnemyArmourBroken") {
                        let mut broken=self.build.armour_break();
                        ui.horizontal(|ui| {
                            ui.label("Armour removed");
                            if ui.add(DragValue::new(&mut broken)).changed(){self.build.set_armour_break(broken);}
                            ui.small("0 uses maximum");
                        });
                    }
                    for (name, default, limit, current, setter) in [
                        (
                            "Shock",
                            20,
                            self.stats.maximum_shock,
                            self.build.enemy_shock(),
                            Build::set_enemy_shock as fn(&mut Build, u32),
                        ),
                        (
                            "Chill",
                            30,
                            self.stats.maximum_chill,
                            self.build.enemy_chill(),
                            Build::set_enemy_chill,
                        ),
                    ] {
                        ui.horizontal(|ui| {
                            let mut enabled = current > 0;
                            if ui.checkbox(&mut enabled, name).changed() {
                                setter(&mut self.build, if enabled { default } else { 0 });
                            }
                            let default = default.min(limit);
                            let mut value = current.clamp(default, limit);
                            if enabled
                                && ui
                                    .add(
                                        DragValue::new(&mut value)
                                            .range(default..=limit)
                                            .suffix("%"),
                                    )
                                    .changed()
                            {
                                setter(&mut self.build, value);
                            }
                            let (mut stacks,cap,set)=if name=="Shock"{
                                (self.stats.shock_stacks,self.stats.maximum_shock_stacks,Build::set_shock_stacks as fn(&mut Build,u32))
                            }else{(self.stats.chill_stacks,self.stats.maximum_chill_stacks,Build::set_chill_stacks as fn(&mut Build,u32))};
                            let suffix=if stacks==1 {" stack"} else {" stacks"};
                            if enabled && cap>1 && ui.add(DragValue::new(&mut stacks).range(1..=cap).suffix(suffix)).changed(){
                                set(&mut self.build,stacks);
                            }
                        });
                    }
                    ui.small(format!("Applied shock  {}% (max {}% per stack)  ·  Chill  {}% (max {}% per stack)",self.stats.shock_effect,self.stats.maximum_shock,self.stats.chill_effect,self.stats.maximum_chill));
                    ui.small("Set ignite, poison or bleed stacks to zero to estimate them from hit rate and duration.");
                    for (name, mut count) in Build::ENEMY_AILMENTS
                        .into_iter()
                        .zip(self.build.enemy_ailment_stacks())
                    {
                        ui.horizontal(|ui| {
                            ui.label(format!("{name} stacks"));
                            if ui.add(DragValue::new(&mut count)).changed() {
                                self.build.set_enemy_ailment_stacks(name, count);
                            }
                        });
                    }
                    if self.stats.applies_critical_weakness {
                        ui.label("This build can apply Critical Weakness. Set the stacks on this enemy.");
                    }
                    let weakness=self.build.critical_weakness();
                    let mut enabled=weakness.is_some();
                    let mut count=weakness.unwrap_or(10);
                    ui.horizontal(|ui|{
                        if ui.checkbox(&mut enabled,"Critical Weakness").changed(){
                            self.build.set_critical_weakness(enabled.then_some(count));
                        }
                        if enabled && ui.add(DragValue::new(&mut count).range(0..=10).suffix(" stacks")).changed(){
                            self.build.set_critical_weakness(Some(count));
                        }
                    });
                    let mut faerie_fire = self.build.faerie_fire_stacks();
                    ui.horizontal(|ui| {
                        ui.label("Faerie Fire stacks").on_hover_text("Each stack grants hits against this enemy 2% of damage as extra damage of a random element.");
                        if ui.add(DragValue::new(&mut faerie_fire).range(0..=10)).changed() {
                            self.build.set_faerie_fire_stacks(faerie_fire);
                        }
                    });
                    let mut recent = self.build.skill_counter("multiplierPoisonAppliedRecently");
                    ui.horizontal(|ui| {
                        ui.label("Poisons applied recently");
                        if ui.add(DragValue::new(&mut recent)).changed() {
                            self.build.set_skill_counter("multiplierPoisonAppliedRecently", recent);
                        }
                        if self.stats.recent_poison_duration > 0. {
                            ui.label(format!("+{:.0}% duration", self.stats.recent_poison_duration));
                        }
                    });
                    let mut stacks = self.build.withered_stacks();
                    ui.horizontal(|ui| {
                        ui.label("Withered stacks");
                        if ui.add(DragValue::new(&mut stacks).range(0..=10)).changed() {
                            self.build.set_withered_stacks(stacks);
                        }
                    });
                    let [fire,cold,lightning]=self.stats.exposure;
                    if self.stats.exposure.iter().any(|&n|n>0.) {
                        ui.label(format!("Exposure   Fire {fire:.0}%   Cold {cold:.0}%   Lightning {lightning:.0}%"));
                    }
                    if stacks > 0 && self.stats.wither_dot == 0. {
                        ui.small("No active Wither source found in this weapon set.");
                    }
                });
                if self.stats.uses_current_mana {
                    let mut current = self.build.current_mana_percent();
                    if ui
                        .add(
                            Slider::new(&mut current, 0..=100)
                                .suffix("%")
                                .text("Current mana"),
                        )
                        .changed()
                    {
                        self.build.set_current_mana_percent(current);
                    }
                }
                if self.stats.gamblesprint {
                    let mut speed = self.build.gamblesprint_speed();
                    if ui
                        .add(
                            Slider::new(&mut speed, 0..=40)
                                .step_by(10.)
                                .suffix("%")
                                .text("Gamblesprint speed"),
                        )
                        .changed()
                    {
                        self.build.set_gamblesprint_speed(speed);
                    }
                }
                if self.stats.has_chance_on_kill {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Recovery on kill");
                        for (mode, label) in [
                            ("MIN", "Minimum"),
                            ("AVERAGE", "Average"),
                            ("MAX", "Maximum"),
                        ] {
                            if ui
                                .selectable_label(self.build.resource_gain_mode() == mode, label)
                                .clicked()
                            {
                                self.build.set_resource_gain_mode(mode);
                            }
                        }
                    });
                }
                ui.collapsing("Incoming hits",|ui|{
                    if self.stats.has_armour_chance {
                        ui.horizontal_wrapped(|ui| {
                            ui.label("Double armour");
                            for (mode,label) in [("MIN","Minimum"),("AVERAGE","Average"),("MAX","Maximum")] {
                                if ui.selectable_label(self.build.armour_calculation_mode()==mode,label).clicked() {
                                    self.build.set_armour_calculation_mode(mode);
                                }
                            }
                        });
                    }
                    if self.stats.uses_current_shield{
                        let mut current=self.build.current_shield_percent();
                        if ui.add(Slider::new(&mut current,1..=150).suffix("%").text("Current energy shield")).changed(){
                            self.build.set_current_shield_percent(current);
                        }
                    }
                    ui.horizontal(|ui| {
                        let mut guard=self.build.guard_amount();
                        ui.label("Guard");
                        if ui.add(DragValue::new(&mut guard)).changed(){self.build.set_guard_amount(guard);}
                    });
                    if self.stats.defence.nightguard>0. {
                        ui.horizontal(|ui| {
                            let mut n=self.build.reserved_nightguard();
                            ui.label("Reserved Nightguard");
                            if ui.add(DragValue::new(&mut n)).changed(){self.build.set_reserved_nightguard(n);}
                        });
                    }
                    let mut recover=self.build.block_recovery_enabled();
                    if ui.checkbox(&mut recover,"Include recovery on block in effective HP").changed(){self.build.set_block_recovery_enabled(recover);}
                    let mut category=self.build.incoming_category().to_owned();
                    ComboBox::from_id_salt("incoming-category").selected_text(if category=="DamageOverTime" {"Damage over time"}else{category.as_str()}).show_ui(ui,|ui|{
                        ui.selectable_value(&mut category,"DamageOverTime".to_owned(),"Damage over time");
                        for kind in Build::INCOMING_CATEGORIES {ui.selectable_value(&mut category,kind.to_string(),kind);}
                    });
                    if category!=self.build.incoming_category(){self.build.set_incoming_category(&category);}
                    if category=="DamageOverTime"{
                        ui.small("Enter damage per second before mitigation. Check net recovery in Calcs.");
                    }else{ui.small("Defaults follow enemy level and boss type. Set a value to zero to remove that damage type.");}
                    if category!="DamageOverTime" { self.enemy_hit_inputs(ui); }
                    Grid::new("incoming-values").show(ui,|ui|{
                        for (i,kind) in Build::DAMAGE_TYPES.iter().enumerate(){
                            let value=self.build.incoming_damage(i);
                            let mut n=value.unwrap_or_else(||self.stats.defence.incoming.as_ref().map(|h|h.incoming[i]).or_else(||self.stats.defence.incoming_dot.as_ref().map(|d|d.incoming[i])).unwrap_or_default() as u32);
                            ui.label(*kind);
                            if ui.add(DragValue::new(&mut n)).changed(){self.build.set_incoming_damage(i,Some(n));}
                            if ui.add_enabled(value.is_some(),Button::new("Default")).clicked(){self.build.set_incoming_damage(i,None);}
                            ui.end_row();
                        }
                    });
                });
                ui.small(format!(
                    "Presence  {:.1} m  ·  Surrounded radius  {:.1} m  ·  {}",
                    self.stats.presence_radius_metres,
                    self.stats.surrounded_radius_metres,
                    if self.stats.surrounded {
                        "Surrounded"
                    } else {
                        "Not surrounded"
                    }
                ));
                ui.horizontal(|ui| {
                    ui.label("Enemy block chance");
                    if let Some(mut block) = self.build.enemy_block_chance() {
                        if ui
                            .add(DragValue::new(&mut block).range(0.0..=100.).suffix("%"))
                            .changed()
                        {
                            self.build.set_enemy_block_chance(block);
                        }
                    } else {
                        ui.label("Invalid value");
                    }
                    if ui.small_button("Reset").clicked() {
                        self.build.set_enemy_block_chance(0.);
                    }
                });
                let mut distance = self.build.distance_units();
                ui.horizontal(|ui| {
                    ui.label("Distance to enemy");
                    if ui
                        .add(
                            DragValue::new(&mut distance)
                                .speed(0.5)
                                .range(0.0..=10000.)
                                .suffix(" units"),
                        )
                        .changed()
                    {
                        self.build.set_enemy_distance(distance);
                    }
                    if ui.small_button("Reset").clicked() {
                        self.build.set_enemy_distance(20);
                    }
                });
                ui.label(
                    RichText::new("10 units equal one metre. Distance affects attack accuracy and range-based bonuses.")
                        .color(MUTED)
                        .small(),
                );
                ui.separator();
                let mut penalty = self.build.penalty();
                ui.horizontal(|ui| {
                    ui.label("Elemental resistance penalty");
                    ComboBox::from_id_salt("penalty")
                        .selected_text(format!("{penalty}%"))
                        .show_ui(ui, |ui| {
                            for p in (0..=6).map(|n| -10 * n) {
                                ui.selectable_value(&mut penalty, p, format!("{p}%"));
                            }
                        });
                });
                if penalty != self.build.penalty() {
                    self.build.set_penalty(penalty)
                }
                ui.separator();
                ui.collapsing("Charges", |ui| {
                    for (i, name) in pob_core::CHARGE_NAMES.into_iter().enumerate() {
                        let original = self.build.charge_setting(i);
                        let (mut enabled, mut count) = original;
                        ui.horizontal(|ui| {
                            ui.add_sized([135., 22.], Checkbox::new(&mut enabled, name));
                            ui.add_enabled_ui(enabled, |ui| {
                                let mut maximum = count.is_none();
                                if ui.checkbox(&mut maximum, "Use maximum").changed() {
                                    count = (!maximum).then_some(self.stats.max_charges[i]);
                                }
                                if let Some(value) = count.as_mut() {
                                    ui.add(
                                        DragValue::new(value).range(0..=self.stats.max_charges[i]),
                                    );
                                }
                            });
                        });
                        if (enabled, count) != original {
                            self.build.set_charges(i, enabled, count);
                        }
                    }
                });
                ScrollArea::vertical().show(ui, |ui| {
                    ui.collapsing("Combo and skill timing", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Random element");
                            let original = self.build.random_element().to_owned();
                            let mut mode = original.as_str();
                            let options = [
                                ("AVERAGE", "Average"),
                                ("FIRE", "Fire"),
                                ("COLD", "Cold"),
                                ("LIGHTNING", "Lightning"),
                            ];
                            ComboBox::from_id_salt("random-element")
                                .selected_text(
                                    options.iter().find(|p| p.0 == mode).map_or(mode, |p| p.1),
                                )
                                .show_ui(ui, |ui| {
                                    for (key, label) in options {
                                        ui.selectable_value(&mut mode, key, label);
                                    }
                                });
                            if mode != original {
                                self.build.set_random_element(mode);
                            }
                        });
                        let mut power = self.build.monster_power();
                        ui.horizontal(|ui| {
                            ui.label("Monster power");
                            if ui
                                .add(DragValue::new(&mut power).range(0.0..=f64::MAX))
                                .changed()
                            {
                                self.build.set_monster_power(power);
                            }
                        });
                        let mut charges = self.build.charm_charges_per_second();
                        ui.horizontal(|ui| {
                            ui.label("Charm charges used per second");
                            if ui
                                .add(
                                    DragValue::new(&mut charges)
                                        .range(0.0..=f64::MAX)
                                        .speed(0.1),
                                )
                                .changed()
                            {
                                self.build.set_charm_charges_per_second(charges);
                            }
                        });
                        let mut demon = self.build.demon_form();
                        if ui
                            .checkbox(&mut demon, "In Demon Form when equipped")
                            .changed()
                        {
                            self.build.set_demon_form(demon);
                        }
                        let mut wait = self.build.wait_for_max_seals();
                        if ui.checkbox(&mut wait, "Wait for maximum seals").changed() {
                            self.build.set_wait_for_max_seals(wait);
                        }
                        for (key, label) in Build::SKILL_COUNTERS {
                            if key == "multiplierPoisonAppliedRecently" {
                                continue; // Shown alongside the enemy's current poison count.
                            }
                            if key == "configBossFaceBroken" && !self.stats.has_facebreaker_damage {
                                continue;
                            }
                            if key == "overrideBuffElusive" && self.stats.elusive_effect.is_none() {
                                continue;
                            }
                            if key == "multiplierWarcryUsedRecently"
                                && !self.build.condition("UsedWarcryRecently")
                            {
                                continue;
                            }
                            if key == "multiplierStunnedRecently"
                                && !self.build.condition("StunnedRecently")
                            {
                                continue;
                            }
                            if key == "enemyMultiplierEnemyPresenceSeconds"
                                && self.stats.attrition.is_none()
                            {
                                continue;
                            }
                            if key == "scavengedPlatingStacks"
                                && self.stats.scavenged_plating.is_none()
                            {
                                continue;
                            }
                            if key == "configResonanceCount" && self.stats.trinity.is_none() {
                                continue;
                            }
                            let mut n = self.build.skill_counter(key);
                            ui.horizontal(|ui| {
                                ui.label(label);
                                if ui.add(DragValue::new(&mut n)).changed() {
                                    self.build.set_skill_counter(key, n);
                                }
                            });
                        }
                    });
                    ui.collapsing("Combat conditions", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for &(key, label) in pob_core::CONDITIONS {
                                if key == "Sprinting" && self.stats.cannot_sprint {
                                    continue;
                                }
                                if key == "InDodgeRoll" && !self.stats.has_dodge_roll_mitigation {
                                    continue;
                                }
                                if key == "AlchemistsGenius" && !self.stats.flasks.can_have_genius {
                                    continue;
                                }
                                if key == "EldritchEmpowermentSacrifice"
                                    && !self.stats.eldritch_empowerment
                                {
                                    continue;
                                }
                                if key == "Elusive" && !self.stats.can_be_elusive {
                                    continue;
                                }
                                if key == "CompanionInPresence" && !self.stats.has_companion {
                                    continue;
                                }
                                let mut enabled = self.build.condition(key);
                                if ui.checkbox(&mut enabled, label).changed() {
                                    self.build.set_condition(key, enabled);
                                }
                            }
                        });
                    });
                    ui.strong("Quest rewards");
                    if self.build.plan.uses_tree_rewards() {
                        ui.label("These rewards are allocated on the passive tree. Search for a reward there to change it.");
                        for id in self.build.plan.allocated() {
                            let node = game().node(id).unwrap();
                            if node.kind == pob_core::Kind::Quest {
                                let effect = self.build.plan.effect(node);
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(&effect.name);
                                    ui.colored_label(MUTED, effect.stats.join(" · "));
                                });
                            }
                        }
                    } else {
                        for q in &game().quests {
                            let mut on = self.build.quest(q);
                            ui.horizontal(|ui| {
                                if ui
                                    .add_sized([260., 28.], Checkbox::new(&mut on, &q.label))
                                    .changed()
                                {
                                    self.build.set_quest(q, on)
                                }
                                ui.colored_label(MUTED, &q.stat);
                            });
                        }
                    }
                });
            }
            5 => {
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_sized(
                        ui.available_size(),
                        TextEdit::multiline(&mut self.build.notes)
                            .hint_text("Leveling steps, upgrades and reminders for this build")
                            .desired_width(f32::INFINITY),
                    );
                });
            }
            6 => {
                ScrollArea::vertical().show(ui, |ui| self.import_tab(ui));
            }
            _ => unreachable!(),
        }
    }
    fn enemy_hit_inputs(&mut self, ui: &mut Ui) {
        use pob_core::EnemyHitInput::*;
        ui.collapsing("Enemy timing, critical hits and penetration",|ui|{
            Grid::new("enemy-hit-options").show(ui,|ui|{
                for (key,label,suffix) in [
                    (TimeMs,"Attack or cast time"," ms"),
                    (CritChance,"Critical hit chance","%"),
                    (CritDamage,"Extra critical damage","%"),
                    (PhysicalOverwhelm,"Physical overwhelm","%"),
                    (FirePen,"Fire penetration","%"),
                    (ColdPen,"Cold penetration","%"),
                    (LightningPen,"Lightning penetration","%"),
                ]{
                    ui.label(label);
                    let explicit=self.build.enemy_hit_override(key).is_some();
                    let mut n=self.build.enemy_hit_value(key) as u32;
                    if ui.add(DragValue::new(&mut n).suffix(suffix)).changed(){
                        self.build.set_enemy_hit_override(key,Some(n));
                    }
                    if ui.add_enabled(explicit,Button::new("Default")).clicked(){
                        self.build.set_enemy_hit_override(key,None);
                    }
                    ui.end_row();
                }
            });
            ui.small("Default follows the encounter. Zero keeps the value at zero when you switch bosses.");
        });
    }
    fn calculations(&self, ui: &mut Ui) {
        let stats = &self.stats;
        let d = &stats.defence;
        let types = ["Physical", "Fire", "Cold", "Lightning", "Chaos"];
        ui.colored_label(GOLD, "Partial calculations");
        ui.label("Only supported bonuses are included. Unsupported conditions, buffs, jewels, minions, other ailments and secondary hits can change these totals.");
        ui.add_space(10.);
        if let Some(full) = &stats.full_dps {
            ui.horizontal_wrapped(|ui| {
                if full.unavailable.is_empty() {
                    ui.colored_label(GOLD, format!("Full DPS  {:.2}", full.total));
                } else {
                    let groups = full
                        .unavailable
                        .iter()
                        .map(|i| (i + 1).to_string())
                        .collect::<Vec<_>>()
                        .join(", ");
                    ui.colored_label(
                        GOLD,
                        format!("Partial DPS  {:.2} · Missing groups {groups}", full.total),
                    );
                }
                ui.label(format!(
                    "Hits  {:.2}     Damage over time  {:.2}     Culling  {:.2}",
                    full.hits, full.dot, full.culling
                ));
            });
            ui.separator();
        }
        ui.columns(2, |columns| {
            let left=&mut columns[0];
            left.strong("Defences and recovery");
            if let Some(count)=stats.smith_notables{
                left.label(format!("Smith’s Masterwork   ·   {count} qualifying notables"));
            }
            Grid::new("recovery").spacing([22.,6.]).show(left, |ui| {
                for (label,value) in [
                    ("Armour",stats.armour.to_string()),
                    ("Evasion",stats.evasion.to_string()),
                    ("Energy shield",if stats.maximum_energy_shield!=stats.energy_shield {format!("{} ({} maximum)",stats.energy_shield,stats.maximum_energy_shield)}else{stats.energy_shield.to_string()}),
                    ("Runic Ward",stats.ward.to_string()),
                    ("Life recovery",format!("{:.1} / s",stats.regeneration[0].net)),
                    ("Mana recovery",format!("{:.1} / s",stats.regeneration[1].net)),
                    ("ES recovery",format!("{:.1} / s",stats.regeneration[2].net)),
                    ("ES recharge",stats.es_recharge.map_or_else(||"Disabled".into(),|v|format!("{v:.1} / s"))),
                    ("Recharge delay",d.recharge_delay.map_or_else(||"Disabled".into(),|v|format!("{v:.2} s"))),
                    ("Ward recovery",format!("{:.1} / s",stats.regeneration[3].net)),
                ] {
                    ui.colored_label(MUTED,label);
                    ui.strong(value);
                    ui.end_row();
                }
            });
            if let Some(rate)=stats.life_recharge{left.label(format!("Life recharge  {rate:.1} / s"));}
            let loot=&stats.loot;
            if loot.rarity!=0. || loot.quantity!=0. || loot.rarity_multiplier!=1. || loot.normal_quantity!=0. || loot.magic_rarity!=0. {
                left.add_space(8.);
                left.strong("Item drops");
                left.label(format!("Rarity  {:+.0}%   ·   Quantity  {:+.0}%",loot.rarity,loot.quantity));
                if loot.magic_rarity!=0. {left.label(format!("Rarity from magic enemies  {:+.0}%",loot.magic_rarity));}
                if loot.normal_quantity!=0. {left.label(format!("Quantity from normal enemies  {:+.0}%",loot.normal_quantity));}
            }
            let flasks=&stats.flasks;
            if *flasks!=Default::default(){
                left.add_space(8.);
                left.strong("Flasks and charms");
                for (kind,slots,used) in [("Life",flasks.life_max,flasks.life_consumed),("Mana",flasks.mana_max,flasks.mana_consumed)]{
                    for (i,capacity) in slots.into_iter().enumerate(){
                        if let Some(n)=capacity{
                            left.label(format!("{kind} flask {}    {n:.1} maximum charges",i+1));
                            if flasks.local_gain[i] != 0. {
                                left.label(format!("Charge gain   {:+.0}% local   ·   {:.3} charges / s total",flasks.local_gain[i],flasks.charges_per_second[i]));
                            }
                            if flasks.mana_per_use[i] > 0. {
                                left.label(format!("Mana removed per full use   {:.2}",flasks.mana_per_use[i]))
                                    .on_hover_text("Based on the full recovery amount. No automatic flask usage is assumed.");
                            }
                            if flasks.instant[i]>0. {left.label(format!("Instant {kind} recovery    {:.0} per use",flasks.instant[i].trunc()));}
                            if flasks.instant_energy_shield[i]>0. {left.label(format!("Instant Energy Shield recovery    {:.0} per use",flasks.instant_energy_shield[i].trunc()));}
                        }
                    }
                    if used>0.{left.label(format!("{kind} charges per skill use    {used:.0}"));}
                }
                left.label(format!("Active charms  {} / {}   ·   Charm effect  {:+.0}%   ·   Flask effect  {:+.0}%",flasks.charm_limit-flasks.empty_charms,flasks.charm_limit,flasks.charm_effect,flasks.effect));
                for charm in &flasks.charms {
                    left.collapsing(format!("{}   {:.0} of {:.1} charges per use",charm.slot,charm.cost,charm.capacity),|ui|{
                        if let Some(trigger)=charm.trigger {ui.label(trigger);}
                        if charm.gain_on_kill>0. {ui.label(format!("{:.0}% chance to gain a charge on kill",charm.gain_on_kill));}
                        if charm.life>0. {ui.label(format!("{:.0} life recovered per use",charm.life));}
                        if charm.energy_shield_recharge {ui.label("Starts energy shield recharge on use");}
                    });
                }
                if flasks.flask_duration!=0. || flasks.charm_duration!=0. {
                    left.label(format!("Effect duration    Flasks {:+.0}%   ·   Charms {:+.0}%",flasks.flask_duration,flasks.charm_duration));
                }
                for (name,rate,gained,used) in [
                    ("Life flask",flasks.life_charge_gen,flasks.life_gained,flasks.life_used),
                    ("Mana flask",flasks.mana_charge_gen,flasks.mana_gained,flasks.mana_used),
                    ("Utility flask",flasks.utility_charge_gen,flasks.flask_gained,flasks.flask_used),
                    ("Charm",flasks.charm_charge_gen,flasks.charm_gained,flasks.charm_used)
                ]{
                    if rate!=0. {left.label(format!("{name} base charge gain  {rate:.3} / s"));}
                    if gained!=0. || used!=0. {left.label(format!("{name} charges    {gained:+.0}% gained   ·   {used:+.0}% used"));}
                }
            }
            let right=&mut columns[1];
            let target = match self.build.enemy() {
                    "None" => "Normal enemy",
                    "Boss" => "Standard boss",
                    "Uber" => "Uber pinnacle boss",
                    _ => "Pinnacle boss",
                };
            if let Some(r)=stats.rage {
                right.label(format!("Rage  {:.0} / {:.0}   ·   Effect {:.0}%   ·   Loss {:.1}/s after {:.1} s",r.current,r.maximum,r.effect,r.loss,r.delay));
                if r.recovery!=0. {right.label(format!("Rage recovery  {:.1}/s  ·  {:.1}% of current Rage",r.recovery,r.recovery_percent));}
            }
            if let Some(t)=stats.energy_trigger {
                right.strong(format!("Energy   {} / s   ·   {:.2} maximum",format_rate(t.per_second,2),t.maximum));
                right.label(format!("Triggers per second   {}",format_rate(t.rate,4)));
                if let Some(cap)=t.cap {right.label(format!("Cooldown limit   {cap:.4} / s"));}
            }
            if stats.warcry_time.is_some() || stats.infernal.is_some() {
                right.label(format!("Warcry power   {:.0}   ·   For buffs   {:.2}",stats.warcry_power,stats.warcry_buff_power));
            }
            if let Some(effect)=stats.warcry_effect{right.label(format!("Warcry effect   {:.2}%",effect*100.));}
            if let Some(t)=&stats.empowered{
                if t.boosted_final{right.label("Ancestrally boosted final strike");}
                right.label(format!("Empowered attacks   {:.1}% uptime   ·   {:+.0}% increased damage",t.uptime,t.increased));
            }
            if let Some(t)=&stats.ancestral {
                right.label(format!("Ancestral boost   {:.1}% uptime",t.uptime));
                if let Some(avg)=t.fist_average {right.label(format!("Fist of War alone   {avg:.3}× average"));}
                if t.targets.is_none() {right.label(format!("Reported boost   {:.3}× average · {:.3}× max",t.average,t.maximum));right.small("PoB omits this multiplier from weapon hits.");}
            }
            if let Some(n)=stats.ice_crystal_life.filter(|n|*n>0.){right.label(format!("Ice Crystal life   {n:.0}"));}
            if let Some(m)=stats.barrage_multiplier{right.label(format!("DPS multiplier with Barrage   {m:.3}×"));}
            if let Some(effect)=stats.blind_effect{
                right.label(format!("Blind   {effect:.0}% maximum effect   {:.0}% less enemy accuracy and evasion",stats.blind_penalty));
            }
            if let Some(buff)=&stats.attrition {
                if buff.eligible {
                    let state=if buff.culling {"active"} else {"inactive"};
                    right.label(format!("Attrition   {:.0}% more hit damage   ·   Culling Strike {state} (from {:.0} s)",buff.damage,buff.cull_seconds));
                } else {
                    right.label("Attrition requires a rare or unique enemy.");
                }
            }
            if let Some(p) = &stats.scavenged_plating {
                right.label(format!("Scavenged Plating   {:.0}/{:.0} stacks   ·   {:.0}% more armour", p.stacks,p.limit,p.armour));
                right.label(format!("Physical Thorns   {:.0} to {:.0} added damage",p.thorns[0],p.thorns[1]));
            }
            if let Some(t) = &stats.trinity {
                right.label(format!("Trinity   {:.0}% more elemental damage   ·   {:.0}% increased skill speed",t.damage,t.speed));
                if t.conversion>0. {right.label(format!("{:.0}% physical damage converted to a random element", t.conversion));}
            }
            for (label,effect) in [("Aura",stats.aura_effect),("Mark",stats.mark_effect),("Link",stats.link_effect)] {
                if let Some(mult)=effect{right.label(format!("{label} effect    ×{mult:.2}"));}
            }
            if let Some(n)=stats.spirit_reserved_mod{right.label(format!("Spirit reservation    ×{n:.3}"));}
            if let Some(n)=stats.stored_uses{right.label(format!("Stored uses    {n}"));}
            if let Some(n)=stats.combat_frenzy_cooldown {right.label(format!("Combat Frenzy   {n:.2} s between charges"));}
            if let Some(n)=stats.plague_bearer_capacity {right.label(format!("Plague Bearer   {n:.0} maximum stored poison damage"));}
            if stats.additional_charge_chance>0.{right.label(format!("Extra charge chance    {:.0}%",stats.additional_charge_chance));}
            if let Some(cd)=stats.effective_cooldown && stats.cooldown_preservation>0. {
                right.label(format!("Effective cooldown   {cd:.3} s   ·   {:.0}% chance to preserve",stats.cooldown_preservation*100.));
            }
            if let Some(n)=stats.strike_targets {right.label(format!("Strike targets   {n}"));}
            if let Some(n)=stats.weapon_range_metres{right.label(format!("Melee strike range    {n:.2} m"));}
            if let Some([melee,ranged])=stats.parry_range{
                right.label(format!("Parry range   {melee:.2} m   ·   {ranged:.2} m vs projectiles"));
            }
            if stats.parry_effect>0. {right.label(format!("Parry   {:.0}% more attack damage taken",stats.parry_effect));}
            if let Some(area)=&stats.area {
                right.horizontal_wrapped(|ui|{
                    ui.label(format!("Area of effect   {:.0}%",area.multiplier*100.));
                    for (name, radius) in ["Radius","Secondary","Tertiary"].into_iter().zip(area.radii) {
                        if let Some(units)=radius {
                            ui.colored_label(MUTED,name);
                            if name=="Radius" && let Some(alt)=area.alternative_radius {
                                ui.colored_label(GOLD,format!("{:.1} m or {:.1} m · PoB varies with import order",units/10.,alt/10.));
                            } else {ui.strong(format!("{:.1} m",units/10.));}
                        }
                    }
                });
            }
            for (i,label) in ["Duration","Secondary duration","Tertiary duration"].iter().enumerate(){
                if let Some(uptime)=stats.skill_uptime[i] {right.label(format!("{label} uptime   {uptime:.2}%"));}
                if i==0 && stats.spell.as_ref().is_some_and(|hit|hit.dot.is_some()){continue;}
                if let Some(time)=stats.skill_durations[i] {right.label(format!("{label}   {time:.3} s"));}
            }
            if stats.skill_uptime.iter().any(Option::is_some) && stats.duration_modifiers.as_ref().is_some_and(|m|m.pauses_cooldown) {
                right.small("Cooldown recovery starts after the effect ends.");
            }
            if stats.slower_poison>0. {
                if self.build.pob_poison_rate() {
                    right.label("PoB compatibility · Slower poison ignored");
                } else {
                    right.label(format!("Poisons deal damage {:.0}% slower",stats.slower_poison));
                }
            }
            if stats.recent_poison_duration>0. {right.label(format!("Recent poisons   +{:.0}% poison duration",stats.recent_poison_duration));}
            if stats.maim_on_hit>0. {right.label(format!("Maim on hit against poisoned enemies   {:.0}%",stats.maim_on_hit));}
            if stats.hazard_rearm_chance>0. {right.label(format!("Hazard rearm chance   {:.0}%",stats.hazard_rearm_chance));}
            if let Some(cap)=stats.weapon_quality_limit {right.label(format!("Main weapon maximum quality   {cap}%"));}
            if stats.remnant_pickup_increase>0. {right.label(format!("Remnant collection range   +{:.0}%",stats.remnant_pickup_increase));}
            if stats.additional_remnant_chance>0. {right.label(format!("Chance of an extra remnant   {:.0}%",stats.additional_remnant_chance));}
            if let Some(r)=&stats.remnant {
                right.label(format!("Remnant effect   {:.0}%   ·   {}",100.*r.effect,if r.allies{"Allies"}else{"You"}));
                if let Some(n)=r.life {right.label(format!("Life per remnant   {n}"));}
                if let Some(n)=r.mana {right.label(format!("Mana per remnant   {n}"));}
                if let Some([chaos,life,mana])=r.flames{
                    right.label(format!("Extra chaos damage per Purple Flame   {chaos}%"));
                    right.label(format!("Leech per flame   {life}% life   ·   {mana}% mana"));
                }
            }
            if let Some(limit)=stats.stone_limit{right.label(format!("Skittering Stone limit   {limit}"));}
            if let Some(time)=stats.detonation_time {right.label(format!("Detonation time   {time:.3} s"));}
            if let (Some(fraction),Some(movement))=(stats.skill_movement,stats.movement_during_skill()) {
                right.label(format!("Movement during skill   {:.1}% of normal   ·   {:.1}% of base",fraction*100.,movement*100.));
            }
            if stats.armour_break_per_hit>0. {right.label(format!("Armour break per hit   {:.2}",stats.armour_break_per_hit));}
            if let Some(c)=&stats.curse {
                right.label(format!("Curse activation   {:.3} s   ·   Effect {:.0}%",c.delay,c.effect*100.));
            }
            if let Some(burst)=stats.burst() && burst.hits>1. {
                right.label(format!("Burst   {:.2} hits  ·  {:.2} average damage",burst.hits,burst.damage));
            }
            if stats.can_armour_break {right.label("Can break armour. Set the amount in Configuration.");}
            if let Some(n)=stats.native_seals {right.label(format!("Seals   {n:.0} max   ·   Recharge timing unavailable in PoB"));}
            if let Some(seals)=&stats.seals {
                right.label(format!("Seals   {:.0} max   ·   {:.3} s per seal   ·   {:.3} s to full", seals.maximum,seals.cooldown,seals.time_to_full));
                if let Some(time)=seals.hit_interval {right.label(format!("Time between hits   {time:.3} s"));}
            }
            if let Some(p)=&stats.projectiles {
                right.horizontal_wrapped(|ui| {
                    ui.label(format!("Projectiles   {:.2}",p.count));
                    if p.range_multiplier!=1. {ui.label(format!("Range   {:.0}% of base",100.*p.range_multiplier));}
                    if let Some(n)=p.split.filter(|n|*n>0.) {ui.label(format!("Split   {n:.2}"));}
                    if let Some(n)=p.forks {ui.label(format!("Forks   {:.0} / {n:.0}",p.forked));}
                    if p.pierce_all {ui.label(format!("Pierces all   ·   {:.0} pierced",p.pierced));}
                    else if let Some(n)=p.pierce.filter(|n|*n>0.) {ui.label(format!("Pierces   {:.2} / {n:.2}",p.pierced));}
                });
            }
            if let Some(chains)=&stats.chains && chains.maximum>0. {
                right.label(format!("Chains   {:.2} / {:.2}   ·   {:.2} remaining",chains.used,chains.maximum,chains.remaining));
            }
            if let Some((_,other))=stats.charge_variants.last() {
                if let Some(split)=other.projectiles.as_ref().and_then(|p| p.split).filter(|n|*n>0.) {
                    right.colored_label(GOLD,format!("PoB can also show {split:.2} splits when it applies quality last."));
                }
                if let Some(chains)=&other.chains {
                    right.colored_label(GOLD,format!("PoB can also show {:.2} chains. Hit DPS varies with quality order.",chains.maximum));
                    right.horizontal_wrapped(|ui|{
                        ui.label("Possible hit DPS");
                        for dps in stats.charge_hit_dps() { ui.strong(format!("{dps:.2}")); }
                    });
                }
            }
            if let Some(speed)=stats.projectile_speed {right.label(format!("Projectile speed   {speed:.3}×"));}
            if let Some(t)=&stats.totem {
                right.strong(format!("Level {} totem  ·  {:.0} life",t.level,t.life));
                right.label(format!("Elemental res. {}% ({}% cap)   Chaos res. {}%", stats.totem_resists.resistances[0],stats.totem_resists.caps[0],stats.totem_resists.resistances[3]));
                right.label(format!("Placement  {:.3} s  ·  {:.2} / s   ·   Limit {:.0}   ·   Summoned {:.0}",t.placement_time,t.placement_rate,t.limit,t.summoned));
                if t.duration>0. {right.label(format!("Duration   {:.3} s",t.duration));}
            }else if let Some((limit,count))=stats.totem_counts() {
                right.label(format!("Totems   ·   Limit {limit:.0}   ·   Summoned {count:.0}"));
            }
            if let Some(hit)=&stats.attack {
                right.strong(format!("{}  ·  Level {}  ·  {target}",hit.name,hit.level));
                Grid::new("attack").spacing([16.,6.]).show(right,|ui| {
                    let mut result=|label:&str,value:String| {
                        ui.colored_label(MUTED,label);
                        ui.strong(value);
                        ui.end_row();
                    };
                    if hit.crossbow.is_some() {
                        result("Sustained hit DPS",format!("{:.2}",hit.dps));
                        result("Sustained shots / s",format_rate(hit.speed, 2));
                    } else {
                        result("Direct hit DPS",format!("{:.2}",hit.dps));
                        if let Some(t)=hit.trigger {let source=t.source_rate;
                            result("Source hits per second",format!("{source:.3}"));
                            result("Triggers per second",format_rate(hit.speed, 3));
                        }else{
                            result("Attacks per second",format_rate(hit.speed, 2));
                        }
                    }
                    if let Some(cry)=&stats.ancestral_cry {
                        result("Ancestral Cry",format!("{:.3} s cast · {:.3} s duration",cry.cast_time,cry.duration));
                    }
                    if let Some(cry)=&stats.seismic {
                        result("Seismic Cry",format!("{:.3} s cast · {:.3} s cooldown",cry.cast_time,cry.cooldown));
                    }
                    if let Some(cry)=&stats.infernal {
                        result("Infernal Cry",format!("{:.2} attacks · {:.1}% uptime",cry.count,cry.uptime));
                        result("Gain as fire",format!("{:.2}%",cry.fire_gain));
                    }
                    if let Some(time)=hit.perfect_timing{result("Perfect timing window",format!("{time:.3} s"));}
                    if let Some(time)=hit.channel_time{result("Channel time",format!("{time:.3} s"));}
                    if hit.hits_per_second != hit.speed {
                        result("Hits per second",format_rate(hit.hits_per_second, 2));
                    }
                    if let Some(cd)=hit.cooldown {
                        result("Cooldown",format!("{cd:.3} s"));
                    }
                    result("Average damage",format!("{:.2}",hit.average_damage));
                    result(if hit.crossbow.is_some() {"Mana per reload"} else if stats.totem.is_some() {"Mana per placement"} else {"Mana per attack"},hit.mana_cost.to_string());
                    if hit.off.is_none(){
                        result("Accuracy",hit.main.accuracy.to_string());
                    }
                    if hit.accuracy_hit_chance() != hit.hit_chance() {
                        result("Before enemy block",format!("{:.2}%",hit.accuracy_hit_chance()));
                    }
                    result("Hit chance",format!("{:.2}%",hit.hit_chance()));
                    result("Critical chance",format!("{:.2}%",hit.crit_chance()));
                    result("Critical multiplier",format!("{:.2}×",hit.crit_multiplier()));
                });
                if hit.off.is_some(){
                    right.label(if hit.double_hits {"Both weapons hit each attack."} else {"Attacks alternate between hands."});
                }
            } else if let Some(place)=stats.totem.as_ref().and_then(|t|t.placement.as_ref()) {
                right.strong(&place.name);
                if let Some(cd)=stats.totem.as_ref().and_then(|t|t.placement_cooldown){
                    right.label(format!("Placement cooldown   {cd:.3} s"));
                }
                right.label(format!("Mana per placement   {}",place.costs.mana));
                right.label("Choose the totem’s attack in Skills to see its hit damage.");
            } else if let Some(load)=&stats.loading {
                right.strong(&load.name);
                right.label(format!("Direct hit DPS   {:.2}",load.dps));
                right.label(format!("Mana per reload   {}",load.mana_cost));
                right.label("Loading ammunition deals no damage. Select Fire under Main skill to see hit damage and reload time.");
            } else if let Some(cast)=&stats.utility {
                right.strong(format!("{}  ·  Level {}",cast.name,cast.level));
                if let Some(quality)=stats.gem_quality && quality!=0. {
                    right.label(format!("Gem quality   {quality:.0}%"));
                }
                Grid::new("utility").spacing([22.,6.]).show(right,|ui|{
                    let mut result=|label:&str,value:String|{
                        ui.colored_label(MUTED,label);
                        ui.strong(value);
                        ui.end_row();
                    };
                    if let Some(t)=stats.warcry_time {result("Warcry time",format!("{t:.3} s"));}
                    result("Casts per second",format_rate(cast.speed, 3));
                    if let Some(time)=cast.channel_time{result("Channel time",format!("{time:.3} s"));}
                    if let Some(time)=cast.cooldown{result("Cooldown",format!("{time:.3} s"));}
                    if let Some(duration)=cast.duration{result("Duration",format!("{duration:.3} s"));}
                    cast_costs(&cast.costs, result);
                });
            } else if let Some(hit)=&stats.spell {
                right.strong(format!("{}  ·  Level {}  ·  {target}",hit.name,hit.level));
                Grid::new("direct").spacing([22.,6.]).show(right,|ui| {
                    if let Some(dot)=&hit.dot {
                        for (label,value) in [
                            ("Damage per second",format!("{:.2} {}",dot.dps,hit.element)),
                            ("Enemy multiplier",format!("×{:.3}",dot.effective)),
                            ("Duration",dot.duration.map_or_else(||"Channelled".into(),|t|format!("{t:.3} s"))),
                            ("Casts per second",format_rate(hit.speed, 2)),
                            ("Mana per cast",hit.mana_cost.to_string()),
                        ] {
                            ui.colored_label(MUTED,label);
                            ui.strong(value);
                            ui.end_row();
                        }
                        return;
                    }
                    if let Some(time)=hit.channel_time{
                        ui.colored_label(MUTED,"Channel time");
                        ui.strong(format!("{time:.3} s"));
                        ui.end_row();
                    }
                    if let Some(life)=hit.corpse_life{
                        ui.colored_label(MUTED,"Corpse life");
                        ui.strong(format!("{life:.0}"));
                        ui.end_row();
                    }
                    for (i,(name, [min,max])) in types.into_iter().zip(hit.damage).enumerate() {
                        if min != 0. || max != 0. {
                            ui.colored_label(MUTED,name);
                            let value=ui.strong(format!("{min:.2} – {max:.2}"));
                            if let Some(factor)=hit.breakdown.effective[i]{value.on_hover_text(format!("After enemy mitigation and damage taken modifiers  {factor:.4}×"));}
                            ui.end_row();
                        }
                    }
                    if let Some(cd)=hit.cooldown {
                        ui.colored_label(MUTED,"Cooldown");
                        ui.strong(format!("{cd:.3} s"));
                        ui.end_row();
                    }
                    if let Some(t)=hit.trigger {
                        ui.colored_label(MUTED,"Source hits per second");ui.strong(format!("{:.3}",t.source_rate));ui.end_row();
                    }
                    if let Some(n)=hit.overlaps {
                        ui.colored_label(MUTED,"Average active storms");ui.strong(format!("{n:.3}"));ui.end_row();
                    }
                    if hit.hit_chance < 100. {
                        ui.colored_label(MUTED,"Hit chance");ui.strong(format!("{:.2}%",hit.hit_chance));ui.end_row();
                        ui.colored_label(MUTED,"Including blocks");ui.strong(format!("{:.2}",hit.average_damage));ui.end_row();
                    }
                    for (label,value) in [
                        ("Total hit range",format!("{:.2} – {:.2}",hit.breakdown.total[0],hit.breakdown.total[1])),
                        ("Critical effect",format!("{:.3}×",hit.breakdown.crit_effect)),
                        ("Critical chance",format!("{:.2}%",hit.crit_chance)),
                        ("Critical multiplier",format!("{:.2}×",hit.crit_multiplier)),
                        (if hit.trigger.is_some(){"Triggers per second"}else if hit.non_weapon_attack{"Attacks per second"}else{"Casts per second"},format_rate(hit.speed, 3)),
                        ("Hits per second",format_rate(hit.hits_per_second, 2)),
                        (if hit.non_weapon_attack{"Mana per attack"}else{"Mana per cast"},hit.mana_cost.to_string()),
                        ("Average hit",format!("{:.2}",hit.average_hit)),
                        ("Direct hit DPS",format!("{:.2}",hit.dps)),
                    ] {
                        ui.colored_label(MUTED,label);
                        ui.strong(value);
                        ui.end_row();
                    }
                });
                if hit.breakdown.scaled_damage_effect()!=1. {
                    right.label(format!("Double damage {:.2}% · Triple damage {:.2}% · {:.3}× hit damage",hit.breakdown.double_damage_chance,hit.breakdown.triple_damage_chance,hit.breakdown.scaled_damage_effect()));
                }
                if let Some(amount)=hit.corrupted_blood{
                    right.label(format!("Corrupted Blood per use   {amount:.0}"));
                }
                if let Some(decay)=&hit.decay {
                    right.strong("Decay");
                    right.label(format!("{:.2} inflicted / s across supported groups · {:.2} removed / s",decay.total,decay.removed));
                    right.label(format!("{:.2}% uptime",decay.uptime));
                }
            } else if let Some(reason)=stats.disabled_reservation {
                right.strong("Skill disabled");
                right.label(reason);
                if let (Some(level),Some(quality))=(stats.gem_level(),stats.gem_quality) {
                    right.label(format!("Effective level   {level}   ·   Quality   {quality:.0}%"));
                }
                right.small("The saved gem keeps its level and quality. The skill can still reserve Spirit.");
            } else if stats.remnant.is_some(){
                right.label("Select a damaging skill or minion to see how collected remnants affect its damage.");
            } else if stats.minion.is_none() {
                right.strong("Skill damage unavailable");
                if stats.life_reservation.reserved>0 || stats.spirit_reservation.reserved>0 {
                    right.label("See the reservation totals below for supported costs across enabled groups.");
                } else {
                    right.label("Check the main skill, equipped weapon, skill part and quality. Unsupported combinations disable the estimate.");
                }
            }
            if let Some(roll)=&stats.non_hit_roll {
                right.collapsing("Player action modifiers", |ui|{
                    ui.small("This action deals no hit damage. These values apply only to the player action.");
                    if let Some(weapon)=&roll.weapon {
                        ui.label(format!("Main hand   {:.0} accuracy   ·   {:.2} / s",weapon.accuracy,weapon.speed));
                    }
                    ui.label(format!("Hit chance   {:.2}%   ·   Critical chance   {:.2}%",roll.hit_chance,roll.crit_chance));
                    ui.label(format!("Critical multiplier   ×{:.2}   ·   Repeats   {:.0}",roll.crit_multiplier,roll.repeats));
                    ui.label(format!("Enemy ailment threshold   {:.0}",roll.ailment_threshold));
                    ui.label(format!("Enemy stun threshold   ×{:.2}   ·   Duration   {:.3} s",roll.stun_threshold_mod,roll.stun_duration));
                    ui.label(format!("Freeze duration   ×{:.2}",roll.freeze_duration_mod));
                    if roll.cull_percent>0. {ui.label(format!("Culling threshold   {:.2}%",roll.cull_percent));}
                });
            }
            if let Some(n)=stats.active_minion_limit{right.label(format!("Minion limit    {n}"));}
            if let Some(n)=stats.summoned_per_cast{right.label(format!("Minions per cast    {n}"));}
            if let Some(time)=stats.minion_revival_time{right.label(format!("Minion revival    {time:.2} s"));}
            if let Some(m)=&stats.minion {
                right.strong(format!("{}  ·  Level {}  ·  Gem level {}",m.name,m.level,m.gem_level));
                right.label(format!("{} against {target}",m.skill));
                Grid::new("minion").spacing([16.,6.]).show(right,|ui|{
                    let mut result=|label:&str,value:String| {
                        ui.colored_label(MUTED,label);
                        ui.strong(value);
                        ui.end_row();
                    };
                    if let Some(cast)=&m.cast && cast.speed>0. {
                        cast_costs(&cast.costs, &mut result);
                        if let Some(cd)=m.summon_cooldown {result("Summon cooldown",format!("{cd:.3} s"));}
                        if let Some(t)=stats.warcry_time {result("Warcry time",format!("{t:.3} s"));}
                        if let Some(t)=stats.warcry_duration {result("Duration",format!("{t:.3} s"));}
                        result("Casts per second",format_rate(cast.speed, 2));
                    }
                    if let Some(r)=m.rage {result("Minion Rage",format!("{:.0} / {:.0} · {:.0}% effect",r.current,r.maximum,r.effect));}
                    result("Hit DPS per minion",format!("{:.2}",m.dps));
                    for dot in &m.periodic {result(&format!("{} DoT per minion",dot.element),format!("{:.2}  ·  ×{:.3} vs enemy",dot.dps,dot.effective));}
                    result("Average damage",format!("{:.2}",m.average_damage));
                    result("Uses per second",format_rate(m.speed, 2));
                    result("Hit chance",format!("{:.1}%",m.hit_chance));
                    result("Critical chance",format!("{:.2}%",m.crit_chance));
                    result("Critical multiplier",format!("{:.2}×",m.crit_multiplier));
                    for (name,[min,max]) in types.into_iter().zip(m.damage){
                        if min!=0. || max!=0. {result(name,format!("{min:.2} – {max:.2}"));}
                    }
                    result("Life / energy shield",format!("{} / {}",m.life,m.energy_shield));
                    if m.life_regen!=0. || m.fire_degen>0. {
                        result("Life regenerated",format!("{:.1} / s",m.life_regen));
                        if m.fire_degen>0. {
                            result("Fire damage taken",format!("{:.2} / s",m.fire_degen));
                        }
                        result("Net life change",format!("{:+.2} / s",m.net_life_regen()));
                    }
                    result("Armour / evasion",format!("{} / {}",m.armour,m.evasion));
                    if m.deflection>0. {result("Deflection rating",format!("{:.0}",m.deflection));}
                    result("Block chance",format!("{:.0}%",m.block));
                    for (label,n) in ["Fire resistance","Cold resistance","Lightning resistance","Chaos resistance"].into_iter().zip(m.resistances){
                        result(label,format!("{n:.0}%"));
                    }
                });
                right.small("Values are for one minion using the selected action.");
            }
        });
        if stats.spirit_reservation.reserved > 0
            || stats.life_reservation.reserved > 0
            || stats.mana_reservation.reserved > 0
        {
            ui.strong("Reservation");
            for (label, pool) in [
                ("Spirit", &stats.spirit_reservation),
                ("Mana", &stats.mana_reservation),
                ("Life", &stats.life_reservation),
            ] {
                if pool.reserved == 0 {
                    continue;
                }
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MUTED, label);
                    ui.label(format!("{} reserved ({:.1}%)", pool.reserved, pool.percent));
                    if pool.available < 0 {
                        ui.colored_label(
                            Color32::from_rgb(245, 143, 128),
                            format!("Short by {}", pool.available.unsigned_abs()),
                        );
                    } else {
                        ui.strong(format!("{} available", pool.available));
                    }
                });
            }
            ui.small("Reservation totals include supported socketed skills. Most buff effects are unavailable.");
        }
        if let Some(decay) = &stats.secondary_decay {
            ui.strong("Decay from other skills");
            ui.label(format!(
                "{:.2} inflicted / s · {:.2} removed / s · {:.2}% uptime",
                decay.total, decay.removed, decay.uptime
            ));
        }
        for (name, rate) in ["life", "mana", "energy shield"]
            .into_iter()
            .zip(stats.enemy_regeneration)
        {
            if rate != 0. {
                ui.label(format!("Enemy {name} regeneration rate    {rate:+.0}%"));
            }
        }
        if !stats.marks.is_empty() || stats.mark_limit != 1 {
            ui.strong(format!(
                "Active marks · {}  /  Limit {}",
                stats.marks.len(),
                stats.mark_limit
            ));
            for (name, effect, description) in &stats.marks {
                ui.label(format!("{name}  {effect:+.0}% {description}"));
            }
            if stats.marked_enemy_damage < 0. {
                ui.label(format!(
                    "Sniper’s Mark   {:.0}% less damage dealt by enemy",
                    -stats.marked_enemy_damage
                ));
            }
        }
        if !stats.curses.is_empty() || stats.curse_limit != 1 {
            ui.strong(format!(
                "Active curses · {}  /  Limit {}",
                stats.curses.len(),
                stats.curse_limit
            ));
            for (name, effect) in &stats.curses {
                ui.label(format!(
                    "{name}  {effect:+.0}{}",
                    if *name == "Vulnerability" {
                        " armour ignored"
                    } else {
                        "%"
                    }
                ));
            }
        }
        if let Some(d) = stats.damage_summary() {
            ui.horizontal_wrapped(|ui| {
                if d.per_use {
                    ui.colored_label(MUTED, "Average damage per use");
                    ui.strong(format!("{:.2}", d.combined));
                } else {
                    ui.colored_label(MUTED, "Combined DPS");
                    ui.colored_label(GOLD, format!("{:.2}", d.combined));
                }
                ui.separator();
                ui.colored_label(MUTED, "Damage over time per second");
                ui.strong(format!("{:.2}", d.dot_dps));
                if d.cull_percent > 0. {
                    ui.separator();
                    ui.colored_label(MUTED, "Culling threshold");
                    ui.strong(format!("{:.2}%", d.cull_percent));
                }
            });
            if let Some(dot) = d.periodic {
                ui.label(format!(
                    "{} damage over time from the skill    {:.2} DPS  ·  ×{:.3} vs enemy",
                    dot.element,
                    dot.instance_dps(),
                    dot.effective
                ));
            }
            if d.per_use {
                ui.small("PoB shows average damage for this skill. Damage over time is reported separately.");
            }
        }
        if let Some(gains) = stats.non_hit_on_kill
            && gains.iter().any(|&n| n != 0.)
        {
            ui.separator();
            ui.strong("Player recovery on kill");
            ui.horizontal_wrapped(|ui| {
                for (res, gain) in ["Life", "Mana", "Energy shield"].into_iter().zip(gains) {
                    if gain != 0. {
                        ui.colored_label(MUTED, res);
                        ui.strong(format!("{gain:.0}"));
                    }
                }
            });
        }
        if let (Some(summary), Some(pools)) = (stats.damage_summary(), stats.recovery())
            && pools
                .iter()
                .any(|r| r.on_hit != 0. || r.on_kill != 0. || r.rate != 0. || r.per_hit != 0.)
        {
            ui.separator();
            ui.strong("Leech and gain");
            Grid::new("hit_recovery")
                .striped(true)
                .spacing([18., 5.])
                .show(ui, |ui| {
                    for label in [
                        "Resource",
                        "On hit",
                        "On kill",
                        "Instant / s",
                        "Over time / s",
                        if summary.per_use {
                            "Total / hit"
                        } else {
                            "Total / s"
                        },
                    ] {
                        ui.colored_label(MUTED, label);
                    }
                    ui.end_row();
                    for (name, r) in ["Life", "Mana", "Energy shield"].into_iter().zip(pools) {
                        if r.on_hit == 0. && r.on_kill == 0. && r.rate == 0. && r.per_hit == 0. {
                            continue;
                        }
                        ui.label(name).on_hover_text(if stats.attack.as_ref().is_some_and(|a|a.off.is_some()){
                            format!("Effective base leech before resistance\nMain hand  {:.3}\nOff hand  {:.3}",r.base_effective[0],r.base_effective[1])
                        }else{format!("Effective base leech before resistance  {:.3}",r.base_effective[0])});
                        for value in [r.on_hit, r.on_kill, r.instant_rate, r.over_time_rate] {
                            ui.label(format!("{value:.2}"));
                        }
                        ui.colored_label(GOLD, format!("{:.2}", r.gain(summary.per_use)));
                        ui.end_row();
                    }
                });
            ui.small("Totals include leech and gain on hit. Gain on kill is shown separately.");
        }
        if let Some(costs) = stats.costs() {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, "Resource use");
                ui.strong(format!("{:.2} mana / s", costs.mana_per_second));
                if costs.es != 0 || costs.es_per_second != 0. {
                    ui.strong(format!(
                        "{} energy shield per use · {:.2} / s",
                        costs.es, costs.es_per_second
                    ));
                }
                if costs.es_percent_per_second != 0. {
                    ui.strong(format!(
                        "{:.2}% energy shield / s",
                        costs.es_percent_per_second
                    ));
                }
                if costs.rage != 0 {
                    ui.strong(format!(
                        "{} Rage per use · {:.2} / s",
                        costs.rage, costs.rage_per_second
                    ));
                }
                if costs.ward != 0 || costs.ward_per_second != 0. {
                    ui.strong(format!(
                        "{} Runic Ward per use · {:.2} / s",
                        costs.ward, costs.ward_per_second
                    ));
                }
                if costs.mana_percent != 0. {
                    ui.strong(format!("{:.2}% mana per use", costs.mana_percent));
                }
                if costs.mana_percent_per_second != 0. {
                    ui.strong(format!("{:.2}% mana / s", costs.mana_percent_per_second));
                }
                if costs.life_percent != 0. || costs.life_percent_per_second != 0. {
                    ui.strong(format!(
                        "{:.2}% life per use · {:.2}% / s",
                        costs.life_percent, costs.life_percent_per_second
                    ));
                }
                if costs.life != 0 || costs.life_per_second != 0. {
                    ui.strong(format!(
                        "{} life per use · {:.2} life / s",
                        costs.life, costs.life_per_second
                    ));
                }
            });
        }
        ui.add_space(10.);
        if let Some(hit) = &stats.attack {
            ui.separator();
            if let Some(x) = &hit.crossbow {
                ui.strong("Crossbow cycle");
                Grid::new("crossbow")
                    .striped(true)
                    .spacing([22., 5.])
                    .show(ui, |ui| {
                        let shots = x
                            .effective_bolts
                            .map_or_else(|| "Unlimited".into(), |n| format!("{n:.2}"));
                        let duration = x.effective_bolts.map_or_else(
                            || "Continuous".into(),
                            |_| format!("{:.3} s", x.firing_time),
                        );
                        for (label, value, other, detail) in [
                            (
                                "Bolts per reload",
                                x.bolts.to_string(),
                                "Expected shots",
                                shots,
                            ),
                            (
                                "Firing rate",
                                format!("{:.2} / s", x.firing_rate),
                                "Firing time",
                                duration,
                            ),
                            (
                                "Reload time",
                                format!("{:.3} s", x.reload_time),
                                "Average reload time",
                                format!("{:.3} s", x.effective_reload_time),
                            ),
                            (
                                "Chance to save ammo",
                                format!("{}%", x.conserve_chance),
                                "Instant reload chance",
                                format!("{}%", x.instant_chance),
                            ),
                        ] {
                            ui.colored_label(MUTED, label);
                            ui.strong(value);
                            ui.colored_label(MUTED, other);
                            ui.strong(detail);
                            ui.end_row();
                        }
                    });
                ui.add_space(8.);
            }
            ui.strong("Weapon hits");
            let range = |[low, high]: [f64; 2]| {
                if low == 0. && high == 0. {
                    "—".into()
                } else {
                    format!("{low:.2} – {high:.2}")
                }
            };
            Grid::new("hand-stats")
                .striped(true)
                .spacing([24., 5.])
                .show(ui, |ui| {
                    ui.colored_label(MUTED, "After mitigation");
                    ui.strong(if hit.shield_attack {
                        "Shield"
                    } else {
                        "Main hand"
                    });
                    if hit.off.is_some() {
                        ui.strong("Off hand");
                    }
                    ui.end_row();
                    let mut row = |name: &str, format: &dyn Fn(&pob_core::HandHit) -> String| {
                        ui.colored_label(MUTED, name);
                        ui.label(format(&hit.main));
                        if let Some(off) = &hit.off {
                            ui.label(format(off));
                        }
                        ui.end_row();
                    };
                    if hit.off.is_some() {
                        row("Accuracy", &|h| h.accuracy.to_string());
                        row("Before enemy block", &|h| {
                            format!("{:.2}%", h.accuracy_hit_chance)
                        });
                        row("Hit chance", &|h| format!("{:.2}%", h.hit_chance));
                        row("Attacks per second", &|h| format_rate(h.speed, 2));
                        row("Critical chance", &|h| format!("{:.2}%", h.crit_chance));
                        row("Critical multiplier", &|h| {
                            format!("{:.2}×", h.crit_multiplier)
                        });
                    }
                    for (i, name) in ["Physical", "Fire", "Cold", "Lightning", "Chaos"]
                        .iter()
                        .enumerate()
                    {
                        if hit.main.damage[i] != [0.; 2]
                            || hit.off.as_ref().is_some_and(|h| h.damage[i] != [0.; 2])
                        {
                            row(name, &|h| match h.breakdown.effective[i] {
                                Some(factor) => format!("{}  ({factor:.3}×)", range(h.damage[i])),
                                None => range(h.damage[i]),
                            });
                        }
                    }
                    row("Total hit range", &|h| range(h.breakdown.total));
                    row("Critical effect", &|h| {
                        format!("{:.3}×", h.breakdown.crit_effect)
                    });
                    if hit.main.breakdown.scaled_damage_effect() != 1.
                        || hit
                            .off
                            .as_ref()
                            .is_some_and(|h| h.breakdown.scaled_damage_effect() != 1.)
                    {
                        row("Double damage", &|h| {
                            format!("{:.2}%", h.breakdown.double_damage_chance)
                        });
                        row("Triple damage", &|h| {
                            format!("{:.2}%", h.breakdown.triple_damage_chance)
                        });
                        row("Hit multiplier", &|h| {
                            format!("{:.3}×", h.breakdown.scaled_damage_effect())
                        });
                    }
                    row("Average hit", &|h| format!("{:.2}", h.average_hit));
                    row("Including misses", &|h| format!("{:.2}", h.average_damage));
                });
            ui.small("Ranges exclude critical hits. Multipliers include enemy mitigation and damage taken modifiers. Average hit includes critical hits.");
        }
        ui.separator();
        let mut ailments = |label: &str, a: &pob_core::Ailments| {
            let rows = [
                ("Ignite", &a.ignite, Some(&a.burning)),
                ("Poison", &a.poison, Some(&a.poisoning)),
                ("Bleed", &a.bleed, Some(&a.bleeding)),
                ("Shock", &a.shock, None),
                ("Chill", &a.chill, None),
            ];
            if let Some(distance) = a.knockback_distance {
                ui.label(format!("{label} · Knockback  {:.1} m", distance / 10.));
            }
            if a.buildup.iter().any(|&v| v > 0.) {
                ui.strong(label);
                ui.small(format!(
                    "Enemy stun threshold  {:.3}×  ·  Stun duration  {:.3} s",
                    a.enemy_stun_threshold_mod, a.enemy_stun_duration
                ));
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(MUTED, "Buildup per hit");
                    for (name, value) in ["Freeze", "Electrocute", "Heavy stun", "Pin"]
                        .iter()
                        .zip(a.buildup)
                    {
                        if value > 0. {
                            ui.label(format!("{name}  {value:.4}%"));
                        }
                    }
                });
            }
            if rows.iter().all(|(_, chance, _)| chance.per_hit == 0.) {
                return;
            }
            if !a.buildup.iter().any(|&v| v > 0.) {
                ui.strong(label);
            }
            Grid::new(label).striped(true).spacing([20.,5.]).show(ui,|ui|{
                for heading in ["Ailment","Non-critical","Critical","Per hit","Duration","DPS or effect"] {
                    ui.colored_label(MUTED,heading);
                }
                ui.end_row();
                for (name,chance,dot) in rows {
                    if chance.per_hit<=0. {continue;}
                    ui.label(name);
                    for value in [chance.on_hit,chance.on_crit,chance.per_hit] {
                        ui.label(format!("{value:.4}%"));
                    }
                    if let Some(dot)=dot {
                        ui.label(format!("{:.2} s",dot.duration));
                        ui.strong(format!("{:.3}",dot.dps)).on_hover_text(format!("{:.2} expected applications over the duration. Up to {} can deal damage at once.\nAverage roll  {:.1}%\nSingle application before mitigation  {:.2} damage\nDamage over the duration at this DPS  {:.2}",dot.stacks,dot.maximum,dot.average_roll,dot.unmitigated,dot.dps*dot.duration));
                    } else if let Some(effect)=if name=="Shock" { a.shock_effect } else { a.chill_effect } {
                        ui.label(format!("{:.2} s",effect.duration));
                        ui.label(format!("{:.2}× effect",effect.magnitude));
                    } else {
                        ui.label("—");
                        ui.label("—");
                    }
                    ui.end_row();
                }
            });
            ui.small("Ailment damage is separate from direct hit DPS.");
            ui.separator();
        };
        if let Some(spell) = &stats.spell {
            if spell.dot.is_none() {
                ailments("Ailments", &spell.ailments);
            }
        } else if let Some(hit) = &stats.attack {
            ailments(
                if hit.off.is_some() {
                    "Main hand ailments"
                } else {
                    "Ailments"
                },
                &hit.main.ailments,
            );
            if let Some(other) = &hit.off {
                ailments("Off hand ailments", &other.ailments);
            }
        }
        if let Some(m) = &stats.minion {
            ailments("Minion ailments", &m.ailments);
        }
        if let Some(hit) = &stats.attack
            && let Some(other) = &hit.off
        {
            let main = &hit.main.ailments;
            let off = &other.ailments;
            for (name, first, second) in [
                ("Ignite", &main.burning, &off.burning),
                ("Poison", &main.poisoning, &off.poisoning),
                ("Bleed", &main.bleeding, &off.bleeding),
            ] {
                if let Some(rate) = first.combined_dps(Some(second)) {
                    ui.label(format!("{name} DPS across both hands  {rate:.3}"));
                }
            }
        }
        ui.strong("Damage taken");
        for (label, (life, share)) in ["Spectres", "Totems", "Companions"]
            .into_iter()
            .zip(d.allies)
        {
            if share > 0. {
                ui.label(format!(
                    "{label} absorb {share:.1}% of hits  ·  {life:.0} life available"
                ));
            }
        }
        if d.aegis > 0. || d.elemental_aegis > 0. {
            let kinds = if d.aegis > 0. {
                "all hits"
            } else {
                "elemental hits"
            };
            ui.label(format!(
                "Sorcery Ward  {:.0}  ·  Absorbs {kinds} before Guard",
                d.aegis + d.elemental_aegis
            ));
        }
        if d.guard > 0. {
            ui.label(format!(
                "Guard  {:.0}  ·  Absorbs hits before energy shield",
                d.guard
            ));
        }
        if d.nightguard > 0. {
            ui.label(format!(
                "Nightguard  {:.0} / {:.0} available",
                d.nightguard - d.reserved_nightguard,
                d.nightguard
            ));
        }
        for (title, dot, label) in [
            (
                "Damage over time from your build",
                &d.build_dot,
                "Net recovery per second",
            ),
            (
                if d.incoming.is_some() {
                    "Possible enemy ignite"
                } else {
                    "Incoming damage over time"
                },
                &d.incoming_dot,
                if d.build_dot.is_some() {
                    "Net recovery including both sources"
                } else {
                    "Net recovery per second"
                },
            ),
        ] {
            let Some(dot) = dot else { continue };
            ui.strong(format!(
                "{title}    {:.1} / s after mitigation",
                dot.taken.iter().sum::<f64>()
            ));
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, label);
                for (resource, rate) in ["Life", "Mana", "Energy shield", "Ward"]
                    .iter()
                    .zip(dot.net)
                {
                    ui.label(format!("{resource}  {rate:+.1}"));
                }
            });
        }
        if let Some(hit) = &d.incoming {
            ui.horizontal_wrapped(|ui| {
                ui.colored_label(MUTED, "Effective HP");
                ui.colored_label(GOLD, format!("{:.0}", hit.ehp));
                ui.separator();
                ui.label(format!(
                    "{:.2} hits  ·  {:.2} s survival",
                    hit.hits, hit.survival_time
                ));
                ui.label(format!(
                    "Incoming hit  {:.0}  ·  After mitigation  {:.1}",
                    hit.incoming.iter().sum::<f64>(),
                    hit.total_taken()
                ));
            });
            ui.small(format!("Chance to avoid the hit  {:.1}%  ·  Enemy critical chance  {:.1}%  ·  Average critical multiplier  {:.3}×",hit.not_hit,hit.crit_chance,hit.crit_effect));
            if hit.projectile_avoid > 0. {
                ui.label(format!(
                    "Projectile avoidance  {:.1}%",
                    hit.projectile_avoid
                ));
            }
            if d.shield_on_spell_block > 0. {
                ui.label(format!(
                    "Energy shield on spell block  {:.0}",
                    d.shield_on_spell_block
                ));
            }
            if hit.on_block.iter().any(|n| *n > 0.) {
                let [life, mana, es, ward] = hit.on_block;
                ui.label(format!("On block  {life:.0} life  ·  {mana:.0} mana  ·  {es:.0} ES  ·  {ward:.0} Ward{}",if self.build.block_recovery_enabled(){""}else{"  (excluded from effective HP)"}));
            }
            if let Some(recoup) = hit.recoup {
                for ((key, value), prevention) in ["Life", "Mana", "Energy shield"]
                    .iter()
                    .zip(recoup)
                    .zip(hit.prevention)
                {
                    if let Some(extra) = prevention {
                        ui.label(format!(
                            "{key} recovered from prevented physical damage  {:.1} over {:.0} s",
                            extra.total, extra.seconds
                        ));
                        ui.label(format!(
                            "{key} recovery including recoup  {:.1}/s peak  ·  {:.1}/s average",
                            value.peak, value.average
                        ));
                    } else if value.total > 0. {
                        ui.label(format!(
                            "{key} recoup  {:.1} total  ·  {:.1}/s peak  ·  {:.1}/s average",
                            value.total, value.peak, value.average
                        ));
                    }
                }
            }
            if let Some(net) = hit.net_recoup
                && hit.delayed > 0.
            {
                ui.label(format!(
                    "Life recoup after delayed loss  {:+.1}/s peak  ·  {:+.1}/s average",
                    net.peak, net.average
                ));
            }
            if hit.delayed > 0. {
                ui.label(format!(
                    "Life hit pool  {:.0}  ·  Life loss delayed over 4 s  {:.1} ({:.1}%)",
                    d.life_hit_pool, hit.delayed, d.prevented_life_loss
                ));
            }
            ui.collapsing("Incoming hit breakdown",|ui|{
                ui.small(format!("Low Life threshold  {:.1}%  ·  Recoverable life  {:.0}  ·  Hit pool with shared mana  {:.0}",d.low_life_percentage,d.life_recoverable,d.mana_hit_pool[0]));
                ui.small(format!("Enemy damage  {:.1}  ·  After shifting  {:.1}  ·  Damage taken  {:.1}", hit.total_enemy_damage(), hit.total_shifted(), hit.total_taken()));
                Grid::new("incoming-hit").striped(true).spacing([18.,5.]).show(ui,|ui|{
                    for name in ["Type","Enemy damage","After shifting","Damage taken","Mana before life"]{
                        ui.colored_label(MUTED,name);
                    }
                    ui.end_row();
                    for (i,name) in types.iter().enumerate(){
                        ui.label(*name);
                        ui.label(format!("{:.1}",hit.enemy_damage[i]));
                        ui.label(format!("{:.1}",hit.shifted[i])).on_hover_text(format!("Applied armour  {:.0}\nMultiplier after resistance  {:.3}×",hit.applied_armour[i],hit.resistance_multiplier[i]));
                        ui.strong(format!("{:.1}",hit.taken[i]));
                        ui.label(format!("{:.1}%",d.mana_before_life+d.additional_mana_before_life[i]));
                        ui.end_row();
                    }
                });
                ui.label(format!("Hits to deplete pools  {:.2} before block and avoidance  ·  {:.2} before evasion",hit.damaging_hits,hit.mitigated_hits));
            });
            ui.small(
                "Uses the mixed hit in Configuration. Temporary protection can change survival.",
            );
        } else if self.build.incoming_category() == "DamageOverTime" {
            ui.small("Hit-based effective HP is unavailable for damage over time.");
        } else {
            ui.small("Effective HP unavailable for this incoming damage configuration.");
        }
        Grid::new("damage-taken")
            .striped(true)
            .spacing([26., 5.])
            .show(ui, |ui| {
                for heading in [
                    "Damage type",
                    "Avoid",
                    "Reduction",
                    "Hit pool",
                    "Total pool",
                    "Maximum hit",
                    "DoT effective HP",
                ] {
                    ui.colored_label(MUTED, heading);
                }
                ui.end_row();
                for (i, kind) in types.into_iter().enumerate() {
                    ui.label(kind);
                    ui.label(
                        d.incoming
                            .as_ref()
                            .map_or_else(|| "—".into(), |h| format!("{:.0}%", h.avoid[i])),
                    );
                    ui.label(d.hit_reduction.map_or_else(||"—".into(),|values|format!("{:.1}%",values[i])))
                        .on_hover_text("Damage reduction for the configured enemy hit. In damage over time mode this uses a zero-damage hit and does not reduce damage over time.");
                    ui.label(format!("{:.0}", d.hit_pools[i]));
                    ui.label(format!("{:.0}", d.pools[i]));
                    if d.max_hit[i].is_infinite() && d.dot_ehp[i].is_infinite() {
                        ui.strong("Immune");
                        ui.label("Immune");
                    } else {
                        ui.strong(format!("{:.0}", d.max_hit[i]));
                        ui.label(format!("{:.0}", d.dot_ehp[i]));
                    }
                    ui.end_row();
                }
            });
        ui.small("Each row assumes a single damage type. Damage shifting and temporary protection can change these limits.");
        let protection = &d.protection;
        ui.collapsing("Ailments and debuffs on you", |ui| {
            Grid::new("self-ailments").spacing([24.,5.]).striped(true).show(ui,|ui|{
                for name in ["Ailment","Avoid","Duration","Effect"]{ui.colored_label(MUTED,name);}
                ui.end_row();
                for a in &protection.ailments{
                    ui.label(a.name);
                    ui.strong(format!("{:.0}%",a.avoid));
                    ui.label(format!("{:.1}%",a.duration));
                    ui.label(format!("{:.1}%",a.effect));
                    ui.end_row();
                }
            });
            ui.small("Duration and effect are percentages of the base value if the ailment applies.");
            ui.label(format!("Avoid blind  {:.0}%   ·   Avoid impale  {:.0}%   ·   Avoid curses  {:.0}%   ·   Avoid silence  {:.0}%",protection.blind_avoid,protection.impale_avoid,protection.curse_avoid,protection.silence_avoid));
            ui.label(format!("Curse effect  {:.1}%   ·   Exposure effect  {:.1}%   ·   Withered effect  {:.1}%",protection.curse_effect,protection.exposure_effect,protection.wither_effect));
            ui.label(format!("Debuff duration  {:.1}%   ·   Blind duration  {:.1}%",protection.debuff_expiration,protection.blind_duration));
        });
        ui.collapsing("Avoidance, thresholds and charges", |ui| {
            Grid::new("avoidance").spacing([18., 5.]).show(ui, |ui| {
                for (label, value) in [
                    (
                        "Evade attacks",
                        format!(
                            "Melee {:.0} ({:.2}%)   ·   Projectile {:.0} ({:.2}%)",
                            d.evasion_by_type[0],
                            d.evade_by_type[0],
                            d.evasion_by_type[1],
                            d.evade_by_type[1]
                        ),
                    ),
                    (
                        "Evade spells",
                        format!(
                            "Spell {:.0} ({:.2}%)   ·   Projectile {:.0} ({:.2}%)",
                            d.evasion_by_type[2],
                            d.evade_by_type[2],
                            d.evasion_by_type[3],
                            d.evade_by_type[3]
                        ),
                    ),
                    (
                        "Dodge",
                        format!("Attacks {:.1}%   ·   Spells {:.1}%", d.dodge[0], d.dodge[1]),
                    ),
                    (
                        "Stun",
                        format!(
                            "{:.1}% chance   ·   {:.1}% avoidance",
                            protection.stun_chance, protection.stun_avoid
                        ),
                    ),
                    (
                        "Recovery",
                        format!(
                            "Stun {:.3} s   ·   Block {:.3} s",
                            protection.stun_duration, protection.block_duration
                        ),
                    ),
                    (
                        "Avoid interruption",
                        format!("{:.1}% while casting", protection.interrupt_avoid),
                    ),
                    (
                        "Weapon swap speed",
                        format!("{:.1}%", 100. * protection.swap_factor),
                    ),
                    (
                        "Light radius",
                        format!("{:.1}%", 100. * protection.light_radius),
                    ),
                    (
                        "Deflection",
                        format!(
                            "{:.0} rating · {:.2}% chance · {}% effect",
                            d.deflection, d.deflect_chance, d.deflect_effect
                        ),
                    ),
                    ("Shield block", format!("{}%", d.shield_block)),
                    (
                        "Attack block",
                        format!(
                            "{}% / {}% (+{}% over cap)",
                            d.block, d.block_max, d.block_over
                        ),
                    ),
                    (
                        "Spell block",
                        format!(
                            "{}% / {}% (+{}% over cap)",
                            d.spell_block, d.spell_block_max, d.spell_block_over
                        ),
                    ),
                    (
                        "Effective block",
                        format!("{:.2}% average", d.average_block),
                    ),
                    (
                        "Projectile block",
                        format!(
                            "{:.2}% attack · {:.2}% spell",
                            d.effective_block[1], d.effective_block[3]
                        ),
                    ),
                    ("ES recovery cap", format!("{:.1}", d.es_recovery_cap)),
                    ("Action speed", format!("{:.1}%", d.action_speed * 100.)),
                    (
                        "Movement speed",
                        format!("{:.1}%", d.effective_movement * 100.),
                    ),
                    ("Stun threshold", format!("{:.1}", d.stun_threshold)),
                    ("Ailment threshold", format!("{:.1}", d.ailment_threshold)),
                ] {
                    ui.colored_label(MUTED, label);
                    ui.strong(value);
                    ui.end_row();
                }
                if d.freeze_threshold_added != 0. || d.freeze_threshold_increase != 0. {
                    ui.colored_label(MUTED, "Freeze threshold modifiers");
                    ui.strong(format!(
                        "{:+.0} base  ·  {:+.1}%",
                        d.freeze_threshold_added, d.freeze_threshold_increase
                    ));
                    ui.end_row();
                }
                for (i, name) in pob_core::CHARGE_NAMES.into_iter().enumerate() {
                    ui.colored_label(MUTED, format!("{name} charges"));
                    ui.strong(format!(
                        "{} / {} · {} minimum · {} removable · {} s",
                        stats.charges[i],
                        stats.max_charges[i],
                        stats.min_charges[i],
                        stats.removable_charges[i],
                        stats.charge_duration[i]
                    ));
                    ui.end_row();
                }
            });
        });
        ui.collapsing("Supported attack combinations",|ui|{
            ui.label("Equip a weapon or shield for its granted attack. Without a weapon, the default is Punch.");
            ui.label(game().hit_gems(true).map(|g|g.name.as_str()).collect::<Vec<_>>().join(", "));
            ui.label("Crossbow ammunition uses Fire for sustained DPS or Load ammunition for the non-damaging action. Grenades use cooldowns. Choose a firing part in Skills. Multiple hits are calculated separately.");
            ui.label("Choose one supported part and one support per family. Quality is supported for selected skills, including extra bolts and grenade cooldowns. Unsupported quality disables the estimate.");
        });
        ui.collapsing("Supported spell combinations",|ui| {
            ui.label(game().hit_gems(false).map(|g|g.name.as_str()).collect::<Vec<_>>().join(", "));
            ui.label("Essence Drain and Soulrend have a choice of projectile or damage over time in Skills. Use the part selector for explosions, infusions and other supported hits. Compatible supports are highlighted in Skills. Use one gem per support family. Unsupported quality disables the estimate.");
        });
        ui.separator();
        ui.strong("Resistances");
        Grid::new("resistances")
            .spacing([28., 6.])
            .striped(true)
            .show(ui, |ui| {
                for label in ["Type", "Effective", "Uncapped", "Over cap", "Missing"] {
                    ui.colored_label(MUTED, label);
                }
                ui.end_row();
                for (i, name) in ["Fire", "Cold", "Lightning", "Chaos"].iter().enumerate() {
                    ui.label(*name);
                    ui.strong(format!("{}%", stats.resistances[i]));
                    for value in [stats.resist_totals[i], stats.overcap[i], stats.missing[i]] {
                        ui.label(format!("{value}%"));
                    }
                    ui.end_row();
                }
            });
        ui.separator();
    }
    fn monster_picker(&mut self, ui: &mut Ui, index: usize) {
        let selected = self.build.selected_monster(index);
        let label = selected
            .and_then(|key| game().monster_name(key))
            .unwrap_or("Choose a monster");
        let mut choice = None;
        ComboBox::from_id_salt("monster")
            .close_behavior(PopupCloseBehavior::CloseOnClickOutside)
            .width(ui.available_width().min(330.))
            .selected_text(label)
            .show_ui(ui, |ui| {
                ui.add(
                    TextEdit::singleline(&mut self.monster_search)
                        .hint_text("Filter by name or monster ID"),
                );
                let query = self.monster_search.trim().to_lowercase();
                let mut entries: Vec<_> = game()
                    .monsters()
                    .filter(|(id, name, _)| {
                        query.is_empty()
                            || name.to_lowercase().contains(&query)
                            || id.to_lowercase().contains(&query)
                    })
                    .collect();
                entries.sort_unstable_by_key(|(id, name, _)| (*name, *id));
                if entries.is_empty() {
                    ui.weak("No matching monsters");
                }
                for (i, &(key, name, supported)) in entries.iter().enumerate() {
                    let mut text = name.to_owned();
                    if (i > 0 && entries[i - 1].1 == name)
                        || entries.get(i + 1).is_some_and(|e| e.1 == name)
                    {
                        text.push_str(" · ");
                        text.push_str(key.rsplit('/').next().unwrap_or(key));
                    }
                    if !supported {
                        text.push_str(" · hit unavailable");
                    }
                    if ui
                        .selectable_label(selected == Some(key), text)
                        .on_hover_text(key)
                        .clicked()
                    {
                        choice = Some(key);
                        ui.memory_mut(|mem| mem.close_popup());
                    }
                }
            })
            .response
            .on_hover_text(selected.unwrap_or("Select the monster for this gem"));
        if let Some(key) = choice {
            self.build.set_monster(index, key);
            self.monster_search.clear();
        }
        if let Some(current) = self.build.monster_action(index)
            && self.build.monster_choices(index).nth(1).is_some()
        {
            let mut action = current;
            let label = self
                .build
                .monster_choices(index)
                .nth(current - 1)
                .unwrap()
                .1;
            ComboBox::from_id_salt(("monster_action", index))
                .width(ui.available_width().min(330.))
                .selected_text(format!("Action {current} · {label}"))
                .show_ui(ui, |ui| {
                    for (n, name, available) in self.build.monster_choices(index) {
                        let status = if available { "" } else { " · unavailable" };
                        ui.selectable_value(&mut action, n, format!("{n} · {name}{status}"));
                    }
                });
            if action != current {
                self.build.set_monster_action(index, action);
            }
        }
    }
    fn summon_picker(&mut self, ui: &mut Ui, index: usize) {
        if self.build.summon_types(index).nth(1).is_some()
            && let Some(current) = self.build.selected_summon(index)
        {
            let mut selected = current;
            let label = self
                .build
                .summon_types(index)
                .find(|(id, _)| *id == current)
                .map_or(current, |(_, name)| name);
            ComboBox::from_id_salt(("summon_type", index))
                .width(ui.available_width().min(330.))
                .selected_text(label)
                .show_ui(ui, |ui| {
                    for (key, name) in self.build.summon_types(index) {
                        ui.selectable_value(&mut selected, key, name);
                    }
                });
            if selected != current {
                self.build.set_summon_type(index, selected);
            }
        }
        let Some(current) = self.build.minion_action(index) else {
            return;
        };
        if self.build.minion_choices(index).nth(1).is_none() {
            return;
        }
        let mut selected = current;
        let title = self
            .build
            .minion_choices(index)
            .find(|&(n, p, _)| (n, p) == current)
            .map_or("Unavailable action", |(_, _, label)| label);
        ComboBox::from_id_salt(("summon_action", index))
            .width(ui.available_width().min(330.))
            .selected_text(title)
            .show_ui(ui, |ui| {
                for (action, part, title) in self.build.minion_choices(index) {
                    ui.selectable_value(&mut selected, (action, part), title);
                }
            });
        if selected != current {
            self.build.set_minion_action(index, selected.0, selected.1);
        }
    }
    fn skills(&mut self, ui: &mut Ui) {
        ui.colored_label(
            MUTED,
            "Gold names have a damage calculation or can support the selected skill. Other gems can still be saved.",
        );
        let skills = self.build.skills();
        self.group = self.group.min(skills.len().saturating_sub(1));
        ui.columns(2, |cols| {
            let left = &mut cols[0];
            left.strong("Socket groups");
            ScrollArea::vertical().id_salt("groups").show(left, |ui| {
                if skills.is_empty() {
                    ui.label("Choose an active gem to start a skill group.");
                }
                let mut remove = None;
                for (i, skill) in skills.iter().enumerate() {
                    ui.push_id(i, |ui| {
                        let name = skill
                            .gems
                            .first()
                            .map_or("Empty group", |g| g.name.as_str());
                        if ui
                            .selectable_label(i == self.group, format!("{}    {name}", i + 1))
                            .clicked()
                        {
                            self.group = i
                        }
                        ui.horizontal_wrapped(|ui|{
                            ui.colored_label(MUTED,"Weapon sets");
                            let mut sets=skill.weapon_sets;
                            let count=self.stats.weapon_set_count as usize;
                            for n in 0..count{
                                let locked=skill.item_slot.as_deref().is_some_and(|slot|slot.starts_with("Weapon "));
                                let can_change=!locked && (!sets[n]||sets[..count].iter().filter(|&&on|on).count()>1);
                                ui.add_enabled(can_change,Checkbox::new(&mut sets[n],(n+1).to_string()));
                            }
                            if sets!=skill.weapon_sets{
                                if count==2{sets[2]=sets[0]&&sets[1];}
                                self.build.set_group_weapon_sets(i,sets);
                            }
                        });
                        ui.horizontal_wrapped(|ui|{
                            let mut included=skill.full_dps;
                            if ui.checkbox(&mut included,"Include in Full DPS").changed(){
                                self.build.include_in_full_dps(i,included);
                            }
                            if included && skill.summon_count.is_none(){
                                let mut count=skill.count;
                                if ui.add(DragValue::new(&mut count).prefix("Count ")).changed(){
                                    self.build.set_group_count(i,count);
                                }
                            }
                        });
                        if skill.gems.first().is_some_and(|g| matches!(g.skill.as_str(),"SummonSpectrePlayer"|"SummonBeastPlayer")){
                            self.monster_picker(ui,i);
                        } else {
                            self.summon_picker(ui,i);
                        }
                        if let Some(mut count)=skill.summon_count
                            && ui.add(DragValue::new(&mut count).prefix("Minions ")).changed() {
                            self.build.set_summon_count(i,count);
                        }
                        if let Some((selected,actions))=self.build.support_actions(i){
                            ui.horizontal_wrapped(|ui|{
                                ui.colored_label(MUTED,"Action");
                                for (index,name) in actions.into_iter().enumerate(){
                                    if ui.selectable_label(selected==index+1,name).clicked(){self.build.set_support_action(i,index+1);}
                                }
                            });
                        }
                        if let Some(action)=skill.meta_action {
                            let mut next=action;
                            ui.horizontal_wrapped(|ui|{
                                ui.colored_label(MUTED,"Active skill");
                                let choices=self.build.meta_choices(i);
                                if choices.is_empty(){ui.label("Choose Socket beside an eligible skill.");}
                                for (number,name,enabled) in choices{
                                    ui.add_enabled_ui(enabled,|ui|{
                                        ui.selectable_value(&mut next,number,name);
                                    });
                                }
                            });
                            if next!=action {self.build.set_meta_spell(i,next);}
                        }
                        if let Some(mut part)=skill.part && skill.loading!=Some(true)
                            && let Some(id)=self.build.part_skill(i) {
                            ui.horizontal_wrapped(|ui|{
                                for (index,label) in game().skill_parts(id) {
                                    ui.selectable_value(&mut part,index,label);
                                }
                            });
                            if Some(part)!=skill.part {self.build.set_skill_part(i,part);}
                        }
                        if let Some(mut dot)=skill.dot {
                            ui.horizontal(|ui|{
                                ui.selectable_value(&mut dot,false,"Projectile");
                                ui.selectable_value(&mut dot,true,"Damage over time");
                            });
                            if Some(dot)!=skill.dot {self.build.set_dot_part(i,dot);}
                        }
                        for (j, gem) in skill.gems.iter().enumerate() {
                            let mut edit = gem.clone();
                            ui.horizontal_wrapped(|ui| {
                                let granted=(skill.tree_node.is_some() || skill.item_slot.is_some()) && j==0;
                                if granted {
                                    let mut enabled=skill.enabled;
                                    if ui.checkbox(&mut enabled,&gem.name).changed() {
                                        self.build.set_group_enabled(i,enabled);
                                    }
                                    if let Some(slot)=&skill.item_slot {
                                        ui.weak(format!("Lv {} · {slot}",gem.level)).on_hover_text("The item grants this skill. Check Calcs for the level your character can use.");
                                    } else {
                                        ui.weak(format!("Lv {} · Passive tree",gem.level)).on_hover_text("Level scales with character level. Refund the passive to remove this skill.");
                                    }
                                } else {
                                    ui.checkbox(&mut edit.enabled, &gem.name);
                                }
                                if let Some((name,enabled))=&mut edit.global_effect {
                                    ui.checkbox(enabled,*name);
                                }
                                if !granted {
                                    ui.add(DragValue::new(&mut edit.level).range(1..=40).prefix("Lv "));
                                    ui.add(DragValue::new(&mut edit.quality).range(0..=100).prefix("Q "));
                                }
                                if let Some(count)=&mut edit.stages && let Some(limit)=game().stage_limit_at_quality(&gem.skill,edit.quality){
                                    ui.add(DragValue::new(count).range(1..=limit).prefix("Stages "));
                                }
                                if !granted && ui.small_button("Remove").clicked() {
                                    remove = Some((i, j))
                                }
                            });
                            if &edit != gem {
                                self.build.update_gem(i, j, &edit)
                            }
                        }
                        ui.separator();
                    });
                }
                if let Some((i, j)) = remove {
                    self.build.remove_gem(i, j)
                }
            });
            let right = &mut cols[1];
            let previous = self.support;
            right.horizontal(|ui| {
                ui.selectable_value(&mut self.support, false, "Active skills");
                ui.selectable_value(&mut self.support, true, "Supports");
            });
            let search = right.add(
                TextEdit::singleline(&mut self.gem_search)
                    .hint_text("Search gems or tags")
                    .desired_width(f32::INFINITY),
            );
            if search.changed() || previous != self.support {
                self.gems = None
            }
            let gems = self.gems.get_or_insert_with(|| {
                let query = self.gem_search.to_lowercase();
                game()
                    .gems
                    .iter()
                    .filter(|g| {
                        (g.kind == "Support") == self.support
                            && (query.is_empty()
                                || g.name.to_lowercase().contains(&query)
                                || g.tags.to_lowercase().contains(&query))
                    })
                    .collect()
            });
            if gems.is_empty() {
                right.label("No matching gems.");
            }
            ScrollArea::vertical()
                .id_salt("gems")
                .show_rows(right, 30., gems.len(), |ui, rows| {
                    for i in rows {
                        let g = gems[i];
                        let active=skills.get(self.group).and_then(|s|s.gems.iter().find(|g|game().is_meta(&g.skill)).or_else(||s.gems.first())).map(|g|g.skill.as_str());
                        ui.horizontal(|ui| {
                            if active.is_some_and(|id| game().meta_accepts(id,&g.skill)) && ui.button("Socket").clicked(){
                                match self.build.add_gem(g,Some(self.group)){
                                    Ok(())=>if let Some(&(action,_,_))=self.build.meta_choices(self.group).last(){
                                        self.build.set_meta_spell(self.group,action);
                                    },
                                    Err(msg)=>self.notice=msg,
                                }
                            }
                            if ui
                                .add_enabled(
                                    !self.support || !skills.is_empty(),
                                    Button::new("Add"),
                                )
                                .clicked()
                            {
                                if let Err(msg) =
                                    self.build.add_gem(g, self.support.then_some(self.group))
                                {
                                    self.notice = msg
                                } else if !self.support {
                                    self.group = skills.len()
                                }
                            }
                            if game().is_energy_trigger(&g.skill) || (game().is_energy_support(&g.skill)&&active.is_some_and(|id|game().is_energy_trigger(id))) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Energy and trigger frequency are available for compatible socketed spells.");
                            } else if game().link_only_support(&g.skill) && game().supports_hit(g,active) {
                                ui.colored_label(MUTED,&g.name).on_hover_text("Skill types, link colour and cost only. This PoB version has no calculation for the listed effect.");
                            } else if game().supports_hit(g,active) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Calculation available with compatible equipment, quality and supports.");
                            } else if game().has_mark(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("The mark effect is included in Calcs. Triggered actions may be unavailable.");
                            } else if game().has_curse(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Curse effect is included in Calcs when active and within the curse limit.");
                            } else if game().supports_utility(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Cast timing and resource costs are available. Additional effects may be missing.");
                            } else if game().has_remnant(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Select the skill to see the remnant effect in Calcs. Pickup frequency is not estimated.");
                            } else if game().has_barrier(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Motes from enabled skill gems in all weapon sets affect life, defences and regeneration.");
                            } else if game().has_aura(&g.skill) {
                                ui.colored_label(GOLD,&g.name).on_hover_text("Calcs includes the aura effect or linked curses while active.");
                            } else if game().has_base_reservation(&g.skill) || (g.kind=="Support" && game().supports_reservation(&g.skill,active)) {
                                ui.label(&g.name).on_hover_text("Reservation is calculated for compatible groups. The skill’s other effects may be missing.");
                            } else {
                                ui.label(&g.name).on_hover_text("No direct hit estimate for this gem or combination.");
                            }
                            ui.add(
                                Label::new(
                                    RichText::new(format!("{}  ·  {}", g.kind, g.tags))
                                        .small()
                                        .color(MUTED),
                                )
                                .truncate(),
                            )
                            .on_hover_text(format!("{}   ·   {}\n{}", g.kind, g.variant, g.tags));
                        });
                    }
                });
        });
    }
    fn items(&mut self, ui: &mut Ui) {
        ui.colored_label(MUTED,"Assign gear to a slot or jewel to an allocated socket. Unspecified rolls use the midpoint. Check Calcs for skipped modifiers.");
        ui.columns(2, |cols| {
            let left = &mut cols[0];
            left.strong("Build items");
            left.add_sized(
                [left.available_width(), 115.],
                TextEdit::multiline(&mut self.paste)
                    .hint_text("Paste an item starting with Item Class or Rarity"),
            );
            if left.button("Add item").clicked() {
                match self.build.add_item(&self.paste) {
                    Ok(_) => self.paste.clear(),
                    Err(e) => self.notice = e,
                }
            }
            ScrollArea::vertical().id_salt("items").show(left, |ui| {
                for item in self.build.items() {
                    ui.separator();
                    if item.is_jewel() {
                        let mut socket = item.jewel_socket;
                        ui.horizontal(|ui| {
                            ComboBox::from_id_salt(&item.id)
                                .width(133.)
                                .selected_text(socket.map_or_else(
                                    || "Unsocketed".into(),
                                    |id| format!("Socket {id}"),
                                ))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut socket, None, "Unsocketed");
                                    for id in self.build.plan.allocated().filter(|&id| {
                                        game()
                                            .node(id)
                                            .is_some_and(|n| n.kind == pob_core::Kind::Socket)
                                    }) {
                                        ui.selectable_value(
                                            &mut socket,
                                            Some(id),
                                            format!("Socket {id}"),
                                        );
                                    }
                                });
                            ui.add(
                                Label::new(item.raw.lines().nth(1).unwrap_or("Jewel")).truncate(),
                            )
                            .on_hover_text(&item.raw);
                        });
                        if socket != item.jewel_socket
                            && let Err(message) = self.build.socket_jewel(&item.id, socket)
                        {
                            self.notice = message;
                        }
                        if socket.is_some_and(|id| !self.build.plan.contains(id)) {
                            ui.small("Inactive until this socket is allocated.");
                        }
                    } else {
                        let mut slot = item.slot.clone();
                        ui.horizontal(|ui| {
                            ComboBox::from_id_salt(&item.id)
                                .width(133.)
                                .selected_text(slot.as_deref().unwrap_or("Unequipped"))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut slot, None, "Unequipped");
                                    for s in &game().slots {
                                        ui.selectable_value(&mut slot, Some(s.clone()), s);
                                    }
                                });
                            if let Some(name) = item.slot.as_deref()
                                && (name.starts_with("Flask ") || name.starts_with("Charm "))
                            {
                                let mut active = self.build.slot_active(name);
                                if ui.checkbox(&mut active, "Active").changed() {
                                    self.build.set_slot_active(name, active);
                                }
                            }
                            ui.add(
                                Label::new(item.raw.lines().nth(1).unwrap_or("Item")).truncate(),
                            )
                            .on_hover_text(&item.raw);
                        });
                        if slot != item.slot {
                            self.build.equip(&item.id, slot.as_deref())
                        }
                    }
                    ui.collapsing(format!("Item {} details", item.id), |ui| {
                        ui.label(&item.raw);
                    });
                }
            });
            let right = &mut cols[1];
            right.strong("Unique items");
            let search = right.add(
                TextEdit::singleline(&mut self.item_search)
                    .hint_text("Search uniques, bases or modifiers")
                    .desired_width(f32::INFINITY),
            );
            if search.changed() {
                self.uniques = None
            }
            let items = self.uniques.get_or_insert_with(|| {
                let query = self.item_search.to_lowercase();
                game()
                    .uniques
                    .iter()
                    .filter(|raw| query.is_empty() || raw.to_lowercase().contains(&query))
                    .map(String::as_str)
                    .collect()
            });
            if items.is_empty() {
                right.label("No matching uniques.");
            }
            ScrollArea::vertical().id_salt("uniques").show_rows(
                right,
                30.,
                items.len(),
                |ui, rows| {
                    for i in rows {
                        let raw = items[i];
                        ui.horizontal(|ui| {
                            if ui.button("Add").clicked()
                                && let Err(e) =
                                    self.build.add_item(&format!("Rarity: UNIQUE\n{raw}"))
                            {
                                self.notice = e
                            }
                            ui.add(
                                Label::new(RichText::new(raw.lines().next().unwrap()).color(GOLD))
                                    .truncate(),
                            )
                            .on_hover_text(raw);
                        });
                    }
                },
            );
        });
    }
}
