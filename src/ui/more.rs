// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use brobocopy::job_options::{Group, Junctions, Kind, SwitchSpec, ValueFormat, SWITCHES};

pub(super) const MORE_GROUP: usize = 108;
pub(super) const MORE_JUNCTIONS: usize = 116;
const MORE_JUNCTION_LABEL: usize = 115;
const MORE_GROUP_LABEL: usize = 117;
const FIRST: usize = file_lists::END;
const MON_COPY: usize = FIRST + SWITCHES.len() * 2;
const MON_COPY_FLAGS: &str = "DATSOUX";
pub(super) const END: usize = MON_COPY + 7;
pub(super) const COMBO_BOXES: [usize; 4] = [MORE_GROUP, MORE_JUNCTIONS, MIN_UNIT, MAX_UNIT];
const GROUPS: [Group; 5] = [
    Group::Filters,
    Group::Comparison,
    Group::Metadata,
    Group::Transfer,
    Group::Retry,
];

pub(super) fn option_input(index: usize) -> usize {
    FIRST + index * 2
}

impl App {
    pub(super) unsafe fn create_more(&mut self, check: u32, edit: u32, combo: u32) {
        for (id, class, label, style) in [
            (
                MORE_GROUP_LABEL,
                "Static",
                self.tr("Kategorie", "Category"),
                STATIC_LITERAL,
            ),
            (MORE_GROUP, "ComboBox", "", combo),
            (
                MORE_JUNCTION_LABEL,
                "Static",
                self.tr("Verknüpfungen", "Junctions"),
                STATIC_LITERAL,
            ),
            (MORE_JUNCTIONS, "ComboBox", "", combo),
        ] {
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                class,
                label,
                style,
                false,
            );
        }
        for (id, labels) in [
            (
                MORE_GROUP,
                GROUPS
                    .iter()
                    .map(|item| item.label(self.lang))
                    .collect::<Vec<_>>(),
            ),
            (
                MORE_JUNCTIONS,
                Junctions::OPTIONS
                    .iter()
                    .map(|item| item.label(self.lang))
                    .collect(),
            ),
        ] {
            for label in labels {
                SendMessageW(
                    self.controls[id],
                    CB_ADDSTRING,
                    0,
                    wide(label).as_ptr() as isize,
                );
            }
        }
        for (i, spec) in SWITCHES.iter().enumerate() {
            let input = option_input(i);
            let toggle = spec.kind == Kind::Toggle;
            let (class, style) = if toggle {
                ("Button", check)
            } else {
                ("Edit", edit)
            };
            self.controls[input] = win::control(
                self.hwnd,
                (CONTROL_ID + input) as i32,
                class,
                "",
                style,
                !toggle,
            );
            if !toggle {
                SendMessageW(
                    self.controls[input],
                    EM_SETCUEBANNER,
                    0,
                    wide(spec.kind.hint(self.lang)).as_ptr() as isize,
                );
            }
            self.controls[input + 1] = win::control(
                self.hwnd,
                (CONTROL_ID + input + 1) as i32,
                "Static",
                &format!("{} {}", spec.label(self.lang), spec.flag),
                STATIC_LITERAL | if toggle { STATIC_NOTIFY } else { 0 },
                false,
            );
        }
        for (index, letter) in MON_COPY_FLAGS.chars().enumerate() {
            let id = MON_COPY + index;
            self.controls[id] = win::control(
                self.hwnd,
                (CONTROL_ID + id) as i32,
                "Button",
                &letter.to_string(),
                check,
                false,
            );
        }
    }

    pub(super) unsafe fn load_switches(&self, options: &JobOptions) {
        let monitoring = matches!(self.editing, Some(Edit::Monitor(_)));
        win::combo_choose(self.controls[MORE_GROUP], 0);
        win::combo_choose(
            self.controls[MORE_JUNCTIONS],
            Junctions::OPTIONS
                .iter()
                .position(|&v| v == options.junctions)
                .unwrap_or(0),
        );
        for (i, spec) in SWITCHES.iter().enumerate() {
            let id = option_input(i);
            let value = options.value(spec.key);
            let blocked =
                monitoring && matches!(spec.key, Switch::ArchiveReset | Switch::SaveRetries);
            if spec.kind == Kind::Toggle {
                win::checkbox(self.controls[id], value.is_some());
            } else {
                win::set_text(self.controls[id], value.unwrap_or_default());
            }
            EnableWindow(self.controls[id], i32::from(!blocked));
            let reason = match (monitoring, spec.key) {
                (true, Switch::ArchiveReset) => self.tr(
                    " – ändert das Archivkennzeichen in der Quelle.",
                    " – changes the source archive attribute.",
                ),
                (true, Switch::SaveRetries) => self.tr(
                    " – ändert die Vorgaben für das aktuelle Windows-Konto.",
                    " – changes defaults for your Windows account.",
                ),
                (true, Switch::CopyFlags) => self.tr(
                    " – S, O und U ändern Zugriffsrechte und sind für die Überwachung gesperrt.",
                    " – S, O and U change permissions and are unavailable for monitoring.",
                ),
                (
                    _,
                    Switch::Log | Switch::AppendLog | Switch::UnicodeLog | Switch::AppendUnicodeLog,
                ) => self.tr(
                    " · {job} Auftragsname, {date} Datum",
                    " · {job} job name, {date} date",
                ),
                _ => "",
            };
            win::set_text(
                self.controls[id + 1],
                &format!("{} {}{reason}", spec.label(self.lang), spec.flag),
            );
        }
        let flags = options.value(Switch::CopyFlags).unwrap_or_default();
        for (index, letter) in MON_COPY_FLAGS.chars().enumerate() {
            win::checkbox(self.controls[MON_COPY + index], flags.contains(letter));
            EnableWindow(
                self.controls[MON_COPY + index],
                i32::from(!"SOU".contains(letter)),
            );
        }
    }

    pub(super) unsafe fn switch_value(&self, i: usize, spec: &SwitchSpec) -> Option<String> {
        let input = self.controls[option_input(i)];
        if spec.kind == Kind::Toggle {
            return win::checked(input).then(String::new);
        }
        let text = if matches!(self.editing, Some(Edit::Monitor(_)))
            && spec.key == Switch::CopyFlags
        {
            MON_COPY_FLAGS
                .chars()
                .enumerate()
                .filter_map(|(index, c)| win::checked(self.controls[MON_COPY + index]).then_some(c))
                .collect()
        } else {
            win::text(input)
        };
        (!text.trim().is_empty()).then_some(text)
    }

    pub(super) unsafe fn switch_options(&self) -> Result<JobOptions, (usize, String)> {
        let mut options = JobOptions::default();
        options.junctions =
            Junctions::OPTIONS[win::combo_selected(self.controls[MORE_JUNCTIONS]).min(3)];
        for (i, spec) in SWITCHES.iter().enumerate() {
            let value = self.switch_value(i, spec);
            options
                .set(spec.key, value.as_deref(), self.lang)
                .map_err(|error| (option_input(i), error))?;
        }
        Ok(options)
    }

    pub(super) unsafe fn switch_targets(&self) -> Vec<Target> {
        let monitoring = matches!(self.editing, Some(Edit::Monitor(_)));
        let junctions: Vec<Option<&str>> = Junctions::OPTIONS.iter().map(|option| option.argument()).collect();
        let mut targets = vec![self.labeled(5, MORE_GROUP_LABEL, MORE_GROUP, &[], "")];
        targets.extend(self.choices(5, MORE_GROUP_LABEL, MORE_GROUP, &[]));
        targets.push(self.labeled(5, MORE_JUNCTION_LABEL, MORE_JUNCTIONS, &[], "/XJ · /XJD · /XJF"));
        targets.extend(self.choices(5, MORE_JUNCTION_LABEL, MORE_JUNCTIONS, &junctions));
        for (i, spec) in SWITCHES.iter().enumerate() {
            let input = option_input(i);
            let (focus, mut row) = if monitoring && spec.key == Switch::CopyFlags {
                (MON_COPY, (MON_COPY..END).collect())
            } else {
                (input, vec![input])
            };
            row.push(input + 1);
            targets.push(Target {
                title: spec.label(self.lang).to_owned(),
                field: String::new(),
                flags: spec.flag.to_owned(),
                section: if spec.group == Group::Logging { 4 } else { 5 },
                focus,
                row,
            });
        }
        targets
    }

    pub(super) unsafe fn reveal_more(&self, control: usize) -> bool {
        if control == MORE_JUNCTIONS {
            win::combo_choose(self.controls[MORE_GROUP], 0);
            return true;
        }
        if (MON_COPY..END).contains(&control) {
            let copy = SWITCHES
                .iter()
                .position(|spec| spec.key == Switch::CopyFlags)
                .unwrap_or(0);
            return self.reveal_switch(option_input(copy));
        }
        self.reveal_switch(control)
    }

    pub(super) unsafe fn reveal_switch(&self, control: usize) -> bool {
        if !(FIRST..MON_COPY).contains(&control) {
            return false;
        }
        let spec = &SWITCHES[(control - FIRST) / 2];
        if let Some(group) = GROUPS.iter().position(|&g| g == spec.group) {
            win::combo_choose(self.controls[MORE_GROUP], group);
        }
        true
    }

    pub(super) unsafe fn layout_more(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        y: i32,
        width: i32,
    ) -> i32 {
        let field_x = x + self.label_width.get() + FIELD_GAP;
        let field_width = width - self.label_width.get() - FIELD_GAP;
        let mut y = y;
        let group = GROUPS[win::combo_selected(self.controls[MORE_GROUP]).min(GROUPS.len() - 1)];
        for (label, field) in [
            (MORE_GROUP_LABEL, MORE_GROUP),
            (MORE_JUNCTION_LABEL, MORE_JUNCTIONS),
        ] {
            if field == MORE_JUNCTIONS && group != Group::Filters {
                continue;
            }
            let bottom = layout.grid_label(label, x, y);
            layout.place(field, field_x, y, field_width.min(320), 160);
            y = bottom.max(y + EDITOR_FIELD_HEIGHT) + EDITOR_ROW_GAP + 2;
        }
        self.layout_switch_fields(layout, field_x, field_width, y, group)
    }

    pub(super) unsafe fn layout_switch_fields(
        &self,
        layout: &mut Layout<'_>,
        x: i32,
        width: i32,
        mut y: i32,
        group: Group,
    ) -> i32 {
        for (index, spec) in SWITCHES
            .iter()
            .enumerate()
            .filter(|(_, spec)| spec.group == group)
        {
            let id = option_input(index);
            if spec.kind == Kind::Toggle {
                y = layout.check_row(id, id + 1, x, y, width);
            } else {
                let top = layout.text_bottom(id + 1, x, y, width) + 2;
                if spec.key == Switch::CopyFlags && matches!(self.editing, Some(Edit::Monitor(_))) {
                    for i in 0..MON_COPY_FLAGS.len() {
                        layout.place(
                            MON_COPY + i,
                            x + i as i32 * 46,
                            top,
                            44,
                            EDITOR_FIELD_HEIGHT,
                        );
                    }
                } else {
                    let field_width = if matches!(spec.kind, Kind::Value(ValueFormat::LogPath)) {
                        width
                    } else {
                        width.min(220)
                    };
                    layout.place(id, x, top, field_width, EDITOR_FIELD_HEIGHT);
                }
                y = top + EDITOR_FIELD_HEIGHT + EDITOR_ROW_GAP;
            }
        }
        y
    }

    pub(super) unsafe fn more_command(&mut self, id: usize, notification: i32) -> bool {
        if id == MORE_GROUP && notification == CBN_SELCHANGE as i32 {
            self.layout_editor_window();
            return true;
        }
        if (FIRST..MON_COPY).contains(&id)
            && (id - FIRST) % 2 == 1
            && notification == BN_CLICKED as i32
        {
            let spec = &SWITCHES[(id - FIRST) / 2];
            let input = self.controls[id - 1];
            if spec.kind == Kind::Toggle && IsWindowEnabled(input) != 0 {
                win::checkbox(input, !win::checked(input));
                SetFocus(input);
            }
            return true;
        }
        false
    }
}
