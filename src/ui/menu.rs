// Copyright (c) 2027 Bolle - https://github.com/Bolle1987
use super::*;
use collections::{EMPTY_LIST, FIRST_LIST, SAVE_LIST};

pub(super) const MENU_FIRST: usize = 20000;
const EMPTY: usize = MENU_FIRST;
const SAVE_AS: usize = MENU_FIRST + 1;
const IMPORT_CMD: usize = MENU_FIRST + 2;
const IMPORT_RCJ: usize = MENU_FIRST + 3;
const EXPORT_CMD: usize = MENU_FIRST + 4;
const EXPORT_RCJ: usize = MENU_FIRST + 5;
const EXIT: usize = MENU_FIRST + 6;
const ADD: usize = MENU_FIRST + 10;
const ADD_MONITOR: usize = MENU_FIRST + 11;
const CHANGE: usize = MENU_FIRST + 12;
const COPY: usize = MENU_FIRST + 13;
const DELETE: usize = MENU_FIRST + 14;
const RAISE: usize = MENU_FIRST + 15;
const LOWER: usize = MENU_FIRST + 16;
const MARK_ALL: usize = MENU_FIRST + 17;
const CHECK: usize = MENU_FIRST + 18;
const UNCHECK: usize = MENU_FIRST + 19;
const TARGETS: usize = MENU_FIRST + 20;
const OPTIONS: usize = MENU_FIRST + 21;
const SHOW_PREVIEW: usize = MENU_FIRST + 30;
const START: usize = MENU_FIRST + 31;
const START_MARKED: usize = MENU_FIRST + 32;
const COPY_LINE: usize = MENU_FIRST + 37;
const SAVE_LINE: usize = MENU_FIRST + 38;
const SETTINGS_WINDOW: usize = MENU_FIRST + 40;
const ABOUT: usize = MENU_FIRST + 41;
const MANUAL: usize = MENU_FIRST + 42;
const CHECK_UPDATES: usize = MENU_FIRST + 43;
const LISTS: usize = MENU_FIRST + 100;

const UAH_DRAW_MENU: u32 = 0x0091;
const UAH_DRAW_MENU_ITEM: u32 = 0x0092;

#[repr(C)]
struct UahMenu {
    menu: HMENU,
    dc: HDC,
    flags: u32,
}

#[repr(C)]
struct UahDrawMenuItem {
    item: DRAWITEMSTRUCT,
    menu: UahMenu,
    position: i32,
    metrics: [u32; 8],
    popup: [u32; 5],
}

#[derive(Clone, Copy)]
struct BarColors {
    bar: u32,
    hot: u32,
    open: u32,
    ink: u32,
    muted: u32,
}

thread_local! {
    static DARK_BAR: Cell<Option<BarColors>> = const { Cell::new(None) };
    static KEYBOARD: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn keyboard_cues(shown: bool) {
    KEYBOARD.with(|cell| cell.set(shown));
}

unsafe fn fill(dc: HDC, area: &RECT, color: u32) {
    let brush = CreateSolidBrush(color);
    FillRect(dc, area, brush);
    DeleteObject(brush);
}

pub(super) unsafe fn paint_bar(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
    let colors = DARK_BAR.with(Cell::get)?;
    match message {
        UAH_DRAW_MENU => {
            let menu = &*(l as *const UahMenu);
            let mut info = MENUBARINFO {
                cbSize: size_of::<MENUBARINFO>() as u32,
                ..zeroed()
            };
            GetMenuBarInfo(hwnd, OBJID_MENU, 0, &mut info);
            let mut window = RECT::default();
            GetWindowRect(hwnd, &mut window);
            let mut bar = info.rcBar;
            OffsetRect(&mut bar, -window.left, -window.top);
            fill(menu.dc, &bar, colors.bar);
            Some(1)
        }
        UAH_DRAW_MENU_ITEM => {
            let draw = &*(l as *const UahDrawMenuItem);
            let state = draw.item.itemState;
            let mut text = [0u16; 128];
            let mut info = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_STRING,
                dwTypeData: text.as_mut_ptr(),
                cch: (text.len() - 1) as u32,
                ..zeroed()
            };
            GetMenuItemInfoW(draw.menu.menu, draw.position as u32, 1, &mut info);
            let background = if state & ODS_SELECTED != 0 {
                colors.open
            } else if state & ODS_HOTLIGHT != 0 {
                colors.hot
            } else {
                colors.bar
            };
            let mut area = draw.item.rcItem;
            fill(draw.menu.dc, &area, background);
            SetBkMode(draw.menu.dc, TRANSPARENT as i32);
            SetTextColor(
                draw.menu.dc,
                if state & (ODS_GRAYED | ODS_DISABLED | ODS_INACTIVE) != 0 {
                    colors.muted
                } else {
                    colors.ink
                },
            );
            let prefix = if state & ODS_NOACCEL != 0 && !KEYBOARD.with(Cell::get) {
                DT_HIDEPREFIX
            } else {
                0
            };
            DrawTextW(
                draw.menu.dc,
                text.as_ptr(),
                info.cch as i32,
                &mut area,
                DT_CENTER | DT_SINGLELINE | DT_VCENTER | prefix,
            );
            Some(1)
        }
        WM_NCPAINT | WM_NCACTIVATE => {
            let result = DefWindowProcW(hwnd, message, w, l);
            if GetMenu(hwnd).is_null() {
                return Some(result);
            }
            let mut client = RECT::default();
            GetClientRect(hwnd, &mut client);
            let mut corners = [
                POINT {
                    x: client.left,
                    y: client.top,
                },
                POINT {
                    x: client.right,
                    y: client.bottom,
                },
            ];
            ClientToScreen(hwnd, &mut corners[0]);
            ClientToScreen(hwnd, &mut corners[1]);
            let mut window = RECT::default();
            GetWindowRect(hwnd, &mut window);
            let line = RECT {
                left: corners[0].x - window.left,
                top: corners[0].y - window.top - 1,
                right: corners[1].x - window.left,
                bottom: corners[0].y - window.top,
            };
            let dc = GetWindowDC(hwnd);
            fill(dc, &line, colors.bar);
            ReleaseDC(hwnd, dc);
            Some(result)
        }
        _ => None,
    }
}

impl App {
    fn menu_titles(&self) -> [&'static str; 5] {
        [
            self.tr("&Datei", "&File"),
            self.tr("&Bearbeiten", "&Edit"),
            self.tr("&Ausführen", "&Run"),
            self.tr("E&xtras", "&Tools"),
            self.tr("&Hilfe", "&Help"),
        ]
    }

    pub(super) unsafe fn create_menu_bar(&mut self) {
        let bar = CreateMenu();
        for (index, title) in self.menu_titles().into_iter().enumerate() {
            let popup = CreatePopupMenu();
            self.menus[index] = popup;
            AppendMenuW(bar, MF_POPUP, popup as usize, wide(title).as_ptr());
        }
        let old = std::mem::replace(&mut self.menu_bar, bar);
        let shown = !GetMenu(self.hwnd).is_null();
        if shown || self.data.preferences.menu_bar {
            SetMenu(self.hwnd, bar);
        }
        if !old.is_null() {
            DestroyMenu(old);
        }
    }

    pub(super) unsafe fn theme_menu_bar(&self) {
        let theme = &self.theme;
        DARK_BAR.with(|colors| {
            colors.set(theme.dark.then_some(BarColors {
                bar: theme.chrome,
                hot: rgb(45, 57, 74),
                open: theme.line,
                ink: theme.ink,
                muted: theme.faint,
            }))
        });
        if !GetMenu(self.hwnd).is_null() {
            DrawMenuBar(self.hwnd);
        }
    }

    pub(super) unsafe fn show_menu_bar(&self, shown: bool) {
        let attached = !GetMenu(self.hwnd).is_null();
        if attached == shown {
            return;
        }
        SetMenu(self.hwnd, if shown { self.menu_bar } else { null_mut() });
        self.layout();
        RedrawWindow(
            self.hwnd,
            null(),
            null_mut(),
            RDW_FRAME | RDW_INVALIDATE | RDW_ERASENOW,
        );
    }

    pub(super) unsafe fn reveal_menu_bar(&self) {
        self.show_menu_bar(true);
    }

    pub(super) unsafe fn conceal_menu_bar(&self) {
        if !self.data.preferences.menu_bar {
            self.show_menu_bar(false);
        }
    }

    pub(super) unsafe fn fill_menu(&self, menu: HMENU) -> bool {
        let Some(index) = self.menus.iter().position(|&item| item == menu) else {
            return false;
        };
        while GetMenuItemCount(menu) > 0 {
            DeleteMenu(menu, 0, MF_BYPOSITION);
        }
        self.fill_menu_items(menu, index);
        true
    }

    pub(super) unsafe fn main_menu(&mut self) {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        for (index, title) in self.menu_titles().into_iter().take(3).enumerate() {
            let popup = CreatePopupMenu();
            self.fill_menu_items(popup, index);
            AppendMenuW(menu, MF_POPUP, popup as usize, wide(title).as_ptr());
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        self.fill_menu_items(menu, 3);
        AppendMenuW(
            menu,
            MF_STRING,
            MANUAL,
            wide(self.tr("&Handbuch\tF1", "&Manual\tF1")).as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING | if self.unattended { MF_GRAYED } else { 0 },
            CHECK_UPDATES,
            wide(self.tr("Nach &Updates suchen", "Check for &updates")).as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            ABOUT,
            wide(self.tr("&Über bRoboCopy", "&About bRoboCopy")).as_ptr(),
        );
        let mut anchor = RECT::default();
        GetWindowRect(self.controls[MAIN_MENU], &mut anchor);
        self.open_popup(
            PopupKind::Menu,
            menu,
            TPM_RIGHTALIGN | TPM_TOPALIGN,
            anchor.right,
            anchor.bottom,
        );
    }

    unsafe fn fill_menu_items(&self, menu: HMENU, index: usize) {
        let append = |id: usize, label: &str, enabled: bool| {
            AppendMenuW(
                menu,
                MF_STRING | if enabled { 0 } else { MF_GRAYED },
                id,
                wide(label).as_ptr(),
            );
        };
        let separator = || {
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
        };
        let enabled = |id: usize| IsWindowEnabled(self.controls[id]) != 0;
        let main = self.main_view() && self.editing.is_none();
        let idle = main && self.work.is_none();
        let job = self.job_index.filter(|&index| index < self.data.jobs.len());
        let marked = self.marked_jobs().len();
        match index {
            0 => {
                append(EMPTY, self.tr("&Neue leere Liste…", "&New empty list…"), idle);
                let lists = CreatePopupMenu();
                self.fill_list_menu(lists, LISTS as i32);
                AppendMenuW(
                    menu,
                    MF_POPUP
                        | if idle && !self.data.lists.is_empty() {
                            0
                        } else {
                            MF_GRAYED
                        },
                    lists as usize,
                    wide(self.tr("Liste ö&ffnen", "&Open list")).as_ptr(),
                );
                append(
                    SAVE_AS,
                    self.tr(
                        "Liste &speichern unter…\tStrg+Umschalt+S",
                        "Save list &as…\tCtrl+Shift+S",
                    ),
                    idle,
                );
                separator();
                append(
                    IMPORT_CMD,
                    self.tr("&CMD oder BAT importieren…", "Import &CMD or BAT…"),
                    idle,
                );
                append(
                    IMPORT_RCJ,
                    self.tr("&RCJ-Auftrag importieren…", "Import &RCJ job…"),
                    idle,
                );
                append(
                    EXPORT_CMD,
                    self.tr(
                        "Auftragsliste als CMD e&xportieren…",
                        "&Export job list as CMD…",
                    ),
                    idle && !self.data.jobs.is_empty(),
                );
                append(
                    EXPORT_RCJ,
                    self.tr(
                        "Markierten Auftrag als RCJ ex&portieren…",
                        "Export selected &job as RCJ…",
                    ),
                    idle && job.is_some(),
                );
                separator();
                append(EXIT, self.tr("&Beenden\tAlt+F4", "E&xit\tAlt+F4"), true);
            }
            1 => {
                append(ADD, self.tr("&Neuer Auftrag…\tStrg+N", "&New job…\tCtrl+N"), main && enabled(NEW));
                append(
                    ADD_MONITOR,
                    self.tr("Neuer &Überwachungsauftrag…", "New &monitoring job…"),
                    main && enabled(NEW),
                );
                append(CHANGE, self.tr("&Bearbeiten…\tEingabe", "&Edit…\tEnter"), main && enabled(EDIT));
                append(
                    COPY,
                    self.tr("&Duplizieren\tStrg+D", "&Duplicate\tCtrl+D"),
                    main && enabled(DUPLICATE),
                );
                append(
                    DELETE,
                    self.tr("&Entfernen…\tEntf", "&Remove…\tDel"),
                    main && enabled(REMOVE),
                );
                separator();
                append(RAISE, self.tr("Nach &oben\tAlt+↑", "Move &up\tAlt+Up"), main && enabled(UP));
                append(
                    LOWER,
                    self.tr("Nach &unten\tAlt+↓", "Move do&wn\tAlt+Down"),
                    main && enabled(DOWN),
                );
                separator();
                append(
                    MARK_ALL,
                    self.tr("Alle &markieren\tStrg+A", "Select &all\tCtrl+A"),
                    main && !self.data.jobs.is_empty(),
                );
                let acted = main && !self.acted_jobs().is_empty();
                append(
                    CHECK,
                    self.tr("Markierte &anhaken\tLeertaste", "&Check selected\tSpace"),
                    acted,
                );
                append(
                    UNCHECK,
                    self.tr("Markierte abha&ken", "Unc&heck selected"),
                    acted,
                );
                separator();
                let single = marked == 1;
                append(
                    TARGETS,
                    if single {
                        self.tr("&Zielpfad des markierten ändern…", "Change des&tination of selected…")
                    } else {
                        self.tr("&Zielpfade der markierten ändern…", "Change des&tinations of selected…")
                    },
                    idle && marked > 0,
                );
                append(
                    OPTIONS,
                    if single {
                        self.tr("O&ptionen des markierten ändern…", "Change &options of selected…")
                    } else {
                        self.tr("O&ptionen der markierten ändern…", "Change &options of selected…")
                    },
                    idle && marked > 0,
                );
            }
            2 => {
                append(
                    SHOW_PREVIEW,
                    self.tr("&Vorschau\tF5", "&Preview\tF5"),
                    main && enabled(PREVIEW),
                );
                append(
                    START,
                    self.tr("&Ausführen\tStrg+F5", "&Run\tCtrl+F5"),
                    main && enabled(RUN),
                );
                append(
                    START_MARKED,
                    self.tr("&Markierte ausführen", "Run &selected"),
                    idle && self.selected_row().is_some(),
                );
                separator();
                let row = main && self.selected_row().is_some();
                append(COPY_LINE, self.tr("Befehl &kopieren", "&Copy command"), row);
                append(
                    SAVE_LINE,
                    self.tr("Befehl als CMD sp&eichern…", "Save command as C&MD…"),
                    main && self.monitor_index.is_none() && job.is_some(),
                );
            }
            3 => append(
                SETTINGS_WINDOW,
                self.tr("&Optionen…\tStrg+,", "&Options…\tCtrl+,"),
                idle,
            ),
            _ => {
                append(MANUAL, self.tr("&Handbuch\tF1", "&Manual\tF1"), true);
                separator();
                append(
                    CHECK_UPDATES,
                    self.tr("Nach &Updates suchen", "Check for &updates"),
                    !self.unattended,
                );
                append(
                    ABOUT,
                    self.tr("Ü&ber bRoboCopy", "&About bRoboCopy"),
                    true,
                );
            }
        }
    }

    pub(super) fn open_manual(&self, window: HWND) {
        let anchor = if !window.is_null() && window == self.options_window {
            "options"
        } else if !window.is_null() && window == self.editor_window {
            match self.editing {
                Some(Edit::Monitor(_)) => "monitoring",
                _ => help::EDITOR_ANCHORS[self.active_section.get().min(help::EDITOR_ANCHORS.len() - 1)],
            }
        } else if self.view == View::Preview {
            "preview"
        } else if self.dock_tab == TAB_HISTORY {
            "history"
        } else {
            "main-window"
        };
        help::open(self.hwnd, anchor, self.lang);
    }

    pub(super) unsafe fn menu_command(&mut self, id: usize) {
        match id {
            EMPTY => self.collection_command(EMPTY_LIST),
            SAVE_AS => self.collection_command(SAVE_LIST),
            IMPORT_CMD => self.import_cmd(),
            IMPORT_RCJ => self.import_rcj(),
            EXPORT_CMD => self.export_cmd(),
            EXPORT_RCJ => self.export_rcj(),
            EXIT => {
                PostMessageW(self.hwnd, WM_CLOSE, 0, 0);
            }
            ADD => self.command(NEW, BN_CLICKED as i32),
            ADD_MONITOR => self.command(NEW_MONITOR, BN_CLICKED as i32),
            CHANGE => self.command(EDIT, BN_CLICKED as i32),
            COPY => self.command(DUPLICATE, BN_CLICKED as i32),
            DELETE => self.command(REMOVE, BN_CLICKED as i32),
            RAISE => self.command(UP, BN_CLICKED as i32),
            LOWER => self.command(DOWN, BN_CLICKED as i32),
            MARK_ALL => self.mark_all(),
            CHECK | UNCHECK => self.set_checks(&self.acted_jobs(), id == CHECK),
            TARGETS => self.change_targets(self.marked_jobs()),
            OPTIONS => self.change_options(self.marked_jobs()),
            SHOW_PREVIEW => self.command(PREVIEW, BN_CLICKED as i32),
            START => self.run_shortcut(),
            START_MARKED => self.run_marked(),
            COPY_LINE => self.copy_command(),
            SAVE_LINE => self.export_selected_cmd(),
            SETTINGS_WINDOW => self.open_options(),
            MANUAL => self.open_manual(self.hwnd),
            CHECK_UPDATES if !self.unattended => self.updates.requested = true,
            ABOUT => win::about(self.hwnd, self.lang, self.theme.dark),
            id if id >= LISTS => self.collection_command(FIRST_LIST + (id - LISTS) as i32),
            _ => {}
        }
    }
}
