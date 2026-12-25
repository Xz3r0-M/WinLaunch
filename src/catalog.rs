//! Non-modal Start Menu shelf. Selection is keyed by link, never by filtered row.
use crate::{Entry, discovery::Shortcut, icons::Icons, tile_caption};
use cpui::{IconName, Ui};
use std::{collections::HashSet, path::PathBuf};

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Available,
    Added,
}
#[derive(Default)]
pub struct Catalog {
    pub open: bool,
    pub loaded: bool,
    pub focus: bool,
    pub icons: Icons,
    items: Vec<Shortcut>,
    folded: Vec<String>,
    added: HashSet<PathBuf>,
    selected: HashSet<PathBuf>,
    query: String,
    applied: String,
    filter: Filter,
    dirty: bool,
    visible: Vec<usize>,
}
#[derive(Default)]
pub struct Action {
    pub refresh: bool,
    pub close: bool,
    pub add: Vec<PathBuf>,
}

impl Catalog {
    pub fn replace(&mut self, items: Vec<Shortcut>, entries: &[Entry]) {
        self.folded = items.iter().map(|s| s.name.to_lowercase()).collect();
        self.items = items;
        self.loaded = true;
        self.icons = Icons::default();
        self.sync(entries);
    }
    pub fn sync(&mut self, entries: &[Entry]) {
        self.added = entries.iter().map(|e| e.path.clone()).collect();
        self.selected
            .retain(|p| !self.added.contains(p) && self.items.iter().any(|s| s.path == *p));
        self.dirty = true;
    }
    pub fn close(&mut self) {
        self.open = false;
        self.focus = false;
        self.selected.clear();
    }
    pub fn escape(&mut self) {
        if !self.selected.is_empty() {
            self.selected.clear();
        } else if !self.query.is_empty() {
            self.query.clear();
            self.focus = true;
        } else {
            self.close();
        }
    }
    fn filter_items(&mut self) -> bool {
        if !self.dirty && self.query == self.applied {
            return false;
        }
        self.dirty = false;
        self.applied.clone_from(&self.query);
        let needle = self.query.trim().to_lowercase();
        self.visible.clear();
        self.visible
            .extend(self.items.iter().enumerate().filter_map(|(i, item)| {
                let added = self.added.contains(&item.path);
                (self.folded[i].contains(&needle)
                    && match self.filter {
                        Filter::All => true,
                        Filter::Added => added,
                        Filter::Available => !added,
                    })
                .then_some(i)
            }));
        true
    }
    fn chosen(&self) -> Vec<PathBuf> {
        self.items
            .iter()
            .filter(|s| self.selected.contains(&s.path))
            .map(|s| s.path.clone())
            .collect()
    }
    pub fn show(&mut self, ui: &mut Ui<'_>, height: f32, scanning: bool, locked: bool) -> Action {
        let mut out = Action::default();
        let (width, _) = ui.window_size();
        let cols = ((width - 60.) / 160.).floor().clamp(1., 10.) as usize;
        let mut submit = false;
        ui.column()
            .w_fill()
            .h(height)
            .bg_muted()
            .px(20)
            .py(10)
            .gap(8)
            .children(|ui| {
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    ui.heading("应用库");
                    let input = ui
                        .text_input(&mut self.query)
                        .placeholder("搜索开始菜单应用")
                        .w_fill()
                        .icon(IconName::Search)
                        .response();
                    if std::mem::take(&mut self.focus) {
                        ui.focus(&input);
                    }
                    submit = input.submitted();
                    for (label, kind) in [
                        ("全部", Filter::All),
                        ("未添加", Filter::Available),
                        ("已添加", Filter::Added),
                    ] {
                        let b = ui.button(label).small();
                        let b = if self.filter == kind {
                            b.primary()
                        } else {
                            b.ghost()
                        };
                        if b.clicked() {
                            self.filter = kind;
                            self.dirty = true;
                        }
                    }
                    out.refresh = ui
                        .button("刷新")
                        .small()
                        .disabled(scanning || locked)
                        .clicked();
                    out.close = ui.button("关闭").small().ghost().clicked();
                });
                let reset = self.filter_items();
                let mut displayed = Vec::new();
                if self.visible.is_empty() {
                    ui.column().fill().center().children(|ui| {
                        ui.text(if scanning {
                            "正在扫描开始菜单…"
                        } else if !self.loaded {
                            "无法读取应用库，请刷新重试"
                        } else {
                            "没有匹配的应用"
                        })
                        .muted();
                    });
                } else {
                    let list = ui
                        .list(self.visible.len().div_ceil(cols))
                        .row_height(80)
                        .fill()
                        .show(|ui, row| {
                            ui.grid_cols(cols as u32).w_fill().gap(8).children(|ui| {
                                for &idx in self.visible.iter().skip(row * cols).take(cols) {
                                    displayed.push(idx);
                                    let item = &self.items[idx];
                                    let added = self.added.contains(&item.path);
                                    let checked = self.selected.contains(&item.path);
                                    let t = ui.theme();
                                    let active = ui.key(&item.path, |ui| {
                                        let (button, card) = ui
                                            .column()
                                            .h(74)
                                            .w_fill()
                                            .center()
                                            .gap(3)
                                            .rounded_md()
                                            .bg_surface()
                                            .border(
                                                if checked { 2 } else { 1 },
                                                if checked { t.accent } else { t.border },
                                            )
                                            .hover(|s| s.border(1, t.accent))
                                            .disabled(locked || added)
                                            .children_with_response(|ui| {
                                                if let Some(bitmap) = self.icons.get(&item.path) {
                                                    ui.image(bitmap).size(32, 32);
                                                } else {
                                                    ui.icon(IconName::File).size(28);
                                                }
                                                let marker = if added {
                                                    "已添加 · "
                                                } else if checked {
                                                    "✓ "
                                                } else {
                                                    ""
                                                };
                                                ui.button(format_args!(
                                                    "{}{}",
                                                    marker,
                                                    tile_caption(&item.name)
                                                ))
                                                .aria_label(&item.name)
                                                .small()
                                                .ghost()
                                                .w_fill()
                                                .response()
                                            });
                                        ui.tooltip(
                                            &card,
                                            format_args!("{} · {}", item.name, item.path.display()),
                                        );
                                        if !locked && !added {
                                            let payload = || {
                                                if checked {
                                                    self.chosen()
                                                } else {
                                                    vec![item.path.clone()]
                                                }
                                            };
                                            if ui.drag_source(&card, payload)
                                                || ui.drag_source(&button, payload)
                                            {
                                                ui.drag_preview(|ui| {
                                                    ui.button(format_args!(
                                                        "添加 {} 项",
                                                        if checked {
                                                            self.selected.len()
                                                        } else {
                                                            1
                                                        }
                                                    ))
                                                    .primary();
                                                });
                                            }
                                        }
                                        card.clicked() || button.clicked()
                                    });
                                    if active && !added && !locked {
                                        if !self.selected.remove(&item.path) {
                                            self.selected.insert(item.path.clone());
                                        }
                                        ui.request_repaint();
                                    }
                                }
                            });
                        });
                    if reset {
                        ui.scroll_to_row(&list, 0);
                    }
                }
                self.icons.request(
                    displayed
                        .iter()
                        .take(90)
                        .map(|&i| self.items[i].path.as_path()),
                    ui.waker(),
                );
                ui.row().w_fill().items_center().gap(8).children(|ui| {
                    if scanning {
                        ui.text("正在扫描…").muted();
                    } else {
                        ui.text(format_args!(
                            "{} 项 · 已选 {} 项",
                            self.visible.len(),
                            self.selected.len()
                        ))
                        .muted();
                    }
                    if width > 900. {
                        ui.text("选择后添加，或拖到上方网格").muted();
                    }
                    ui.spacer();
                    if ui
                        .button("全选当前结果")
                        .small()
                        .disabled(locked || self.visible.is_empty())
                        .clicked()
                    {
                        self.selected.extend(
                            self.visible
                                .iter()
                                .map(|&i| &self.items[i].path)
                                .filter(|p| !self.added.contains(*p))
                                .cloned(),
                        );
                        ui.request_repaint();
                    }
                    if ui
                        .button("取消选择")
                        .small()
                        .ghost()
                        .disabled(self.selected.is_empty() || locked)
                        .clicked()
                    {
                        self.selected.clear();
                        ui.request_repaint();
                    }
                    let enabled = !locked && !self.selected.is_empty();
                    if (ui
                        .button("添加到主面板")
                        .primary()
                        .disabled(!enabled)
                        .clicked()
                        || submit)
                        && enabled
                    {
                        out.add = self.chosen();
                    }
                });
            });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(name: &str) -> Shortcut {
        Shortcut {
            path: PathBuf::from(format!(r"C:\Menu\{name}.lnk")),
            name: name.into(),
            target: r"C:\tool.exe".into(),
            arguments: name.into(),
            working_directory: None,
            icon_path: None,
            icon_index: 0,
        }
    }
    #[test]
    fn selection_survives_filter_and_refresh_but_not_removal_or_import() {
        let mut c = Catalog::default();
        let a = item("工具A");
        let b = item("工具B");
        c.replace(vec![a.clone(), b.clone()], &[]);
        c.selected.extend([b.path.clone(), a.path.clone()]);
        c.query = "具a".into();
        c.filter_items();
        assert_eq!(c.visible, [0]);
        assert_eq!(c.chosen(), [a.path.clone(), b.path.clone()]);
        c.replace(vec![b.clone()], &[]);
        assert_eq!(c.chosen().as_slice(), std::slice::from_ref(&b.path));
        c.sync(&[Entry::new(b.path, &[])]);
        assert!(c.chosen().is_empty());
        c.query.clear();
        c.filter = Filter::Available;
        c.filter_items();
        assert!(c.visible.is_empty());
    }
}
