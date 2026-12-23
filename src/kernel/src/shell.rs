//! Keyboard-operated home, disk browser and settings.
use crate::disk::{Entry, Fat16};
use crate::mouse::{self, Point};
use crate::{key, launch, log, present, wait_ms};
use crate::{locale, ui_font};
use pixel_platform::{Api, Canvas, DOWN, ENTER, ESC, LEFT, RIGHT, UP};

const MAX_FILES: usize = 96;
const MAX_GAMES: usize = 96;
const CARD_COLUMNS: usize = 2;
const GAMES_PREVIOUS: Area = Area(682, 520, 138, 34);
const GAMES_NEXT: Area = Area(846, 520, 138, 34);
const SETTING_COUNT: usize = 4;
const FILE_ROWS: usize = 8;
const MINT: u32 = 0x4fe0b0;
const PEACH: u32 = 0xff916d;
const VIOLET: u32 = 0xbcabff;

#[derive(Clone, Copy)]
struct Area(u32, u32, u32, u32);

impl Area {
    fn contains(self, point: Point) -> bool {
        let Self(x, y, w, h) = self;
        (x..x + w).contains(&point.x) && (y..y + h).contains(&point.y)
    }

    fn fill(self, c: &Canvas, color: u32) {
        let Self(x, y, w, h) = self;
        c.rect(x, y, w, h, color);
    }
}

const BACK: Area = Area(834, 703, 150, 48);
const PREVIOUS: Area = Area(682, 632, 138, 46);
const NEXT: Area = Area(846, 632, 138, 46);

fn card(i: usize) -> Area {
    Area(40 + i as u32 * 484, 196, 460, 319)
}
fn shortcut(i: usize) -> Area {
    Area(40 + i as u32 * 320, 560, 304, 74)
}
fn file_row(row: usize) -> Area {
    Area(40, 225 + row as u32 * 50, 944, 44)
}
fn setting_row(i: usize) -> Area {
    Area(40, 206 + i as u32 * 98, 944, 78)
}

#[derive(Clone, Copy, Default)]
struct Settings {
    light: bool,
    accent: u8,
    language: u8,
}

impl Settings {
    fn decode(bytes: [u8; 512]) -> Option<Self> {
        // PXL2 reserved byte 6 after the old uptime switch. Language lives at byte 8.
        let language = bytes[8];
        if &bytes[..4] != b"PXL2"
            || bytes[4] > 1
            || bytes[5] > 2
            || bytes[6] > 1
            || usize::from(language) >= locale::LANGUAGES.len()
            || bytes[7] != bytes[4] ^ bytes[5] ^ bytes[6] ^ language ^ 0xa5
        {
            return None;
        }
        Some(Self {
            light: bytes[4] != 0,
            accent: bytes[5],
            language,
        })
    }

    fn encode(self) -> [u8; 512] {
        let mut bytes = [0; 512];
        bytes[..4].copy_from_slice(b"PXL2");
        bytes[4] = u8::from(self.light);
        bytes[5] = self.accent;
        bytes[8] = self.language;
        bytes[7] = bytes[4] ^ bytes[5] ^ bytes[8] ^ 0xa5;
        bytes
    }

    fn palette(self) -> Palette {
        if self.light {
            Palette {
                bg: 0xe9efed,
                panel: 0xfafcfb,
                raised: 0xd5e2df,
                ink: 0x102620,
                muted: 0x455b53,
                line: 0xb9ccc6,
                accent: [0x00795e, 0xaa482e, 0x5841a3][self.accent as usize],
            }
        } else {
            Palette {
                bg: 0x101a1b,
                panel: 0x172829,
                raised: 0x233839,
                ink: 0xe8f5f0,
                muted: 0x9eb7af,
                line: 0x354c49,
                accent: [MINT, PEACH, VIOLET][self.accent as usize],
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    bg: u32,
    panel: u32,
    raised: u32,
    ink: u32,
    muted: u32,
    line: u32,
    accent: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Files,
    Settings,
    About,
    Preview,
}

struct Browser {
    stack: [Entry; 8],
    depth: usize,
    entries: [Entry; MAX_FILES],
    cursor: usize,
    count: usize,
    truncated: bool,
    error: bool,
    preview: [u8; 768],
    preview_len: usize,
}

impl Browser {
    fn new() -> Self {
        Self {
            stack: [Entry::EMPTY; 8],
            depth: 0,
            entries: [Entry::EMPTY; MAX_FILES],
            cursor: 0,
            count: 0,
            truncated: false,
            error: false,
            preview: [0; 768],
            preview_len: 0,
        }
    }

    fn refresh(&mut self, disk: Option<&Fat16>) {
        self.count = 0;
        self.cursor = 0;
        self.truncated = false;
        let cluster = if self.depth == 0 {
            0
        } else {
            self.stack[self.depth - 1].cluster
        };
        self.error = disk
            .and_then(|disk| {
                disk.list(cluster, |entry| {
                    if self.count == self.entries.len() {
                        self.truncated = true;
                        return false;
                    }
                    self.entries[self.count] = entry;
                    self.count += 1;
                    true
                })
            })
            .is_none();
    }

    fn selected(&self) -> Entry {
        self.entries[self.cursor]
    }

    fn open(&mut self, disk: Option<&Fat16>) -> bool {
        if self.count == 0 || self.error {
            return false;
        }
        let entry = self.selected();
        if entry.directory {
            if self.depth < self.stack.len() && entry.cluster >= 2 {
                self.stack[self.depth] = entry;
                self.depth += 1;
                self.refresh(disk);
                log("PIXEL: FAT16 opened directory\n");
            }
            return false;
        }
        self.preview_len = 0;
        if &entry.name[8..] == b"TXT"
            && let Some(len) = disk.and_then(|disk| disk.read_file(entry, &mut self.preview))
        {
            self.preview_len = len;
            log("PIXEL: FAT16 read text file\n");
        }
        true
    }
}

struct Shell<'a> {
    api: &'a Api,
    disk: Option<Fat16>,
    app_buffer: &'a mut [u8],
    games: [Entry; MAX_GAMES],
    game_count: usize,
    settings: Settings,
    page: Page,
    game: usize,
    dock: Option<usize>,
    setting: usize,
    browser: Browser,
    status: &'static str,
    pointer: Option<Point>,
}

pub fn run(api: &Api, app_buffer: &mut [u8]) -> ! {
    let disk = Fat16::mount();
    if disk.is_some() {
        log("PIXEL: FAT16 mounted after firmware exit\n");
    }
    let saved = disk
        .as_ref()
        .and_then(Fat16::load_settings)
        .and_then(Settings::decode);
    if saved.is_some() {
        log("PIXEL: settings loaded from disk\n");
    }
    let mut shell = Shell {
        api,
        disk,
        app_buffer,
        games: [Entry::EMPTY; MAX_GAMES],
        game_count: 0,
        settings: saved.unwrap_or_default(),
        page: Page::Home,
        game: 0,
        dock: None,
        setting: 0,
        browser: Browser::new(),
        status: "",
        pointer: None,
    };
    shell.scan_apps();
    let mut dirty = true;
    loop {
        if dirty {
            shell.draw();
            present();
        }
        wait_ms(12);
        let event = key();
        dirty = matches!(event, UP | DOWN | LEFT | RIGHT | ENTER | ESC);
        if dirty {
            shell.handle(event);
        }
        if let Some(update) = mouse::take() {
            let active = update.moved || update.click.is_some() || update.back;
            if active {
                shell.pointer = Some(update.position);
                dirty = true;
            }
            if let Some(point) = update.click {
                shell.click(point);
            } else if update.back {
                shell.handle(ESC);
            }
        }
    }
}

impl Shell<'_> {
    fn scan_apps(&mut self) {
        let Some(disk) = self.disk.as_ref() else {
            return;
        };
        let Some(folder) = disk.find(0, b"APPS       ") else {
            return;
        };
        if !folder.directory || folder.cluster < 2 {
            return;
        }
        let mut count = 0;
        let scanned = disk.list(folder.cluster, |entry| {
            if !entry.directory
                && entry.name[8..] == *b"ELF"
                && (64..=self.app_buffer.len()).contains(&(entry.size as usize))
            {
                self.games[count] = entry;
                count += 1;
            }
            count < self.games.len()
        });
        if scanned.is_some() {
            self.game_count = count;
            log("PIXEL: APPS catalog loaded from FAT16\n");
        } else {
            self.status = "COULD NOT READ APPS DIRECTORY";
        }
    }

    fn card_start(&self) -> usize {
        self.game / CARD_COLUMNS * CARD_COLUMNS
    }

    fn visible_cards(&self) -> &[Entry] {
        let start = self.card_start();
        &self.games[start..(start + CARD_COLUMNS).min(self.game_count)]
    }

    fn play(&mut self) {
        let entry = self.games[self.game];
        let file = &mut self.app_buffer[..entry.size as usize];
        let loaded = self
            .disk
            .as_ref()
            .and_then(|disk| disk.read_file(entry, file));
        let mut name = [0; 12];
        let len = entry.label(&mut name);
        log("PIXEL: launch ");
        log(core::str::from_utf8(&name[..len]).unwrap_or("?"));
        log("\n");
        self.status = if loaded == Some(file.len()) && launch(file, self.api) {
            log("PIXEL: application returned to menu\n");
            ""
        } else {
            log("PIXEL: application read or ELF validation failed\n");
            "CANNOT OPEN THIS GAME / CHECK THE ELF FILE"
        };
        for _ in 0..32 {
            let _ = key();
        }
        // Discard mouse button presses during the game.
        if let Some(update) = mouse::take()
            && self.pointer.is_some()
        {
            self.pointer = Some(update.position);
        }
    }

    fn click(&mut self, point: Point) {
        if self.page != Page::Home && BACK.contains(point) {
            self.handle(ESC);
            return;
        }
        match self.page {
            Page::Home => {
                let start = self.card_start();
                if start > 0 && GAMES_PREVIOUS.contains(point) {
                    self.game = start - CARD_COLUMNS;
                    self.dock = None;
                    self.status = "";
                } else if start + CARD_COLUMNS < self.game_count && GAMES_NEXT.contains(point) {
                    self.game = start + CARD_COLUMNS;
                    self.dock = None;
                    self.status = "";
                } else if let Some(i) =
                    (0..self.visible_cards().len()).find(|&i| card(i).contains(point))
                {
                    self.game = start + i;
                    self.dock = None;
                    self.handle(ENTER);
                } else if let Some(i) = (0..3).find(|&i| shortcut(i).contains(point)) {
                    self.dock = Some(i);
                    self.handle(ENTER);
                }
            }
            Page::Files if !self.browser.error && self.browser.count > 0 => {
                let browser = &mut self.browser;
                let first = browser.cursor / FILE_ROWS * FILE_ROWS;
                if first > 0 && PREVIOUS.contains(point) {
                    browser.cursor = first - FILE_ROWS;
                } else if first + FILE_ROWS < browser.count && NEXT.contains(point) {
                    browser.cursor = first + FILE_ROWS;
                } else if let Some(row) = (0..(browser.count - first).min(FILE_ROWS))
                    .find(|&row| file_row(row).contains(point))
                {
                    browser.cursor = first + row;
                    self.handle(ENTER);
                }
            }
            Page::Settings => {
                if let Some(i) = (0..SETTING_COUNT).find(|&i| setting_row(i).contains(point)) {
                    self.setting = i;
                    self.handle(ENTER);
                }
            }
            _ => {}
        }
    }

    fn handle(&mut self, event: u32) {
        match self.page {
            Page::Home => match (self.dock, event) {
                (None, LEFT | RIGHT) if self.game_count > 0 => {
                    let step = if event == LEFT {
                        self.game_count - 1
                    } else {
                        1
                    };
                    self.game = (self.game + step) % self.game_count;
                    self.status = "";
                }
                (None, DOWN) => self.dock = Some(0),
                (Some(_), UP | ESC) => self.dock = None,
                (Some(i), LEFT) => self.dock = Some((i + 2) % 3),
                (Some(i), RIGHT) => self.dock = Some((i + 1) % 3),
                (Some(i), ENTER) => {
                    self.status = "";
                    self.page = [Page::Files, Page::Settings, Page::About][i];
                    if self.page == Page::Files {
                        self.browser.refresh(self.disk.as_ref());
                    }
                }
                (None, ENTER) if self.game_count > 0 => self.play(),
                _ => {}
            },
            Page::Files => match event {
                UP => self.browser.cursor = self.browser.cursor.saturating_sub(1),
                DOWN => {
                    self.browser.cursor =
                        (self.browser.cursor + 1).min(self.browser.count.saturating_sub(1))
                }
                ESC if self.browser.depth > 0 => {
                    self.browser.depth -= 1;
                    self.browser.refresh(self.disk.as_ref());
                }
                ESC => self.page = Page::Home,
                ENTER if self.browser.open(self.disk.as_ref()) => self.page = Page::Preview,
                _ => {}
            },
            Page::Settings => match event {
                ESC => self.page = Page::Home,
                UP => self.setting = (self.setting + SETTING_COUNT - 1) % SETTING_COUNT,
                DOWN => self.setting = (self.setting + 1) % SETTING_COUNT,
                LEFT | RIGHT | ENTER => {
                    match self.setting {
                        0 => self.settings.light = !self.settings.light,
                        1 => {
                            self.settings.accent =
                                (self.settings.accent + if event == LEFT { 2 } else { 1 }) % 3
                        }
                        2 => {
                            let count = locale::LANGUAGES.len() as u8;
                            let step = if event == LEFT { count - 1 } else { 1 };
                            self.settings.language = (self.settings.language + step) % count;
                        }
                        _ if event == ENTER => self.settings = Settings::default(),
                        _ => return,
                    }
                    self.status = if self
                        .disk
                        .as_ref()
                        .and_then(|d| d.save_settings(&self.settings.encode()))
                        .is_some()
                    {
                        log("PIXEL: settings saved and read back\n");
                        "SAVED TO DISK"
                    } else {
                        "ACTIVE FOR THIS SESSION / DISK WRITE FAILED"
                    };
                }
                _ => {}
            },
            Page::About if event == ESC => self.page = Page::Home,
            Page::Preview if event == ESC => self.page = Page::Files,
            _ => {}
        }
    }

    fn draw(&self) {
        let c = Canvas(self.api);
        let p = self.settings.palette();
        c.rect(0, 0, self.api.width, self.api.height, p.bg);
        c.rect(40, 35, 38, 38, p.accent);
        c.rect(49, 44, 8, 8, p.bg);
        c.rect(60, 55, 9, 9, p.bg);
        self.text(&c, 93, 46, "PIXEL OS", 3, p.ink);
        c.rect(40, 93, 944, 1, p.line);
        match self.page {
            Page::Home => self.home(&c, p),
            Page::Files => self.files(&c, p),
            Page::Settings => self.settings_page(&c, p),
            Page::About => self.about(&c, p),
            Page::Preview => self.preview(&c, p),
        }
        c.rect(40, 695, 944, 1, p.line);
        self.draw_controls(&c, p);
        if let Some(point) = self.pointer {
            draw_pointer(&c, point);
        }
    }

    fn text(&self, c: &Canvas, x: u32, y: u32, message: &str, scale: u32, color: u32) {
        ui_font::text(
            c,
            x,
            y,
            locale::translate(self.settings.language, message),
            scale,
            color,
        );
    }

    fn draw_controls(&self, c: &Canvas, p: Palette) {
        let dock = self.dock.is_some();
        let hints: &[(&[&str], &str)] = match self.page {
            Page::Home => &[
                (&["←", "→"], "Select"),
                (
                    &[if dock { "↑" } else { "↓" }],
                    if dock { "Games" } else { "Sections" },
                ),
                (&["Enter"], if dock { "Open" } else { "Play" }),
                (&["Mouse"], "Open"),
            ],
            Page::Files => &[(&["↑", "↓"], "Select"), (&["Enter", "Mouse"], "Open")],
            Page::Settings => &[
                (&["↑", "↓"], "Select"),
                (&["←", "→"], "Change"),
                (&["Mouse"], "Change"),
            ],
            _ => &[],
        };
        let mut x = 40;
        for &(keys, label) in hints {
            for &key in keys {
                let w = if key == "Enter" { 64 } else { 34 };
                keycap(c, p, x, 708, w, key);
                x += w + 5;
            }
            self.text(c, x + 6, 716, label, 2, p.ink);
            x += ui_font::width(locale::translate(self.settings.language, label), 2) + 35;
        }
        if self.page != Page::Home {
            let hovered = self.pointer.is_some_and(|point| BACK.contains(point));
            BACK.fill(c, if hovered { p.raised } else { p.panel });
            keycap(c, p, 843, 708, 43, "Esc");
            self.text(c, 896, 716, "Back", 2, p.ink);
        }
    }

    fn button(&self, c: &Canvas, p: Palette, area: Area, label: &str) {
        let hovered = self.pointer.is_some_and(|point| area.contains(point));
        area.fill(c, if hovered { p.raised } else { p.panel });
        self.text(
            c,
            area.0 + 13,
            area.1 + 16,
            label,
            2,
            if hovered { p.accent } else { p.ink },
        );
    }

    fn game_page_button(&self, c: &Canvas, p: Palette, area: Area, label: &str) {
        let hovered = self.pointer.is_some_and(|point| area.contains(point));
        area.fill(c, if hovered { p.raised } else { p.panel });
        self.text(
            c,
            area.0 + 13,
            area.1 + 10,
            label,
            2,
            if hovered { p.accent } else { p.ink },
        );
    }

    fn home(&self, c: &Canvas, p: Palette) {
        self.text(c, 40, 128, "GAME LIBRARY", 4, p.ink);
        if self.game_count == 0 {
            self.text(c, 40, 260, "NO GAMES FOUND", 3, p.ink);
            self.text(
                c,
                40,
                309,
                "COPY AN ELF FILE INTO APPS AND RESTART",
                2,
                p.muted,
            );
        }
        let start = self.card_start();
        for (i, entry) in self.visible_cards().iter().enumerate() {
            let area = card(i);
            let x = area.0;
            let active = self.dock.is_none() && self.game == start + i;
            let hovered = self.pointer.is_some_and(|point| area.contains(point));
            area.fill(c, if active || hovered { p.accent } else { p.line });
            c.rect(x + 4, 200, 452, 311, p.panel);
            let subtitle = match &entry.name {
                b"SNAKE   ELF" => {
                    cover(c, x + 4, 200, 0);
                    "EAT AND GROW"
                }
                b"PONG    ELF" => {
                    cover(c, x + 4, 200, 1);
                    "FIRST TO FIVE"
                }
                _ => {
                    c.rect(x + 4, 200, 452, 225, p.raised);
                    c.rect(x + 182, 270, 96, 80, p.panel);
                    self.text(c, x + 204, 299, "[>]", 3, p.accent);
                    "CUSTOM GAME"
                }
            };
            let mut name = [0; 12];
            let len = entry.label(&mut name);
            let title = core::str::from_utf8(&name[..len - 4]).unwrap_or("GAME");
            ui_font::text(c, x + 24, 448, title, 4, p.ink);
            self.text(c, x + 24, 483, subtitle, 2, p.muted);
            if active {
                self.text(c, x + 350, 463, "PLAY >", 2, p.accent);
            }
        }
        if start > 0 {
            self.game_page_button(c, p, GAMES_PREVIOUS, "PREVIOUS");
        }
        if start + CARD_COLUMNS < self.game_count {
            self.game_page_button(c, p, GAMES_NEXT, "NEXT");
        }
        for (i, name) in ["FILES", "SETTINGS", "SYSTEM"].into_iter().enumerate() {
            let area = shortcut(i);
            let x = area.0;
            let active =
                self.dock == Some(i) || self.pointer.is_some_and(|point| area.contains(point));
            area.fill(c, if active { p.accent } else { p.line });
            c.rect(x + 3, 563, 298, 68, if active { p.raised } else { p.panel });
            icon(
                c,
                x + 22,
                581,
                i,
                if active { p.accent } else { p.muted },
                if active { p.raised } else { p.panel },
            );
            self.text(
                c,
                x + 76,
                586,
                name,
                3,
                if active { p.accent } else { p.ink },
            );
        }
        self.text(c, 40, 657, self.status, 2, p.accent);
    }

    fn files(&self, c: &Canvas, p: Palette) {
        self.text(c, 40, 128, "FILES", 4, p.ink);
        self.text(c, 40, 181, "PIXEL DISK /", 2, p.accent);
        if self.browser.depth > 0 {
            let mut label = [0; 12];
            let len = self.browser.stack[self.browser.depth - 1].label(&mut label);
            ui_font::text(
                c,
                200,
                181,
                core::str::from_utf8(&label[..len]).unwrap_or("?"),
                2,
                p.accent,
            );
        }
        let b = &self.browser;
        if b.error || b.count == 0 {
            self.text(
                c,
                56,
                254,
                if b.error {
                    "DISK OR DIRECTORY UNAVAILABLE"
                } else {
                    "EMPTY FOLDER"
                },
                2,
                p.muted,
            );
            return;
        }
        let first = b.cursor / FILE_ROWS * FILE_ROWS;
        for (row, entry) in b.entries[first..b.count].iter().take(FILE_ROWS).enumerate() {
            let area = file_row(row);
            let y = area.1;
            let active =
                b.cursor == first + row || self.pointer.is_some_and(|point| area.contains(point));
            area.fill(c, if active { p.raised } else { p.panel });
            if active {
                c.rect(40, y, 4, 44, p.accent);
            }
            let mut label = [0; 12];
            let len = entry.label(&mut label);
            self.text(
                c,
                60,
                y + 15,
                if entry.directory { "DIR" } else { "FILE" },
                2,
                p.accent,
            );
            ui_font::text(
                c,
                155,
                y + 12,
                core::str::from_utf8(&label[..len]).unwrap_or("?"),
                3,
                p.ink,
            );
            if !entry.directory {
                c.number(770, y + 15, entry.size, 2, p.muted);
                self.text(c, 905, y + 15, "B", 2, p.muted);
            }
        }
        c.number(40, 650, (b.cursor + 1) as u32, 2, p.muted);
        self.text(c, 90, 650, "/", 2, p.muted);
        c.number(114, 650, b.count as u32, 2, p.muted);
        if b.truncated {
            self.text(c, 177, 650, "FIRST 96 ENTRIES", 2, p.muted);
        }
        if first > 0 {
            self.button(c, p, PREVIOUS, "PREVIOUS");
        }
        if first + FILE_ROWS < b.count {
            self.button(c, p, NEXT, "NEXT");
        }
    }

    fn preview(&self, c: &Canvas, p: Palette) {
        let entry = self.browser.selected();
        let mut label = [0; 12];
        let len = entry.label(&mut label);
        ui_font::text(
            c,
            40,
            128,
            core::str::from_utf8(&label[..len]).unwrap_or("?"),
            4,
            p.ink,
        );
        c.number(40, 181, entry.size, 2, p.accent);
        self.text(c, 182, 181, "BYTES", 2, p.muted);
        c.rect(40, 225, 944, 418, p.panel);
        if self.browser.preview_len == 0 {
            self.text(
                c,
                64,
                255,
                if entry.size == 0 {
                    "EMPTY FILE"
                } else if &entry.name[8..] == b"TXT" {
                    "READ ERROR"
                } else {
                    "BINARY FILE / PREVIEW UNAVAILABLE"
                },
                2,
                p.muted,
            );
            return;
        }
        let mut column = 0;
        let mut line = 0;
        for &byte in &self.browser.preview[..self.browser.preview_len] {
            if byte == b'\r' {
                continue;
            }
            if byte == b'\n' || column == 72 {
                line += 1;
                column = 0;
            }
            if line == 16 {
                break;
            }
            if byte == b'\n' {
                continue;
            }
            let bytes = [if byte.is_ascii_graphic() || byte == b' ' {
                byte
            } else {
                b'?'
            }];
            c.text(
                64 + column * 12,
                249 + line * 23,
                core::str::from_utf8(&bytes).unwrap(),
                2,
                p.ink,
            );
            column += 1;
        }
    }

    fn settings_page(&self, c: &Canvas, p: Palette) {
        self.text(c, 40, 128, "SETTINGS", 4, p.ink);
        let values = [
            if self.settings.light { "LIGHT" } else { "DARK" },
            ["MINT", "PEACH", "VIOLET"][self.settings.accent as usize],
            locale::LANGUAGES[usize::from(self.settings.language)],
            "CLICK / ENTER",
        ];
        for (i, title) in ["THEME", "ACCENT COLOR", "LANGUAGE", "RESTORE DEFAULTS"]
            .into_iter()
            .enumerate()
        {
            let area = setting_row(i);
            let y = area.1;
            let active =
                i == self.setting || self.pointer.is_some_and(|point| area.contains(point));
            area.fill(c, if active { p.raised } else { p.panel });
            if active {
                c.rect(40, y, 5, 78, p.accent);
            }
            self.text(c, 66, y + 27, title, 3, p.ink);
            self.text(c, 788, y + 29, values[i], 2, p.accent);
        }
        self.text(
            c,
            40,
            631,
            if self.status.is_empty() {
                "CHANGES APPLY IMMEDIATELY"
            } else {
                self.status
            },
            2,
            p.muted,
        );
    }

    fn about(&self, c: &Canvas, p: Palette) {
        self.text(c, 40, 128, "SYSTEM", 4, p.ink);
        for (i, (name, value)) in [
            ("RELEASE", "PIXEL OS 0.2"),
            ("PROCESSOR", "X86-64 / SINGLE CORE"),
            ("DISPLAY", "1024 X 768 / FRAMEBUFFER"),
            (
                "STORAGE",
                if self.disk.is_some() {
                    "IDE / FAT16 MOUNTED"
                } else {
                    "DISK NOT MOUNTED"
                },
            ),
            ("APPLICATIONS", "ELF / ABI 1"),
        ]
        .into_iter()
        .enumerate()
        {
            let y = 205 + i as u32 * 83;
            c.rect(40, y, 944, 66, p.panel);
            self.text(c, 65, y + 25, name, 2, p.muted);
            self.text(c, 400, y + 23, value, 2, p.ink);
        }
    }
}

fn keycap(c: &Canvas, p: Palette, x: u32, y: u32, w: u32, key: &str) {
    c.rect(x, y, w, 34, p.line);
    c.rect(x + 1, y + 1, w - 2, 30, p.panel);
    if key == "Mouse" {
        c.rect(x + 11, y + 7, 12, 19, p.ink);
        c.rect(x + 13, y + 9, 8, 15, p.panel);
        c.rect(x + 13, y + 9, 3, 5, p.accent);
        c.rect(x + 13, y + 15, 8, 1, p.ink);
    } else {
        let offset = (w.saturating_sub(ui_font::width(key, 2))) / 2;
        ui_font::text(c, x + offset, y + 8, key, 2, p.ink);
    }
}

fn draw_pointer(c: &Canvas, point: Point) {
    // Draw after the shell so the cursor uses the same page-flipped frame.
    let rows = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 7, 6, 5, 4];
    for (row, width) in rows.into_iter().enumerate() {
        let y = point.y + row as u32;
        c.rect(point.x, y, width, 1, 0x050c0b);
        if (2..12).contains(&row) {
            c.rect(point.x + 1, y, width - 2, 1, 0xffffff);
        }
    }
}

fn icon(c: &Canvas, x: u32, y: u32, i: usize, color: u32, bg: u32) {
    match i {
        0 => {
            c.rect(x + 2, y + 3, 14, 8, color);
            c.rect(x, y + 9, 32, 20, color);
            c.rect(x + 4, y + 13, 24, 12, bg);
        }
        1 => {
            for k in 0..3 {
                c.rect(x, y + 5 + k * 10, 32, 2, color);
                c.rect(x + if k == 1 { 20 } else { 7 }, y + 2 + k * 10, 6, 8, color);
            }
        }
        _ => {
            c.rect(x + 3, y + 3, 26, 26, color);
            c.rect(x + 7, y + 7, 18, 18, bg);
            c.rect(x + 14, y + 10, 4, 3, color);
            c.rect(x + 14, y + 15, 4, 8, color);
        }
    }
}

fn cover(c: &Canvas, x: u32, y: u32, index: usize) {
    if index == 0 {
        c.rect(x, y, 452, 225, 0x104336);
        for i in 1..16 {
            c.rect(x + i * 28, y, 1, 225, 0x215647);
        }
        for i in 1..8 {
            c.rect(x, y + i * 28, 452, 1, 0x215647);
        }
        for (i, (gx, gy)) in [
            (3, 5),
            (4, 5),
            (5, 5),
            (6, 5),
            (6, 4),
            (6, 3),
            (7, 3),
            (8, 3),
            (9, 3),
        ]
        .into_iter()
        .enumerate()
        {
            c.rect(
                x + gx * 28 + 2,
                y + gy * 28 + 2,
                24,
                24,
                if i == 8 { 0xcaffda } else { MINT },
            );
        }
        c.rect(x + 351, y + 76, 11, 11, PEACH);
        c.rect(x + 354, y + 72, 5, 19, PEACH);
    } else {
        c.rect(x, y, 452, 225, 0x272147);
        for i in 0..8 {
            c.rect(x + 225, y + 9 + i * 27, 2, 13, 0x575070);
        }
        c.rect(x + 36, y + 63, 12, 89, VIOLET);
        c.rect(x + 404, y + 102, 12, 89, PEACH);
        for i in 1..5 {
            c.rect(
                x + 177 + i * 20,
                y + 133 - i * 11,
                6,
                6,
                0x635583 + i * 0x080808,
            );
        }
        c.rect(x + 280, y + 70, 18, 18, 0xf6ebff);
    }
}
