#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod discovery;
mod hotkey;
mod icons;
mod launch;
mod library;
mod picker;
mod search;
mod workspace;
use std::path::PathBuf;

use cpui::{App, AppControl, IconName, Key, Options, Ui, Window};
use hotkey::Hotkey;
use launch::Target;
use std::{
    io,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};

const APPS: [(&str, IconName, Target); 6] = [
    ("文件资源管理器", IconName::Folder, Target::Explorer),
    ("计算器", IconName::Plus, Target::System("calc.exe")),
    (
        "任务管理器",
        IconName::Monitor,
        Target::System("taskmgr.exe"),
    ),
    (
        "控制面板",
        IconName::Settings,
        Target::System("control.exe"),
    ),
    (
        "字符映射表",
        IconName::FileFont,
        Target::System("charmap.exe"),
    ),
    ("关于 Windows", IconName::Info, Target::System("winver.exe")),
];

// Use logical pixels: let CPUI handle display scale. Limit one page to the icon cache capacity.
const TILE_GAP: i32 = 12;
#[derive(Clone, Copy)]
struct Grid {
    columns: usize,
    capacity: usize,
    tile: f32,
}
impl Grid {
    fn new(width: f32, height: f32) -> Self {
        let columns = ((width + TILE_GAP as f32) / 155.).floor().clamp(1., 12.) as usize;
        let rows = ((height + TILE_GAP as f32) / 123.).floor().clamp(1., 8.) as usize;
        let tile = ((height - (rows - 1) as f32 * TILE_GAP as f32) / rows as f32)
            .floor()
            .clamp(78., 156.);
        Self {
            columns,
            capacity: columns * rows,
            tile,
        }
    }
}

// Only shorten the visible caption. Search and assistive tools use the full name.
fn tile_caption(name: &str) -> std::borrow::Cow<'_, str> {
    let mut width = 0;
    for (offset, ch) in name.char_indices() {
        width += if ch.is_ascii() { 1 } else { 2 };
        if width > 16 {
            return format!("{}…", &name[..offset]).into();
        }
    }
    name.into()
}

fn app_tile(
    ui: &mut Ui<'_>,
    entry: &Entry,
    image: Option<&cpui::Bitmap>,
    selected: bool,
    editing: bool,
    busy: bool,
    height: f32,
) -> bool {
    let t = ui.theme();
    let accent = if editing { t.danger } else { t.accent };
    let border = if selected || editing {
        accent
    } else {
        t.border
    };
    let (caption_clicked, hit) = ui
        .column()
        .w_fill()
        .h(height)
        .center()
        .px(8)
        .gap(5)
        .rounded_lg()
        .bg(if selected { t.muted } else { t.surface })
        .border(if selected { 2 } else { 1 }, border)
        .hover(|s| s.bg(t.muted).border(if selected { 2 } else { 1 }, accent))
        .focus_within(|s| s.border(2, accent))
        .active(|s| s.bg(t.secondary))
        .disabled(busy)
        .children_with_response(|ui| {
            if editing {
                ui.icon(IconName::Trash).size(32).text_color(t.danger);
            } else if let Some(bitmap) = image {
                let side = if height >= 110. { 48 } else { 32 };
                ui.image(bitmap).size(side, side);
            } else {
                ui.icon(entry.icon).size(32).text_color(t.muted_foreground);
            }
            // The caption is keyboard accessible; clicks on the icon and margins go to the card.
            ui.button(tile_caption(&entry.label))
                .small()
                .ghost()
                .w_fill()
                .aria_label(&entry.label)
                .clicked()
        });
    if hit.hovered() && !busy {
        ui.set_cursor(cpui::CursorIcon::Pointer);
    }
    ui.tooltip(&hit, entry.path.display());
    caption_clicked || hit.clicked()
}

struct Entry {
    path: PathBuf,
    label: String,
    folded: String,
    icon: IconName,
}
impl Entry {
    fn new(path: PathBuf, defaults: &[(PathBuf, &str, IconName)]) -> Self {
        let (label, icon) = defaults
            .iter()
            .find(|(p, _, _)| p == &path)
            .map(|(_, name, icon)| (name.to_string(), *icon))
            .unwrap_or_else(|| {
                (
                    path.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    IconName::File,
                )
            });
        Self {
            path,
            folded: label.to_lowercase(),
            label,
            icon,
        }
    }
}

enum Change {
    Add(PathBuf),
    Import(Vec<PathBuf>),
    Remove(usize),
}

#[derive(Default)]
struct Launcher {
    icons: icons::Icons,
    hotkey: Option<Hotkey>,
    initialized: bool,
    fit_pending: bool,
    pending: Option<Receiver<io::Result<()>>>,
    error: Option<String>,
    defaults: Vec<(PathBuf, &'static str, IconName)>,
    entries: Vec<Entry>,
    page: usize,
    editing: bool,
    search: search::Search,
    focus_search: bool,
    storage: Option<PathBuf>,
    saving: Option<Receiver<io::Result<Vec<PathBuf>>>>,
    discovery: Option<Receiver<io::Result<Vec<discovery::Shortcut>>>>,
    catalog: catalog::Catalog,
    page_size: usize,
}

impl Launcher {
    fn load() -> Self {
        let defaults: Vec<_> = APPS
            .iter()
            .filter_map(|&(label, icon, target)| target.path().ok().map(|path| (path, label, icon)))
            .collect();
        let mut state = Self {
            defaults,
            ..Self::default()
        };
        let loaded = library::location().and_then(|file| {
            let list = library::load(&file)?;
            state.storage = Some(file);
            Ok(list)
        });
        let paths = match loaded {
            Ok(Some(paths)) => paths,
            result => {
                if let Err(e) = result {
                    state.error = Some(format!("只读：{e}"));
                }
                state
                    .defaults
                    .iter()
                    .map(|(path, _, _)| path.clone())
                    .collect()
            }
        };
        state.entries = paths
            .into_iter()
            .map(|path| Entry::new(path, &state.defaults))
            .collect();
        state
    }

    fn change(&mut self, change: Change, waker: cpui::Waker) {
        let Some(file) = self.storage.clone() else {
            return;
        };
        if self.saving.is_some() || self.pending.is_some() {
            return;
        }
        let mut paths: Vec<_> = self
            .entries
            .iter()
            .map(|entry| entry.path.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        self.error = None;
        let task = thread::Builder::new()
            .name("save-list".into())
            .spawn(move || {
                let result = (|| {
                    match change {
                        Change::Add(path) => library::add(&mut paths, path)?,
                        Change::Import(links) => library::import(&mut paths, links)?,
                        Change::Remove(index) => {
                            paths.remove(index);
                        }
                    }
                    library::save(&file, &paths)?;
                    Ok(paths)
                })();
                let _ = tx.send(result);
                waker.wake();
            });
        match task {
            Ok(_) => self.saving = Some(rx),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn finish_save(&mut self) {
        let Some(rx) = self.saving.as_ref() else {
            return;
        };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(_) => Err(io::Error::other("保存中断")),
            Ok(value) => value,
        };
        self.saving = None;
        match result {
            Ok(paths) => {
                self.search.clear();
                self.focus_search = true;
                if paths.len() > self.entries.len() {
                    self.page = (paths.len() - 1) / self.page_size.max(1);
                    self.editing = false;
                }
                self.icons
                    .retain(|key| paths.iter().any(|path| path == key));
                self.entries = paths
                    .into_iter()
                    .map(|path| Entry::new(path, &self.defaults))
                    .collect();
                self.page = self
                    .page
                    .min(self.entries.len().saturating_sub(1) / self.page_size.max(1));
                self.catalog.sync(&self.entries);
                if self.entries.is_empty() {
                    self.editing = false;
                }
            }
            Err(err) => self.error = Some(err.to_string()),
        }
    }

    fn scan_library(&mut self, waker: cpui::Waker) {
        if self.discovery.is_some() {
            return;
        }
        self.error = None;
        let (send, receive) = mpsc::channel();
        match thread::Builder::new()
            .name("start-menu-scan".into())
            .spawn(move || {
                let _ = send.send(discovery::scan_start_menu());
                waker.wake();
            }) {
            Ok(_) => self.discovery = Some(receive),
            Err(err) => self.error = Some(format!("无法扫描开始菜单：{err}")),
        }
    }

    fn finish_discovery(&mut self) {
        let Some(receiver) = self.discovery.as_ref() else {
            return;
        };
        let result = match receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("扫描任务已中断")),
        };
        self.discovery = None;
        match result {
            Ok(shortcuts) => self.catalog.replace(shortcuts, &self.entries),
            Err(err) => self.error = Some(format!("无法扫描开始菜单：{err}")),
        }
    }

    fn start(&mut self, path: PathBuf, waker: cpui::Waker) {
        if self.pending.is_some() {
            return;
        }
        self.error = None;
        let (send, receive) = mpsc::channel();
        match thread::Builder::new().name("launch".into()).spawn(move || {
            let _ = send.send(launch::start_path(&path));
            waker.wake();
        }) {
            Ok(_) => self.pending = Some(receive),
            Err(err) => self.error = Some(format!("无法启动：{err}")),
        }
    }

    fn completed(&mut self) -> Option<bool> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err(io::Error::other("启动任务已中断")),
        };
        self.pending = None;
        self.error = result.err().map(|err| format!("无法启动：{err}"));
        Some(self.error.is_none())
    }
}

impl App for Launcher {
    fn update(&mut self, app: &mut AppControl<'_>) {
        if app.windows().is_empty() {
            app.quit();
            return;
        }
        let first_frame = !self.initialized;
        if first_frame {
            self.initialized = true;
            self.hotkey = Hotkey::register(app.waker());
        }
        let mut reveal = false;
        if let Some(key) = &self.hotkey {
            match key.pressed() {
                Ok(pressed) => reveal = pressed,
                Err(_) => {
                    self.hotkey = None;
                    reveal = true;
                }
            }
        }
        self.finish_save();
        self.finish_discovery();
        self.catalog.icons.finish();
        self.icons.finish();
        let result = self.completed();
        if result == Some(true) {
            self.search.clear();
            self.focus_search = true;
        }
        if first_frame || reveal || result == Some(false) {
            // An explicit focus request restores minimized windows. The fallback
            // remains usable even if the Windows monitor query fails.
            if !workspace::fit_to_cursor() {
                self.fit_pending = true;
            }
        }
        if first_frame || reveal || result == Some(false) {
            self.focus_search = true;
            app.focus_window(Window::MAIN);
        } else if result == Some(true) {
            if self.hotkey.is_some() {
                app.hide_window(Window::MAIN);
            } else {
                app.minimize_window(Window::MAIN);
            }
        }
    }

    fn close_requested(&mut self, _: Window) -> bool {
        self.saving.is_none()
    }

    fn ui(&mut self, ui: &mut Ui<'_>) {
        let busy = self.saving.is_some() || self.pending.is_some();
        if let Some(hwnd) = workspace::main_window() {
            workspace::normalize_borderless(hwnd);
        }
        if std::mem::take(&mut self.fit_pending) && !workspace::fit_to_cursor() {
            ui.set_window_maximized(true);
        }
        let locked = busy || self.storage.is_none();
        let mut dismiss = ui.take_key(Key::Escape);
        if dismiss && self.catalog.open {
            self.catalog.escape();
            self.focus_search = !self.catalog.open;
            dismiss = false;
            ui.request_repaint();
        } else if dismiss && !self.search.text.is_empty() {
            self.search.clear();
            self.focus_search = true;
            dismiss = false;
        } else if dismiss && self.editing {
            self.focus_search = true;
            self.editing = false;
            dismiss = false;
        }
        let mut action = None;
        let mut launch = None;
        let mut scan_library = false;
        let mut close_library = false;
        let dropped = ui.dropped_files();
        if !locked && !dropped.is_empty() {
            if dropped.len() == 1 {
                action = Some(Change::Add(dropped[0].clone()));
            } else {
                self.error = Some("请一次拖入一个 .exe 文件".into());
            }
        }
        let (width, height) = ui.window_size();
        let pad = (width * 0.035).clamp(14., 64.);
        let shelf = if self.catalog.open {
            (height * 0.43)
                .clamp(196., 480.)
                .min((height - 228.).max(164.))
        } else {
            0.
        };
        let compact = height - shelf < 430.;
        let grid = Grid::new(
            width - 2. * pad,
            height - shelf - if compact { 166. } else { 218. },
        );
        if self.page_size != grid.capacity {
            self.page = (self.page * self.page_size) / grid.capacity;
            self.page_size = grid.capacity;
        }
        ui.column().fill().bg_surface().children(|ui| {
            ui.column()
                .fill()
                .px(pad)
                .py(if compact { 8 } else { 20 })
                .gap(if compact { 6 } else { 12 })
                .children(|ui| {
                    ui.row().w_fill().gap(6).children(|ui| {
                        ui.heading(if self.editing {
                            "整理应用"
                        } else {
                            "快速启动"
                        });
                        ui.spacer();
                        if ui.button("应用库").icon(IconName::Folder).clicked() {
                            if self.catalog.open {
                                close_library = true;
                            } else {
                                self.catalog.open = true;
                                self.catalog.focus = true;
                                self.editing = false;
                                self.focus_search = false;
                                scan_library = !self.catalog.loaded;
                                ui.request_repaint();
                            }
                        }
                        if ui
                            .button("浏览文件")
                            .icon(IconName::Plus)
                            .disabled(locked)
                            .clicked()
                        {
                            match picker::choose() {
                                Ok(Some(path)) => action = Some(Change::Add(path)),
                                Ok(None) => {}
                                Err(e) => self.error = Some(e.to_string()),
                            }
                        }
                        if ui
                            .button(if self.editing { "完成" } else { "整理" })
                            .disabled(
                                locked
                                    || self.entries.is_empty()
                                    || self.search.active()
                                    || self.catalog.open,
                            )
                            .clicked()
                        {
                            self.editing = !self.editing;
                            self.focus_search = !self.editing;
                            self.error = None;
                        }
                        if ui
                            .button("退出")
                            .ghost()
                            .icon(IconName::Power)
                            .disabled(busy)
                            .clicked()
                        {
                            ui.quit();
                        }
                    });
                    if !self.editing {
                        let mut submit = false;
                        let searching = self.search.active() && !busy && !self.catalog.open;
                        let delta = if searching && ui.take_key(Key::Down) {
                            1
                        } else if searching && ui.take_key(Key::Up) {
                            -1
                        } else {
                            0
                        };
                        ui.row().w_fill().gap(6).children(|ui| {
                            let response = ui
                                .text_input(&mut self.search.text)
                                .placeholder("搜索应用名称")
                                .icon(IconName::Search)
                                .w_fill()
                                .autofocus()
                                .response();
                            if self.focus_search && !self.catalog.open {
                                ui.focus(&response);
                                self.focus_search = false;
                            }
                            submit = response.submitted();
                            if ui
                                .button("清空")
                                .ghost()
                                .disabled(self.search.text.is_empty())
                                .clicked()
                            {
                                self.search.clear();
                                self.focus_search = true;
                                submit = false;
                                ui.request_repaint();
                            }
                        });
                        self.search.refresh(&self.entries);
                        self.search.step(delta);
                        if submit && !busy && !self.catalog.open {
                            launch = self.search.selected().map(|i| self.entries[i].path.clone());
                        }
                    } else {
                        ui.text("点击要移除的入口，不会删除原文件。").muted();
                    }
                    let total = self.search.count(self.entries.len());
                    let pages = total.div_ceil(grid.capacity).max(1);
                    let page = self.search.page(self.page, grid.capacity);
                    let mut indices = [0; 96];
                    let visible = self.search.visible(
                        self.page,
                        self.entries.len(),
                        &mut indices[..grid.capacity],
                    );
                    if !self.editing {
                        self.icons.request(
                            visible.iter().map(|&i| self.entries[i].path.as_path()),
                            ui.waker(),
                        );
                    }
                    // Fixed tracks keep an incomplete final row aligned with the full pages.
                    let dragging = ui.drag_payload::<Vec<PathBuf>>().is_some();
                    let t = ui.theme();
                    let (_, area) = ui
                        .column()
                        .fill()
                        .rounded_lg()
                        .border(1, if dragging { t.accent } else { t.surface })
                        .children_with_response(|ui| {
                            if visible.is_empty() {
                                ui.column().fill().center().gap(10).children(|ui| {
                                    let color = ui.theme().muted_foreground;
                                    ui.icon(if self.search.active() {
                                        IconName::Search
                                    } else {
                                        IconName::Folder
                                    })
                                    .size(32)
                                    .text_color(color);
                                    if self.search.active() {
                                        ui.text("没有匹配的应用，请换个名称或清空搜索。").muted();
                                    } else {
                                        ui.text("打开应用库添加，或拖入一个 .exe 文件。").muted();
                                    }
                                });
                                return;
                            }
                            ui.grid_cols(grid.columns as u32)
                                .w_fill()
                                .gap(TILE_GAP)
                                .children(|ui| {
                                    for &index in visible {
                                        let entry = &self.entries[index];
                                        let selected = self.search.selected() == Some(index);
                                        let clicked = ui.key(&entry.path, |ui| {
                                            app_tile(
                                                ui,
                                                entry,
                                                self.icons.get(&entry.path),
                                                selected,
                                                self.editing,
                                                busy,
                                                grid.tile,
                                            )
                                        });
                                        if clicked && !busy {
                                            if self.editing {
                                                action = Some(Change::Remove(index));
                                            } else {
                                                launch = Some(entry.path.clone());
                                            }
                                        }
                                    }
                                });
                        });
                    if !locked && let Some(links) = ui.drop_target::<Vec<PathBuf>>(&area).drop() {
                        action = Some(Change::Import(links));
                        launch = None;
                    }
                    ui.row().w_fill().gap(6).children(|ui| {
                        if self.saving.is_some() {
                            ui.text("正在保存…").muted();
                        } else if self.editing {
                            ui.text("Esc 退出整理").muted();
                        } else if self.search.active() {
                            ui.text(format_args!("{} 项 · ↑ ↓ 选择 · Enter 启动", total))
                                .muted();
                        } else {
                            ui.text(format_args!("共 {} 个应用", self.entries.len()))
                                .muted();
                        }
                        ui.spacer();
                        if pages > 1 {
                            if ui
                                .button("上一页")
                                .small()
                                .disabled(page == 0 || busy)
                                .clicked()
                            {
                                self.search.set_page(
                                    &mut self.page,
                                    page.saturating_sub(1),
                                    grid.capacity,
                                );
                                self.focus_search = true;
                            }
                            ui.text(format_args!("{} / {}", page + 1, pages));
                            if ui
                                .button("下一页")
                                .small()
                                .disabled(page + 1 >= pages || busy)
                                .clicked()
                            {
                                self.search.set_page(
                                    &mut self.page,
                                    (page + 1).min(pages - 1),
                                    grid.capacity,
                                );
                                self.focus_search = true;
                            }
                        }
                    });
                    if !compact {
                        ui.separator();
                        ui.row().w_fill().gap(6).children(|ui| {
                            if self.hotkey.is_some() {
                                ui.kbd("Ctrl + Alt + Space");
                                ui.text("唤起").muted();
                            } else {
                                ui.text("快捷键不可用，请从任务栏恢复").muted();
                            }
                            ui.spacer();
                            let label = if self.search.active() {
                                "清空  Esc"
                            } else if self.editing {
                                "完成  Esc"
                            } else if self.hotkey.is_some() {
                                "收起  Esc"
                            } else {
                                "最小化  Esc"
                            };
                            if ui.button(label).ghost().clicked() {
                                if self.search.active() {
                                    self.search.clear();
                                    self.focus_search = true;
                                    ui.request_repaint();
                                } else if self.editing {
                                    self.editing = false;
                                    self.focus_search = true;
                                } else {
                                    dismiss = true;
                                }
                            }
                        });
                    }
                    if let Some(error) = &self.error {
                        let color = ui.theme().danger;
                        ui.text(error).text_color(color).truncate();
                    }
                });
            if shelf > 0. && self.catalog.open {
                let out = ui.key("start-menu-shelf", |ui| {
                    self.catalog
                        .show(ui, shelf, self.discovery.is_some(), locked)
                });
                scan_library |= out.refresh;
                close_library |= out.close;
                if !out.add.is_empty() {
                    action = Some(Change::Import(out.add));
                }
            }
        });
        if scan_library {
            self.scan_library(ui.waker());
        }
        if close_library {
            self.catalog.close();
            self.focus_search = true;
            ui.request_repaint();
        }
        if let Some(change) = action {
            self.change(change, ui.waker());
        } else if let Some(path) = launch {
            self.start(path, ui.waker());
        }
        if dismiss {
            self.search.clear();
            self.focus_search = true;
            self.editing = false;
            if self.hotkey.is_some() {
                ui.hide_window();
            } else {
                ui.minimize_window();
            }
        }
    }
}

fn main() -> Result<(), cpui::Error> {
    let options = Options::new("WinLaunchR")
        .decorations(false)
        .always_on_top(true)
        .fullscreen(false)
        .visible(false)
        .resizable(false);
    cpui::run(options, Launcher::load())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_grid_uses_both_dimensions_and_stays_in_cache() {
        let desktop = Grid::new(1792., 814.);
        assert!(desktop.columns > 3 && desktop.capacity > 6);
        assert!(Grid::new(1792., 320.).capacity < desktop.capacity);
        assert_eq!(Grid::new(10., 10.).capacity, 1);
        assert!(Grid::new(8000., 4000.).capacity <= 96);
    }

    #[test]
    fn grid_caption_handles_unicode_without_changing_the_entry() {
        assert_eq!(tile_caption("文件资源管理器"), "文件资源管理器");
        assert_eq!(tile_caption("一二三四五六七八九"), "一二三四五六七八…");
        assert_eq!(tile_caption("1234567890123456x"), "1234567890123456…");
    }

    #[test]
    fn adding_and_removing_survives_restart_without_deleting_the_executable() {
        let scratch = std::env::temp_dir().join(format!(
            "wlr-ui-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&scratch).unwrap();
        let storage = scratch.join("apps.v1");
        let fixture = scratch.join("测试 app.exe");
        std::fs::write(&fixture, b"inert fixture").unwrap();
        let existing = Target::System("calc.exe").path().unwrap();
        let mut app = Launcher {
            storage: Some(storage.clone()),
            page_size: 6,
            entries: (0..6)
                .map(|i| Entry::new(existing.with_file_name(format!("item{i}.exe")), &[]))
                .collect(),
            ..Default::default()
        };
        fn apply(app: &mut Launcher, change: Change) {
            let (tx, rx) = mpsc::channel();
            let waker = cpui::Waker::new(move || {
                let _ = tx.send(());
            });
            app.change(change, waker);
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            app.finish_save();
            assert!(app.saving.is_none());
        }
        apply(&mut app, Change::Add(fixture.clone()));
        assert_eq!(app.page, 1);
        let saved = library::load(&storage).unwrap().unwrap();
        assert_eq!(saved.last(), Some(&fixture));
        let mut restored = Launcher {
            page_size: app.page_size,
            storage: Some(storage.clone()),
            entries: saved
                .into_iter()
                .map(|path| Entry::new(path, &[]))
                .collect(),
            ..Default::default()
        };
        assert_eq!(restored.entries[6].label, "测试 app");
        apply(&mut restored, Change::Add(fixture.clone()));
        assert!(restored.error.is_some());
        assert_eq!(restored.entries.len(), 6 + 1);
        restored.page = 1;
        apply(&mut restored, Change::Remove(6));
        assert_eq!(restored.page, 0);
        assert_eq!(library::load(&storage).unwrap().unwrap().len(), 6);
        assert_eq!(std::fs::read(&fixture).unwrap(), b"inert fixture");
        std::fs::remove_file(storage).unwrap();
        std::fs::remove_file(fixture).unwrap();
        std::fs::remove_dir(scratch).unwrap();
    }

    #[test]
    fn only_success_requests_dismissal_and_failure_allows_retry() {
        let mut launcher = Launcher::default();
        let (tx, rx) = mpsc::channel();
        launcher.pending = Some(rx);
        assert_eq!(launcher.completed(), None);
        tx.send(Err(io::Error::other("missing"))).unwrap();
        assert_eq!(launcher.completed(), Some(false));
        assert!(
            launcher
                .error
                .as_deref()
                .is_some_and(|msg| msg.contains("missing"))
        );
        let (tx, rx) = mpsc::channel();
        launcher.pending = Some(rx);
        tx.send(Ok(())).unwrap();
        assert_eq!(launcher.completed(), Some(true));
        assert!(launcher.error.is_none());
        assert_eq!(launcher.completed(), None);
    }

    #[test]
    fn missing_executable_wakes_ui_and_leaves_launcher_ready() {
        let mut launcher = Launcher::default();
        let (signal, notified) = mpsc::channel();
        let waker = cpui::Waker::new(move || {
            let _ = signal.send(());
        });
        launcher.start(
            Target::System("winlaunchr-missing-fixture-31825.exe")
                .path()
                .unwrap(),
            waker,
        );
        notified
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap();
        assert_eq!(launcher.completed(), Some(false));
        assert!(launcher.pending.is_none());
        assert!(
            launcher
                .error
                .as_deref()
                .is_some_and(|msg| msg.contains("无法启动"))
        );
    }
}
