#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod hotkey;
mod icons;
mod launch;
mod library;
mod picker;
mod search;
use std::path::PathBuf;

fn short_name(label: &str) -> String {
    if label.chars().count() > 13 {
        label.chars().take(12).chain(['…']).collect()
    } else {
        label.to_owned()
    }
}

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

const PER_PAGE: usize = 6;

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
    Remove(usize),
}

#[derive(Default)]
struct Launcher {
    icons: icons::Icons,
    hotkey: Option<Hotkey>,
    initialized: bool,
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
                    self.page = (paths.len() - 1) / PER_PAGE;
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
                    .min(self.entries.len().saturating_sub(1) / PER_PAGE);
                if self.entries.is_empty() {
                    self.editing = false;
                }
            }
            Err(err) => self.error = Some(err.to_string()),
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
        if !self.initialized {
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
        self.icons.finish();
        let result = self.completed();
        if result == Some(true) {
            self.search.clear();
            self.focus_search = true;
        }
        if reveal || result == Some(false) {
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
        let locked = busy || self.storage.is_none();
        let mut dismiss = ui.take_key(Key::Escape);
        if dismiss && !self.search.text.is_empty() {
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
        let dropped = ui.dropped_files();
        if !locked && !dropped.is_empty() {
            if dropped.len() == 1 {
                action = Some(Change::Add(dropped[0].clone()));
            } else {
                self.error = Some("请一次拖入一个 .exe 文件".into());
            }
        }
        ui.column().w_fill().p(22).gap(12).children(|ui| {
            ui.row().w_fill().gap(6).children(|ui| {
                ui.heading(if self.editing {
                    "整理应用"
                } else {
                    "快速启动"
                });
                ui.spacer();
                if ui
                    .button("添加")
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
                    .disabled(locked || self.entries.is_empty() || self.search.active())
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
                let searching = self.search.active() && !busy;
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
                    if self.focus_search {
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
                if submit && !busy {
                    launch = self.search.selected().map(|i| self.entries[i].path.clone());
                }
            } else {
                ui.text("点击要移除的入口，不会删除原文件。").muted();
            }
            let total = self.search.count(self.entries.len());
            let pages = total.div_ceil(PER_PAGE).max(1);
            let page = self.search.page(self.page);
            let mut indices = [0; PER_PAGE];
            let visible = self
                .search
                .visible(self.page, self.entries.len(), &mut indices);
            if !self.editing {
                self.icons.request(
                    visible.iter().map(|&i| self.entries[i].path.as_path()),
                    ui.waker(),
                );
            }
            ui.column().w_fill().gap(10).children(|ui| {
                if visible.is_empty() {
                    if self.search.active() {
                        ui.text("没有匹配的应用，请换个名称或清空搜索。").muted();
                    } else {
                        ui.text("点击“添加”，或拖入一个 .exe 文件。").muted();
                    }
                }
                for pair in visible.chunks(2) {
                    ui.row().w_fill().gap(10).children(|ui| {
                        for &index in pair {
                            let entry = &self.entries[index];
                            ui.key(&entry.path, |ui| {
                                let short = short_name(&entry.label);
                                let button = ui.button(&short).large().w_fill().disabled(busy);
                                let button = if self.search.selected() == Some(index) {
                                    button.primary()
                                } else {
                                    button
                                };
                                let button = if self.editing {
                                    button.icon(IconName::Trash).danger()
                                } else if let Some(image) = self.icons.get(&entry.path) {
                                    button.icon(image)
                                } else {
                                    button.icon(entry.icon)
                                };
                                if button.tooltip(entry.path.display().to_string()).clicked() {
                                    if self.editing {
                                        action = Some(Change::Remove(index));
                                    } else {
                                        launch = Some(entry.path.clone());
                                    }
                                }
                            });
                        }
                    });
                }
            });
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
                        self.search.set_page(&mut self.page, page.saturating_sub(1));
                        self.focus_search = true;
                    }
                    ui.text(format_args!("{} / {}", page + 1, pages));
                    if ui
                        .button("下一页")
                        .small()
                        .disabled(page + 1 >= pages || busy)
                        .clicked()
                    {
                        self.search
                            .set_page(&mut self.page, (page + 1).min(pages - 1));
                        self.focus_search = true;
                    }
                }
            });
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
            if let Some(error) = &self.error {
                let color = ui.theme().danger;
                ui.text(error).text_color(color);
            }
        });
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
        .size(530, 430)
        .centered()
        .resizable(false);
    cpui::run(options, Launcher::load())
}

#[cfg(test)]
mod tests {
    use super::*;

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
            entries: (0..PER_PAGE)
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
            storage: Some(storage.clone()),
            entries: saved
                .into_iter()
                .map(|path| Entry::new(path, &[]))
                .collect(),
            ..Default::default()
        };
        assert_eq!(restored.entries[PER_PAGE].label, "测试 app");
        apply(&mut restored, Change::Add(fixture.clone()));
        assert!(restored.error.is_some());
        assert_eq!(restored.entries.len(), PER_PAGE + 1);
        restored.page = 1;
        apply(&mut restored, Change::Remove(PER_PAGE));
        assert_eq!(restored.page, 0);
        assert_eq!(library::load(&storage).unwrap().unwrap().len(), PER_PAGE);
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
