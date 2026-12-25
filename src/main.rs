#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod catalog;
mod discovery;
mod drawer;
mod folder_view;
mod folders;
mod hotkey;
mod icons;
mod launch;
mod library;
mod picker;
mod placement;
mod reorder;
mod search;
mod trash;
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

pub(crate) fn caption(ui: &mut Ui<'_>, name: &str, text: &str, selected: bool) -> cpui::Response {
    let theme = ui.theme();
    let color = if selected {
        theme.accent
    } else {
        theme.foreground
    };
    ui.canvas(cpui::Sizing::FILL, 24.0)
        .focusable()
        .aria_label(name)
        .aria_role(cpui::accesskit::Role::Button)
        .paint(|p| {
            let font = cpui::Font::ui(13.0);
            let x = ((p.size().0 - p.measure(font, text)) * 0.5).max(0.0);
            p.text(font, (x, 5.), text, cpui::Color::hex(0).alpha(0.19));
            p.text(font, (x, 4.), text, color);
        })
}

fn symbol(ui: &mut Ui<'_>, entry: &Entry, icons: &icons::Icons, height: f32) {
    let t = ui.theme();
    if !entry.members.is_empty() {
        folder_cover(ui, &entry.members, icons, height);
    } else if let Some(bitmap) = icons.get(&entry.path) {
        let side = if height >= 110. { 48 } else { 32 };
        ui.image(bitmap).size(side, side);
    } else {
        ui.icon(entry.icon).size(32).text_color(t.muted_foreground);
    }
}
// Position is a grid cell (possibly empty); NewFolder identifies an entry.
// Only one can be active. Neither changes the saved list during a drag.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GridPreview {
    Position(usize),
    NewFolder(usize),
    Source,
}
impl GridPreview {
    fn position(preview: Option<Self>) -> Option<usize> {
        match preview {
            Some(Self::Position(i)) => Some(i),
            _ => None,
        }
    }
}

/// A folder preview consumes the dragged entry. Render the remaining entries
/// as the compact list that would result after the grouping is committed.
fn folder_preview_entry(slot: usize, source: usize, count: usize) -> Option<usize> {
    if slot >= count.saturating_sub(1) {
        return None;
    }
    Some(if slot < source { slot } else { slot + 1 })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TileMode {
    Browse,

    FolderPreview,
}
impl TileMode {
    fn grid(source: Option<usize>, preview: Option<GridPreview>, index: usize) -> Self {
        if source.is_some_and(|from| from != index)
            && preview == Some(GridPreview::NewFolder(index))
        {
            Self::FolderPreview
        } else {
            Self::Browse
        }
    }
}

#[cfg(test)]
#[test]
fn folder_hover_only_replaces_the_stationary_target() {
    let preview = Some(GridPreview::NewFolder(2));
    assert_eq!(GridPreview::position(preview), None);
    for index in 0..5 {
        let mode = TileMode::grid(Some(4), preview, index);
        assert_eq!(mode == TileMode::FolderPreview, index == 2);
    }
    assert_eq!(TileMode::grid(None, preview, 2), TileMode::Browse);
    assert_eq!(TileMode::grid(Some(2), preview, 2), TileMode::Browse);
    assert_eq!(
        TileMode::grid(Some(4), Some(GridPreview::Position(2)), 2),
        TileMode::Browse
    );
    assert_eq!(TileMode::grid(Some(4), None, 2), TileMode::Browse);
    assert_eq!(GridPreview::position(Some(GridPreview::Source)), None);

    // [0, 1, 2, 3, 4] with 3 dragged onto an earlier item becomes
    // [0, 1, 2, 4] in the live preview; there is no hole at cell 3.
    let shown = (0..5)
        .map(|slot| folder_preview_entry(slot, 3, 5))
        .collect::<Vec<_>>();
    assert_eq!(shown, vec![Some(0), Some(1), Some(2), Some(4), None]);

    // The source is removed from the compact preview regardless of which
    // existing entry is the folder target.
    let shown = (0..5)
        .map(|slot| folder_preview_entry(slot, 1, 5))
        .collect::<Vec<_>>();
    assert_eq!(shown, vec![Some(0), Some(2), Some(3), Some(4), None]);
    assert_eq!(folder_preview_entry(0, 0, 3), Some(1));
    assert_eq!(folder_preview_entry(1, 2, 3), Some(1));
    assert_eq!(folder_preview_entry(2, 2, 3), None);
}

// A single square silhouette for hover and saved folders. Each thumbnail
// occupies a fixed quadrant, even when the other three are empty.
fn folder_cover(ui: &mut Ui<'_>, members: &[Entry], icons: &icons::Icons, height: f32) {
    let (side, pad, gap, radius) = if height >= 110. {
        (68, 7, 6, 15)
    } else {
        (46, 5, 4, 10)
    };
    let thumb = (side - 2 * pad - gap) / 2;
    let theme = ui.theme();
    let fill = theme.foreground.alpha(0.105);
    ui.column()
        .w(side)
        .h(side)
        .rounded(radius)
        .bg(fill)
        .p(pad)
        .gap(gap)
        .children(|ui| {
            for pair in members[..members.len().min(4)].chunks(2) {
                ui.row().h(thumb).gap(gap).children(|ui| {
                    for member in pair {
                        if let Some(bitmap) = icons.get(&member.path) {
                            ui.image(bitmap).size(thumb, thumb);
                        } else {
                            ui.icon(member.icon)
                                .size(thumb)
                                .text_color(theme.foreground);
                        }
                    }
                });
            }
        });
}

fn app_tile(
    ui: &mut Ui<'_>,
    entry: &Entry,
    icons: &icons::Icons,
    selected: bool,
    mode: TileMode,
    busy: bool,
    height: f32,
) -> (bool, cpui::Response, cpui::Response) {
    let (label, card) = ui
        .column()
        .w_fill()
        .h(height)
        .center()
        .px(6)
        .gap(4)
        .disabled(busy)
        .children_with_response(|ui| {
            if mode == TileMode::FolderPreview {
                folder_cover(ui, std::slice::from_ref(entry), icons, height);
            } else {
                symbol(ui, entry, icons, height);
            }
            caption(ui, &entry.label, &tile_caption(&entry.label), selected)
        });
    if !ui.is_dragging() {
        if card.hovered() && !busy {
            ui.set_cursor(cpui::CursorIcon::Pointer);
        }
        if entry.members.is_empty() {
            ui.tooltip(&card, entry.path.display());
        } else {
            ui.tooltip(
                &card,
                format_args!("{} · {} 个应用", entry.label, entry.members.len()),
            );
        }
    }
    (label.clicked() || card.clicked(), card, label)
}
const GHOST_SIDE: f32 = 48.;
fn ghost(ui: &mut Ui<'_>, icon: impl FnOnce(&mut Ui<'_>), description: impl FnOnce(&mut Ui<'_>)) {
    if !ui.is_dragging() || ui.drag_outside_window() {
        return;
    }
    let Some((x, y)) = ui.pointer() else { return };
    const WIDTH: f32 = 180.;
    ui.overlay(cpui::Place::At(x - WIDTH / 2., y - GHOST_SIDE / 2.))
        .w(WIDTH)
        .items_center()
        .gap(3)
        .opacity(0.9)
        .children(|ui| {
            ui.column()
                .w(GHOST_SIDE)
                .h(GHOST_SIDE)
                .center()
                .children(icon);
            description(ui);
        });
}

fn floating(ui: &mut Ui<'_>, entry: &Entry, icons: &icons::Icons, hint: Option<&str>) {
    ghost(
        ui,
        |ui| {
            symbol(
                ui,
                entry,
                icons,
                if entry.members.is_empty() { 112. } else { 90. },
            )
        },
        |ui| {
            ui.text(tile_caption(&entry.label).as_ref());
            if let Some(h) = hint {
                ui.text(h).muted();
            }
        },
    );
}

#[derive(Clone)]
struct Entry {
    members: Vec<Entry>,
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
            members: Vec::new(),
            folded: label.to_lowercase(),
            label,
            icon,
        }
    }
}

use folders::{Edit as Change, Item};
impl Entry {
    fn from_item(item: Item, defaults: &[(PathBuf, &str, IconName)]) -> Self {
        match item {
            Item::App(path) => Self::new(path, defaults),
            Item::Folder { name, members } => Self {
                path: members[0].clone(),
                folded: name.to_lowercase(),
                label: name,
                icon: IconName::Folder,
                members: members
                    .into_iter()
                    .map(|p| Self::new(p, defaults))
                    .collect(),
            },
        }
    }
    fn snapshot(&self) -> Item {
        if self.members.is_empty() {
            Item::App(self.path.clone())
        } else {
            Item::Folder {
                name: self.label.clone(),
                members: self.members.iter().map(|e| e.path.clone()).collect(),
            }
        }
    }
    fn apps(&self) -> &[Entry] {
        if self.members.is_empty() {
            std::slice::from_ref(self)
        } else {
            &self.members
        }
    }
}
struct Undo {
    until: std::time::Instant,
    entries: Vec<Entry>,
    layout: placement::Layout,
    focus: usize,
    message: String,
}
struct Saved {
    removed: Option<(usize, String)>,
    layout: placement::Layout,
    items: Vec<Item>,
    focus: Option<usize>,
    inside: Option<usize>,
    leave: bool,
}

#[derive(Default)]
struct Launcher {
    layout: placement::Layout,
    preview: Option<GridPreview>,
    hover: placement::Hover,
    tracking: reorder::Tracking,
    icons: icons::Icons,
    hotkey: Option<Hotkey>,
    hotkey_config: hotkey::Config,
    hotkey_text: String,
    hotkey_storage: Option<PathBuf>,
    recording_hotkey: bool,
    initialized: bool,
    fit_pending: bool,
    pending: Option<Receiver<io::Result<()>>>,
    error: Option<String>,
    defaults: Vec<(PathBuf, &'static str, IconName)>,
    entries: Vec<Entry>,
    page: usize,
    bin: trash::Bin,
    undo: Option<Undo>,
    search: search::Search,
    focus_search: bool,
    storage: Option<PathBuf>,
    saving: Option<Receiver<io::Result<Saved>>>,
    discovery: Option<Receiver<io::Result<Vec<discovery::Shortcut>>>>,
    catalog: catalog::Catalog,
    library_drag: Option<Vec<PathBuf>>,
    drawer: drawer::Drawer,
    page_size: usize,
    folder: Option<folder_view::View>,
    searchable: Vec<Entry>,
    drag_cancelled: bool,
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
            let list = library::load_layout(&file)?.map(|(items, layout)| {
                state.layout = layout;
                items
            });
            state.storage = Some(file);
            Ok(list)
        });
        let hotkey_loaded = library::hotkey_location().and_then(|file| {
            let text = library::load_hotkey(&file)?;
            state.hotkey_storage = Some(file);
            Ok(text)
        });
        match hotkey_loaded {
            Ok(Some(text)) => match hotkey::Config::parse(&text) {
                Some(config) => {
                    state.hotkey_config = config;
                }
                None => state.error = Some("快捷键配置无效，已恢复默认值".into()),
            },
            Ok(None) => {}
            Err(e) => state.error = Some(format!("快捷键配置只读：{e}")),
        }
        state.hotkey_text = state.hotkey_config.text().to_owned();
        let paths = match loaded {
            Ok(Some(paths)) => paths,
            result => {
                if let Err(e) = result {
                    state.error = Some(format!("只读：{e}"));
                }
                state
                    .defaults
                    .iter()
                    .map(|(path, _, _)| Item::App(path.clone()))
                    .collect()
            }
        };
        state.set_items(paths);
        state
    }

    fn apply_hotkey(&mut self, waker: cpui::Waker) {
        let Some(config) = hotkey::Config::parse(&self.hotkey_text) else {
            self.error = Some("快捷键格式无效。请使用 Ctrl+Alt+Space 或 Ctrl+Shift+F8".into());
            return;
        };
        let previous_config = self.hotkey_config.clone();
        let previous = self.hotkey.take();
        drop(previous);
        let Some(next) = Hotkey::register(waker.clone(), &config) else {
            self.hotkey = Hotkey::register(waker, &previous_config);
            self.error = Some("快捷键注册失败，可能已被其他程序占用".into());
            return;
        };
        self.hotkey_config = config;
        self.hotkey_text = self.hotkey_config.text().to_owned();
        self.hotkey = Some(next);
        if let Some(path) = &self.hotkey_storage
            && let Err(e) = library::save_hotkey(path, self.hotkey_config.text())
        {
            self.error = Some(format!("快捷键已生效，但保存失败：{e}"));
            return;
        }
        if self.hotkey_storage.is_none() {
            self.error = Some("快捷键已生效，但配置目录不可写，重启后不会保留".into());
            return;
        }
        self.error = None;
    }

    fn set_items(&mut self, items: Vec<Item>) {
        self.entries = items
            .into_iter()
            .map(|item| Entry::from_item(item, &self.defaults))
            .collect();
        self.searchable = self.entries.iter().flat_map(Entry::apps).cloned().collect();
    }
    fn change(&mut self, change: Change, waker: cpui::Waker) {
        let Some(file) = self.storage.clone() else {
            return;
        };
        if self.saving.is_some() || self.pending.is_some() {
            return;
        }
        if let Change::Move(drag, gap) = &change
            && reorder::destination(drag.index, *gap, self.entries.len()).is_none()
        {
            return;
        }
        let restore = matches!(change, Change::Restore);
        let (mut layout, mut items, restore_focus) = if restore {
            let Some(u) = self
                .undo
                .as_ref()
                .filter(|u| u.until > std::time::Instant::now())
            else {
                return;
            };
            (
                u.layout.clone(),
                u.entries.iter().map(Entry::snapshot).collect::<Vec<_>>(),
                Some(u.focus),
            )
        } else {
            (
                self.layout.clone(),
                self.entries.iter().map(Entry::snapshot).collect(),
                None,
            )
        };
        let removed = match &change {
            Change::Remove(i) => self.entries.get(*i).map(|e| {
                (
                    *i,
                    if e.members.is_empty() {
                        format!("已移除「{}」", tile_caption(&e.label))
                    } else {
                        format!(
                            "已移除「{}」及 {} 个入口",
                            tile_caption(&e.label),
                            e.members.len()
                        )
                    },
                )
            }),
            Change::RemoveMember(i, j) => self
                .entries
                .get(*i)
                .and_then(|e| e.members.get(*j))
                .map(|e| (*i, format!("已移除「{}」", tile_caption(&e.label)))),
            _ => None,
        };
        let (tx, rx) = mpsc::channel();
        self.error = None;
        let task = thread::Builder::new()
            .name("save-list".into())
            .spawn(move || {
                let result = (|| {
                    let inside = match &change {
                        Change::SortInside(i, drag, gap) => items
                            .get(*i)
                            .and_then(|e| reorder::destination(drag.index, *gap, e.paths().len())),
                        _ => None,
                    };
                    let mut leave = restore
                        || matches!(
                            &change,
                            Change::Extract(..) | Change::Dissolve(..) | Change::Remove(_)
                        );
                    if let Change::RemoveMember(i, _) = &change {
                        leave = items.get(*i).is_some_and(|e| e.paths().len() == 2);
                    }
                    let focus = if restore {
                        restore_focus
                    } else {
                        layout.apply(&mut items, change)?
                    };
                    library::save_layout(&file, &items, &layout)?;
                    Ok(Saved {
                        removed,
                        layout,
                        items,
                        focus,
                        inside,
                        leave,
                    })
                })();
                let _ = tx.send(result);
                waker.wake();
            });
        match task {
            Ok(_) => self.saving = Some(rx),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn feedback(&mut self, ui: &mut Ui<'_>) {
        self.bin.paint(ui);
        let Some(undo) = &self.undo else {
            return;
        };
        let remaining = undo
            .until
            .saturating_duration_since(std::time::Instant::now());
        if remaining.is_zero() {
            self.undo = None;
            return;
        }
        ui.request_repaint_after(remaining);
        if self.saving.is_some() || self.pending.is_some() || ui.is_dragging() || self.catalog.open
        {
            return;
        }
        let (w, h) = ui.window_size();
        let width = 380_f32.min(w);
        // Do not intercept editing shortcuts in the folder title or a search query.
        let mut restore =
            self.folder.is_none() && self.search.text.is_empty() && ui.take_key(Key::Undo);
        ui.overlay(cpui::Place::At((w - width) * 0.5, (h - 174.).max(0.)))
            .w(width)
            .bg_surface()
            .rounded_lg()
            .p(8)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.text(&undo.message).truncate();
                    ui.spacer();
                    restore |= ui.button("撤销").primary().clicked();
                });
            });
        if restore {
            self.change(Change::Restore, ui.waker());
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
            Ok(Saved {
                removed,
                layout,
                items,
                focus,
                inside,
                leave,
            }) => {
                self.search.clear();
                self.focus_search = true;
                // Move the pre-save snapshot into a single timed undo slot only
                // once the atomic disk replacement has succeeded.
                self.undo = removed.map(|(index, message)| {
                    self.bin.accepted();
                    Undo {
                        until: std::time::Instant::now() + std::time::Duration::from_secs(5),
                        focus: self.layout.cell(index),
                        layout: std::mem::take(&mut self.layout),
                        entries: std::mem::take(&mut self.entries),
                        message,
                    }
                });
                self.icons
                    .retain(|key| items.iter().flat_map(Item::paths).any(|p| p == key));
                self.layout = layout;
                self.preview = None;
                self.set_items(items);
                if leave {
                    self.folder = None;
                }
                if let Some(view) = &mut self.folder {
                    if let Some(target) = inside {
                        view.saved_order(target);
                    } else {
                        view.saved_name(&self.entries[view.index].label);
                    }
                }
                let size = self.page_size.max(1);
                self.page = focus
                    .map(|i| i / size)
                    .unwrap_or(self.page)
                    .min(self.layout.len(self.entries.len()).saturating_sub(1) / size);
                self.catalog.sync(&self.entries);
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

/// Hit-testing and the release event must use exactly the same zones. The
/// preview payload disappears on the release frame, before the UI is built.
fn slot_drop(
    ui: &Ui<'_>,
    mut target: reorder::Hit,
    entries: &[Entry],
    layout: &placement::Layout,
    slot: usize,
    capacity: usize,
    hover: &mut placement::Hover,
) -> (Option<String>, Option<Change>, Option<GridPreview>) {
    let none = (None, None, None);
    let (x, drop) = {
        let Some((x, _)) = target.pointer_relative() else {
            return none;
        };
        (x, target.drop())
    };
    let Some(source) = drop.as_ref().or_else(|| ui.drag_payload::<reorder::Drag>()) else {
        return none;
    };
    let Some(origin) = entries.get(source.index) else {
        return none;
    };
    if !source.valid(capacity, Some(&origin.path)) {
        return none;
    }
    let Some(index) = layout.at(slot, entries.len()) else {
        if layout.manual() {
            return (
                Some("放到空位".into()),
                drop.map(|s| Change::Place(s, slot)),
                Some(GridPreview::Position(slot)),
            );
        }
        return none;
    };
    let entry = &entries[index];
    let label = tile_caption(&entry.label);
    let zone = hover.zone(slot, x, source.index != index && origin.members.is_empty());
    if source.index == index {
        return (Some("原位置".into()), None, Some(GridPreview::Source));
    }
    if zone == folders::Zone::Group {
        let hint = if entry.members.is_empty() {
            format!("与「{label}」建组")
        } else {
            format!("加入「{label}」")
        };
        return (
            Some(hint),
            drop.map(|s| Change::Group(s, index)),
            entry
                .members
                .is_empty()
                .then_some(GridPreview::NewFolder(index)),
        );
    }
    if layout.manual() {
        return (
            Some(format!("与「{label}」交换")),
            drop.map(|s| Change::Place(s, slot)),
            Some(GridPreview::Position(slot)),
        );
    }
    let after = zone == folders::Zone::After;
    let gap = index + usize::from(after);
    let pos = reorder::destination(source.index, gap, entries.len());
    let direction = if after { "之后" } else { "之前" };
    (
        Some(format!("放在「{label}」{direction}")),
        drop.map(|s| Change::Move(s, gap)),
        pos.map(GridPreview::Position),
    )
}

// All edge panels are overlays in logical window coordinates. The grid never
// subtracts their dimensions, even when the catalog is opened from the toolbar.
fn main_grid(width: f32, height: f32, pad: f32) -> (Grid, bool) {
    let compact = height < 430.;
    (
        Grid::new(width - 2. * pad, height - if compact { 166. } else { 218. }),
        compact,
    )
}
fn shelf_bounds(width: f32, height: f32) -> cpui::Rect {
    let h = (height * 0.43)
        .clamp(196., 480.)
        .min((height - 228.).max(164.))
        .min(height.max(0.));
    cpui::Rect {
        x: 0.,
        y: height - h,
        w: width,
        h,
    }
}

#[cfg(test)]
#[test]
fn drawer_boundary_and_full_window_grid() {
    for (width, height) in [
        (1920., 1032.),
        (1280., 720.),
        (800., 540.),
        (1024., 768.5),
        (640., 400.),
    ] {
        let rect = shelf_bounds(width, height);
        assert!(rect.h > 0. && rect.y > 0. && (rect.y + rect.h - height).abs() < 0.01);
        assert!(!rect.contains(width / 2., rect.y - 0.5));
        assert!(rect.contains(width / 2., rect.y));
        let pad = (width * 0.035).clamp(14., 64.);
        let (grid, compact) = main_grid(width, height, pad);
        assert_eq!(compact, height < 430.);
        assert_eq!(
            grid.capacity,
            Grid::new(width - 2. * pad, height - if compact { 166. } else { 218. }).capacity
        );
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
            if !self.recording_hotkey {
                self.hotkey = Hotkey::register(app.waker(), &self.hotkey_config);
            }
            if self.hotkey.is_none() && !self.recording_hotkey {
                self.error = Some("快捷键注册失败，请在界面中更换组合键".into());
            }
        }
        let mut toggle = false;
        if let Some(key) = &self.hotkey {
            match key.pressed() {
                Ok(pressed) => toggle = pressed,
                Err(_) => {
                    self.hotkey = None;
                    self.error = Some("快捷键监听已停止，请重新设置".into());
                }
            }
        }
        self.finish_save();
        self.finish_discovery();
        self.catalog.icons.finish();
        self.icons.finish();
        let result = self.completed();
        if result == Some(true) {
            self.catalog.close();
            self.drawer = drawer::Drawer::default();
            self.library_drag = None;
            self.folder = None;
            self.search.clear();
            self.focus_search = true;
        }
        if toggle {
            if app.is_window_visible(Window::MAIN) {
                app.hide_window(Window::MAIN);
            } else {
                if !workspace::fit_to_cursor() {
                    self.fit_pending = true;
                }
                self.focus_search = true;
                app.focus_window(Window::MAIN);
            }
        } else if first_frame || result == Some(false) {
            // An explicit focus request restores minimized windows. The fallback
            // remains usable even if the Windows monitor query fails.
            if !workspace::fit_to_cursor() {
                self.fit_pending = true;
            }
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
        if self.recording_hotkey {
            if dismiss {
                self.recording_hotkey = false;
                self.hotkey = Hotkey::register(ui.waker(), &self.hotkey_config);
                dismiss = false;
                ui.request_repaint();
            } else if let Some(shortcut) = ui
                .input()
                .shortcuts
                .iter()
                .find(|shortcut| shortcut.mods.ctrl || shortcut.mods.alt || shortcut.mods.shift)
            {
                let captured = shortcut.to_string();
                self.recording_hotkey = false;
                self.hotkey_text = captured;
                self.apply_hotkey(ui.waker());
                ui.request_repaint();
            }
        }
        if !ui.is_dragging() {
            self.drag_cancelled = false;
        }
        if dismiss && (ui.is_dragging() || self.library_drag.is_some() || self.bin.active()) {
            self.library_drag = None;
            self.catalog.pressed = None;
            self.drag_cancelled = true;

            dismiss = false;
            ui.request_repaint();
        }
        let (width, height) = ui.window_size();
        let pad = (width * 0.035).clamp(14., 64.);
        let scope = self.folder.as_ref().map(|view| view.index);
        let (entries, capacity) = if let Some(i) = scope {
            (
                &self.entries[i].members,
                folder_view::geometry(width, height, self.entries[i].members.len())
                    .1
                    .capacity,
            )
        } else {
            (&self.entries, main_grid(width, height, pad).0.capacity)
        };
        let allowed = !locked
            && !dismiss
            && !self.drag_cancelled
            && !self.catalog.open
            && !self.search.active();
        let removal = self
            .bin
            .update(ui, scope, entries, capacity, allowed, &self.icons);
        let hot = self.bin.hot() || removal.is_some();
        if let Some(i) = removal {
            let change = scope.map_or(Change::Remove(i), |parent| Change::RemoveMember(parent, i));
            self.change(change, ui.waker());
        }
        let busy = busy || removal.is_some();
        let locked = locked || busy;
        let modal = self.folder.is_some();
        let folder_dismiss = modal && dismiss;
        if modal {
            dismiss = false;
        }
        let folder_busy = busy;
        let folder_locked = locked;
        let busy = busy || modal;
        let locked = locked || modal;
        if dismiss && self.catalog.open {
            self.catalog.escape();
            self.focus_search = !self.catalog.open;
            dismiss = false;
            ui.request_repaint();
        } else if dismiss && !self.search.text.is_empty() {
            self.search.clear();
            self.focus_search = true;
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

        let drawer = shelf_bounds(width, height);
        let inside = ui.pointer().is_some_and(|(x, y)| drawer.contains(x, y));
        let may_open = !modal
            && !self.catalog.open
            && !close_library
            && !dismiss
            && !busy
            && !self.bin.active()
            && removal.is_none()
            && !self.drag_cancelled
            && self.library_drag.is_none();
        if self.drawer.trigger(ui, may_open) {
            self.catalog.open = true;
            self.catalog.focus = true;
            self.focus_search = false;
            scan_library = !self.catalog.loaded;
        }
        let over_drawer = self.catalog.open && inside;
        let (grid, compact) = main_grid(width, height, pad);
        if self.page_size != grid.capacity {
            self.page = (self.page * self.page_size) / grid.capacity;
            self.page_size = grid.capacity;
        }
        ui.column()
            .fill()
            .bg_surface()
            .disabled(modal)
            .children(|ui| {
                ui.column()
                    .fill()
                    .px(pad)
                    .py(if compact { 8 } else { 20 })
                    .gap(if compact { 6 } else { 12 })
                    .children(|ui| {
                        ui.row().w_fill().gap(6).children(|ui| {
                            ui.heading("快速启动");
                            ui.spacer();
                            let toggle = ui
                                .button(if self.layout.manual() {
                                    "自动排列：关"
                                } else {
                                    "自动排列：开"
                                })
                                .disabled(locked || self.search.active())
                                .response();
                            ui.tooltip(
                                &toggle,
                                "关闭后可拖至任意空格；重新开启会按现有顺序收紧空位",
                            );
                            if toggle.clicked() {
                                action = Some(Change::Manual(!self.layout.manual()));
                            }
                            if ui.button("应用库").icon(IconName::Folder).clicked() {
                                if self.catalog.open {
                                    close_library = true;
                                } else {
                                    self.drawer.reset();
                                    self.catalog.open = true;
                                    self.catalog.focus = true;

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
                                .button("退出")
                                .ghost()
                                .icon(IconName::Power)
                                .disabled(busy)
                                .clicked()
                            {
                                ui.quit();
                            }
                        });
                        {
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
                                if self.focus_search && !self.catalog.open && !modal {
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
                            self.search.refresh(&self.searchable);
                            self.search.step(delta);
                            if submit && !busy && !self.catalog.open {
                                launch = self
                                    .search
                                    .selected()
                                    .map(|i| self.searchable[i].path.clone());
                            }
                        }
                        let display = if self.search.active() {
                            &self.searchable
                        } else {
                            &self.entries
                        };
                        let total = self.search.count(display.len());
                        let manual = self.layout.manual() && !self.search.active();
                        let extent = if manual {
                            self.layout.len(total)
                        } else {
                            total
                        };
                        let pages = extent.div_ceil(grid.capacity).max(1);
                        let page = self.search.page(self.page, grid.capacity).min(pages - 1);
                        let start = page * grid.capacity;
                        let mut indices = [0; 96];
                        let visible = if manual {
                            let mut count = 0;
                            for slot in start..start + grid.capacity {
                                if let Some(i) = self.layout.at(slot, total) {
                                    indices[count] = i;
                                    count += 1;
                                }
                            }
                            &indices[..count]
                        } else {
                            self.search
                                .visible(page, display.len(), &mut indices[..grid.capacity])
                        };
                        {
                            // Give each visible application or folder its first icon before
                            // spending the remaining cache budget on secondary thumbnails.
                            let covers = visible.iter().map(|&i| display[i].path.as_path());
                            let previews = visible
                                .iter()
                                .flat_map(|&i| display[i].members.iter().skip(1).take(3))
                                .map(|e| e.path.as_path());
                            self.icons
                                .request(covers.chain(previews).take(96), ui.waker());
                        }
                        // Fixed tracks keep an incomplete final row aligned with the full pages.
                        // The shelf and the main panel have distinct payloads. Never interpret
                        // a filtered or disabled target as a gap in the underlying list.
                        let reorderable = !locked && !self.search.active() && !self.drag_cancelled;
                        // CPUI's drag_payload is only for previews. On mouse-up the target
                        // owns the payload, so never require a live preview to accept a drop.
                        let moving = ui
                            .drag_payload::<reorder::Drag>()
                            .filter(|drag| {
                                reorderable
                                    && drag.valid(
                                        grid.capacity,
                                        self.entries.get(drag.index).map(|e| e.path.as_path()),
                                    )
                            })
                            .cloned();
                        let mut insertion: Option<(reorder::Drag, usize)> = None;
                        let mut hint = None;
                        self.tracking.frame(ui, reorderable && !over_drawer && !hot);
                        let mut next_preview = None;
                        let mut import_slot = None;
                        let library_release = ui.input().released
                            && !over_drawer
                            && !self.search.active()
                            && (self.library_drag.is_some() || self.catalog.pressed.is_some());
                        let (_, area) = ui.column().fill().children_with_response(|ui| {
                            if visible.is_empty()
                                && (!manual
                                    || (display.is_empty()
                                        && self.library_drag.is_none()
                                        && self.catalog.pressed.is_none()))
                            {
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
                                    let slots = if manual { grid.capacity } else { visible.len() };
                                    for (local, value) in visible
                                        .iter()
                                        .copied()
                                        .chain(std::iter::repeat(0))
                                        .take(slots)
                                        .enumerate()
                                    {
                                        let slot = start + local;
                                        let original = if manual {
                                            self.layout.at(slot, total)
                                        } else {
                                            Some(value)
                                        };
                                        let position = GridPreview::position(self.preview);
                                        let shown = if let Some(drag) = &moving {
                                            if manual {
                                                let from = self.layout.cell(drag.index);
                                                if slot == from {
                                                    position
                                                        .and_then(|to| self.layout.at(to, total))
                                                } else if position == Some(slot) {
                                                    None
                                                } else {
                                                    original
                                                }
                                            } else {
                                                match self.preview {
                                                    Some(GridPreview::Position(to)) => {
                                                        placement::preview(slot, drag.index, to)
                                                    }
                                                    Some(GridPreview::NewFolder(_)) | None => {
                                                        folder_preview_entry(
                                                            slot, drag.index, total,
                                                        )
                                                    }
                                                    Some(GridPreview::Source) => original
                                                        .filter(|&index| index != drag.index),
                                                }
                                            }
                                        } else {
                                            original
                                        };
                                        // Keep the drop surface fixed while only the content moves.
                                        let (tile, cell) = ui.key(("slot", slot), |ui| {
                                            ui.column()
                                                .w_fill()
                                                .h(grid.tile)
                                                .children_with_response(|ui| {
                                                    shown.and_then(|index| {
                                                        display.get(index).map(|entry| {
                                                            let (clicked, card, label) = ui.key(
                                                                (
                                                                    &entry.path,
                                                                    !entry.members.is_empty(),
                                                                ),
                                                                |ui| {
                                                                    app_tile(
                                                                        ui,
                                                                        entry,
                                                                        &self.icons,
                                                                        self.search.selected()
                                                                            == Some(index),
                                                                        TileMode::grid(
                                                                            moving
                                                                                .as_ref()
                                                                                .map(|d| d.index),
                                                                            self.preview,
                                                                            index,
                                                                        ),
                                                                        busy,
                                                                        grid.tile,
                                                                    )
                                                                },
                                                            );
                                                            if !over_drawer
                                                                && reorderable
                                                                && moving.is_none()
                                                            {
                                                                let pickup = || reorder::Drag {
                                                                    index,
                                                                    path: entry.path.clone(),
                                                                    capacity: grid.capacity,
                                                                };
                                                                let _started = ui
                                                                    .drag_source(&card, pickup)
                                                                    || ui.drag_source(
                                                                        &label, pickup,
                                                                    );
                                                            }
                                                            (clicked, index)
                                                        })
                                                    })
                                                })
                                        });
                                        if library_release && let Some((x, y)) = ui.pointer() {
                                            let rect = cell.rect();
                                            let half = TILE_GAP as f32 / 2.;
                                            if x >= rect.x - half
                                                && x < rect.x + rect.w + half
                                                && y >= rect.y - half
                                                && y < rect.y + rect.h + half
                                            {
                                                import_slot = Some(
                                                    slot + usize::from(
                                                        !manual && x >= rect.x + rect.w / 2.,
                                                    ),
                                                );
                                            }
                                        }
                                        if !over_drawer && reorderable {
                                            let target = self.tracking.target(
                                                ui,
                                                &cell,
                                                TILE_GAP as f32 / 2.,
                                            );
                                            let (preview, change, pos) = slot_drop(
                                                ui,
                                                target,
                                                &self.entries,
                                                &self.layout,
                                                slot,
                                                grid.capacity,
                                                &mut self.hover,
                                            );
                                            if preview.is_some() {
                                                hint = preview;
                                                next_preview = pos;
                                            }
                                            if let Some(change) = change {
                                                action = Some(change);
                                                launch = None;
                                            }
                                        }
                                        if let Some((true, index)) = tile
                                            && !library_release
                                            && !over_drawer
                                            && !busy
                                            && moving.is_none()
                                            && action.is_none()
                                            && !self.drag_cancelled
                                        {
                                            let entry = &display[index];
                                            if !entry.members.is_empty() {
                                                self.folder =
                                                    Some(folder_view::View::new(index, entry));
                                                self.focus_search = false;

                                                self.catalog.close();
                                                self.error = None;
                                                ui.request_repaint();
                                            } else {
                                                launch = Some(entry.path.clone());
                                            }
                                        }
                                    }
                                });
                        });
                        if !over_drawer
                            && reorderable
                            && !manual
                            && hint.is_none()
                            && action.is_none()
                        {
                            let mut background = self.tracking.target(ui, &area, 0.);
                            if background.hovered() {
                                let gap = ((page + 1) * grid.capacity).min(self.entries.len());
                                hint = Some("放到本页末尾".into());
                                next_preview = moving
                                    .as_ref()
                                    .and_then(|s| {
                                        reorder::destination(s.index, gap, self.entries.len())
                                    })
                                    .map(GridPreview::Position);
                                if let Some(drag) = background.drop() {
                                    insertion = Some((drag, gap));
                                }
                            }
                        }
                        if moving.is_none() || hint.is_none() {
                            self.hover = Default::default();
                        }
                        if moving.is_none() {
                            next_preview = None;
                        }
                        if self.preview != next_preview {
                            self.preview = next_preview;
                            ui.request_repaint();
                        }
                        // The overlay may already be gone. Keep ownership until release,
                        // but discard cached data after Escape, loss of capture or cancellation.
                        if locked || self.drag_cancelled {
                            self.library_drag = None;
                            self.catalog.pressed = None;
                        } else if let Some(paths) = ui.drag_payload::<Vec<PathBuf>>() {
                            if self.library_drag.is_none() {
                                self.library_drag = Some(paths.clone());
                            }
                            self.catalog.pressed = None;
                        } else if ui.input().released {
                            let held = self
                                .library_drag
                                .take()
                                .or_else(|| self.catalog.pressed.take());
                            let direct = ui.drop_target::<Vec<PathBuf>>(&area).drop();
                            if !over_drawer
                                && ui
                                    .pointer()
                                    .is_some_and(|(x, y)| area.rect().contains(x, y))
                                && let Some(links) = direct.or(held)
                            {
                                action = Some(match import_slot {
                                    Some(slot) => Change::ImportAt(links, slot),
                                    None => Change::Import(links),
                                });
                                launch = None;
                            }
                        } else {
                            self.library_drag = None;
                            if !ui.input().down {
                                self.catalog.pressed = None;
                            }
                        }
                        ui.row().w_fill().gap(6).children(|ui| {
                            if self.saving.is_some() {
                                ui.text("正在保存…").muted();
                            } else if self.search.active() {
                                ui.text(format_args!("{} 项 · ↑ ↓ 选择 · Enter 启动", total))
                                    .muted();
                            } else {
                                ui.text(format_args!("共 {} 个应用", self.searchable.len()))
                                    .muted();
                            }
                            ui.spacer();
                            if pages > 1 {
                                let previous = ui
                                    .button("上一页")
                                    .small()
                                    .disabled(page == 0 || busy)
                                    .response();
                                if !over_drawer && reorderable && page > 0 {
                                    let mut target = self.tracking.target(ui, &previous, 0.);
                                    if target.hovered() {
                                        hint = Some("移至上一页末尾".to_owned());
                                        if let Some(drag) = target.drop() {
                                            insertion = Some((drag, page * grid.capacity - 1));
                                        }
                                    }
                                }
                                if !over_drawer && previous.clicked() && moving.is_none() {
                                    self.search.set_page(
                                        &mut self.page,
                                        page.saturating_sub(1),
                                        grid.capacity,
                                    );
                                    self.focus_search = true;
                                }
                                ui.text(format_args!("{} / {}", page + 1, pages));
                                let next = ui
                                    .button("下一页")
                                    .small()
                                    .disabled(page + 1 >= pages || busy)
                                    .response();
                                if !over_drawer && reorderable && page + 1 < pages {
                                    let mut target = self.tracking.target(ui, &next, 0.);
                                    if target.hovered() {
                                        hint = Some("移至下一页开头".to_owned());
                                        if let Some(drag) = target.drop() {
                                            insertion =
                                                Some((drag, (page + 1) * grid.capacity + 1));
                                        }
                                    }
                                }
                                if !over_drawer && next.clicked() && moving.is_none() {
                                    self.search.set_page(
                                        &mut self.page,
                                        (page + 1).min(pages - 1),
                                        grid.capacity,
                                    );
                                    self.focus_search = true;
                                }
                            }
                        });
                        if !over_drawer && let Some((drag, gap)) = insertion {
                            launch = None;
                            if drag.valid(
                                grid.capacity,
                                self.entries.get(drag.index).map(|e| e.path.as_path()),
                            ) {
                                if manual {
                                    let slot = if gap < start {
                                        start - 1
                                    } else {
                                        start + grid.capacity
                                    };
                                    action = Some(Change::Place(drag, slot));
                                } else {
                                    action = Some(Change::Move(drag, gap));
                                }
                            }
                        } else if let Some(drag) = moving {
                            launch = None;
                            if !hot {
                                floating(
                                    ui,
                                    &self.entries[drag.index],
                                    &self.icons,
                                    hint.as_deref(),
                                );
                            }
                        }
                        if !compact {
                            ui.separator();
                            ui.row().w_fill().gap(6).children(|ui| {
                                ui.text("显示/隐藏").muted();
                                let shortcut = ui
                                    .text_input(&mut self.hotkey_text)
                                    .placeholder("Ctrl+Alt+Space")
                                    .w(180.)
                                    .response();
                                ui.kbd(self.hotkey_config.label());
                                if self.recording_hotkey {
                                    ui.text("按下组合键，Esc 取消").muted();
                                    if ui.button("取消录制").small().clicked() {
                                        self.recording_hotkey = false;
                                        self.hotkey =
                                            Hotkey::register(ui.waker(), &self.hotkey_config);
                                    }
                                } else {
                                    if ui.button("录制").small().clicked() {
                                        self.hotkey = None;
                                        self.recording_hotkey = true;
                                        self.hotkey_text.clear();
                                    }
                                    if ui.button("应用").small().clicked() || shortcut.submitted()
                                    {
                                        self.apply_hotkey(ui.waker());
                                    }
                                }
                                ui.spacer();
                                let label = if self.search.active() {
                                    "清空  Esc"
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
            });
        if modal && let Some(view) = &mut self.folder {
            let index = view.index;
            let out = ui.key(("folder", index), |ui| {
                view.show(
                    ui,
                    &self.entries[index],
                    &mut self.icons,
                    folder_locked || self.drag_cancelled,
                    hot,
                    self.error.as_deref(),
                    folder_dismiss,
                )
            });
            if out.back && !folder_busy {
                self.folder = None;
                self.error = None;
                self.focus_search = true;
                ui.request_repaint();
            } else if let Some(edit) = out.edit {
                self.change(edit, ui.waker());
            } else if let Some(path) = out.launch {
                self.start(path, ui.waker());
            }
            self.feedback(ui);
            return;
        }
        let was_open = self.catalog.open;
        let travel = self.drawer.fraction(ui, was_open);
        let visible_height = drawer.h * travel;
        if travel > 0. && drawer.h > 0. {
            let shelf = drawer.h;
            ui.overlay(cpui::Place::At(drawer.x, height - visible_height))
                .w(drawer.w)
                .h(visible_height)
                .bg_surface()
                .disabled(!was_open)
                .gap(0)
                .children(|ui| {
                    let out = ui.key("start-menu-shelf", |ui| {
                        self.catalog
                            .show(ui, shelf, self.discovery.is_some(), locked || !was_open)
                    });
                    scan_library |= out.refresh;
                    close_library |= out.close;
                    if !out.add.is_empty() {
                        action = Some(Change::Import(out.add));
                    }
                });
        }
        // Evaluate after declaring the rows so a single fast move can both
        // begin the CPUI drag and cross the boundary in this same frame.
        if let Some(paths) = ui.drag_payload::<Vec<PathBuf>>()
            && !self.drag_cancelled
        {
            let count = paths.len();
            if self.library_drag.is_none() {
                self.library_drag = Some(paths.clone());
            }
            self.catalog.floating(ui, count);
        }
        if self.catalog.open
            && !close_library
            && self.drawer.leave(
                inside,
                self.library_drag.is_some() || self.catalog.pressed.is_some(),
            )
        {
            self.catalog.open = false;
            self.catalog.focus = false;
            self.focus_search = true;
            self.drawer.reset();
            ui.request_repaint();
        }
        if scan_library {
            self.scan_library(ui.waker());
        }
        if close_library {
            self.drawer.reset();
            self.library_drag = None;
            self.catalog.close();
            self.focus_search = true;
            ui.request_repaint();
        }
        if let Some(change) = action {
            self.change(change, ui.waker());
        } else if let Some(path) = launch {
            self.start(path, ui.waker());
        }
        self.feedback(ui);
        if dismiss {
            self.search.clear();
            self.focus_search = true;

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
    fn folder_transaction_round_trips_and_preserves_members_on_failure() -> io::Result<()> {
        let root = std::env::temp_dir().join(format!(
            "wlr-folder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root)?;
        let path = root.join("apps.v1");
        let exe = root.join("test.exe");
        let link = root.join("启动入口.lnk");
        let mut app = Launcher {
            storage: Some(path.clone()),
            page_size: 6,
            ..Default::default()
        };
        app.set_items(vec![Item::App(exe.clone()), Item::App(link.clone())]);
        fn perform(app: &mut Launcher, edit: Change) {
            let (tx, rx) = mpsc::channel();
            app.change(
                edit,
                cpui::Waker::new(move || {
                    let _ = tx.send(());
                }),
            );
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            app.finish_save();
        }
        perform(
            &mut app,
            Change::Group(
                reorder::Drag {
                    index: 0,
                    path: exe.clone(),
                    capacity: 6,
                },
                1,
            ),
        );
        assert!(app.error.is_none());
        assert_eq!(app.entries.len(), 1);
        app.folder = Some(folder_view::View::new(0, &app.entries[0]));
        perform(&mut app, Change::Rename(0, "工具箱".into()));
        let saved = library::load_items(&path)?.unwrap();
        assert_eq!(
            saved,
            [Item::Folder {
                name: "工具箱".into(),
                members: vec![link, exe.clone()]
            }]
        );
        app.set_items(saved.clone());
        app.search.text = "test".into();
        app.search.refresh(&app.searchable);
        assert_eq!(app.searchable[app.search.selected().unwrap()].path, exe);
        app.storage = Some(root.clone());
        perform(&mut app, Change::Extract(0, 0));
        assert!(app.error.is_some());
        assert!(app.folder.is_some());
        assert_eq!(app.entries[0].snapshot(), saved[0]);
        assert_eq!(library::load_items(&path)?, Some(saved));
        app.storage = Some(path.clone());
        perform(&mut app, Change::Extract(0, 0));
        assert!(app.folder.is_none());
        assert_eq!(app.entries.len(), 2);
        assert_eq!(app.entries[0].path, exe);
        std::fs::remove_file(path)?;
        std::fs::remove_dir(root)
    }

    #[test]
    fn desktop_grid_uses_both_dimensions_and_stays_in_cache() {
        let desktop = Grid::new(1792., 814.);
        assert!(desktop.columns > 3 && desktop.capacity > 6);
        assert!(Grid::new(1792., 320.).capacity < desktop.capacity);
        assert_eq!(Grid::new(10., 10.).capacity, 1);
        assert!(Grid::new(8000., 4000.).capacity <= 96);
    }

    #[test]
    fn cross_page_save_reloads_and_failed_write_keeps_order() {
        fn save(app: &mut Launcher, idx: usize, gap: usize) {
            let (tx, rx) = mpsc::channel();
            let drag = reorder::Drag {
                index: idx,
                path: app.entries[idx].path.clone(),
                capacity: app.page_size,
            };
            app.change(
                Change::Move(drag, gap),
                cpui::Waker::new(move || {
                    let _ = tx.send(());
                }),
            );
            rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
            app.finish_save();
        }
        let root = std::env::temp_dir().join(format!(
            "wlr-reorder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir(&root).unwrap();
        let file = root.join("apps.v1");
        let mut app = Launcher {
            storage: Some(file.clone()),
            page_size: 3,
            entries: (0..7)
                .map(|i| Entry::new(root.join(format!("{i}.exe")), &[]))
                .collect(),
            ..Default::default()
        };
        save(&mut app, 0, 4);
        assert_eq!(app.page, 1);
        assert_eq!(app.entries[3].label, "0");
        let saved = library::load(&file).unwrap().unwrap();
        assert_eq!(saved[3], root.join("0.exe"));
        app.storage = Some(root.clone());
        save(&mut app, 3, 0);
        assert!(app.error.is_some());
        assert_eq!(app.entries[3].label, "0");
        assert_eq!(app.page, 1);
        assert_eq!(library::load(&file).unwrap().unwrap(), saved);
        std::fs::remove_file(file).unwrap();
        std::fs::remove_dir(root).unwrap();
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
