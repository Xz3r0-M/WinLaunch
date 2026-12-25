//! Reordering is an insertion into a gap in the original, unfiltered list.
//! Snapshot the source at pickup. A resize, a concurrent edit or a stale payload
//! must not turn a drop into a move of another application.
use std::{
    io,
    path::{Path, PathBuf},
};

#[derive(Clone)]
pub struct Drag {
    pub index: usize,
    pub path: PathBuf,
    pub capacity: usize,
}
impl Drag {
    pub fn valid(&self, capacity: usize, path: Option<&Path>) -> bool {
        self.capacity == capacity && path == Some(self.path.as_path())
    }
}

/// Centered floating layers may be the topmost hit in CPUI. Keep the typed
/// payload for one release frame; use stable underlying logical rectangles for
/// both preview and drop. Cancellation and pointer exit invalidate the snapshot.
#[derive(Default)]
pub struct Tracking {
    held: Option<Drag>,
    released: bool,
}
impl Tracking {
    /// An in-window release outside a folder has no widget of its own.
    pub fn release_outside(&mut self) -> Option<Drag> {
        if self.released {
            self.held.take()
        } else {
            None
        }
    }

    pub fn frame(&mut self, ui: &cpui::Ui<'_>, enabled: bool) {
        if !enabled || ui.drag_outside_window() || ui.pointer().is_none() {
            *self = Self::default();
            return;
        }
        if let Some(source) = ui.drag_payload::<Drag>() {
            self.held = Some(source.clone());
            self.released = false;
        } else if ui.input().released && !self.released && !ui.is_dragging() {
            self.released = true;
        } else {
            *self = Self::default();
        }
    }
    pub fn target(&mut self, ui: &mut cpui::Ui<'_>, cell: &cpui::Response, pad: f32) -> Hit {
        let direct = {
            let mut target = ui.drop_target::<Drag>(cell);
            target.drop()
        };
        let Some(point) = ui.pointer() else {
            return Hit::default();
        };
        let relative = relative_point(cell.rect(), point, pad);
        if direct.is_some() {
            self.held = None;
            return Hit {
                relative,
                dropped: direct,
            };
        }
        if self.held.is_none() || relative.is_none() {
            return Hit::default();
        }
        let dropped = if self.released {
            self.held.take()
        } else {
            None
        };
        Hit { relative, dropped }
    }
}
#[derive(Default)]
pub struct Hit {
    relative: Option<(f32, f32)>,
    dropped: Option<Drag>,
}
impl Hit {
    pub fn hovered(&self) -> bool {
        self.relative.is_some()
    }
    pub fn pointer_relative(&self) -> Option<(f32, f32)> {
        self.relative
    }
    pub fn drop(&mut self) -> Option<Drag> {
        self.dropped.take()
    }
}
// Half-open ownership divides the gutter between neighbors, including rows.
fn relative_point(rect: cpui::Rect, (x, y): (f32, f32), pad: f32) -> Option<(f32, f32)> {
    if rect.w <= 0.
        || rect.h <= 0.
        || x < rect.x - pad
        || x >= rect.x + rect.w + pad
        || y < rect.y - pad
        || y >= rect.y + rect.h + pad
    {
        return None;
    }
    Some((
        ((x - rect.x) / rect.w).clamp(0., 1.),
        ((y - rect.y) / rect.h).clamp(0., 1.),
    ))
}

pub fn destination(source: usize, gap: usize, count: usize) -> Option<usize> {
    if source >= count || gap > count {
        return None;
    }
    let target = gap - usize::from(source < gap);
    (target != source).then_some(target)
}

pub fn apply(paths: &mut [PathBuf], drag: &Drag, gap: usize) -> io::Result<()> {
    let source = drag.index;
    if paths.get(source) != Some(&drag.path) {
        return Err(io::Error::other("应用列表已变化，请重试"));
    }
    let target =
        destination(source, gap, paths.len()).ok_or_else(|| io::Error::other("无效的移动位置"))?;
    if target < source {
        paths[target..=source].rotate_right(1);
    } else {
        paths[source..=target].rotate_left(1);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn drag(index: usize) -> Drag {
        Drag {
            index,
            path: format!("{index}.exe").into(),
            capacity: 3,
        }
    }
    #[test]
    fn adjacent_cells_own_one_continuous_insertion_gap() {
        let left = cpui::Rect {
            x: 10.,
            y: 20.,
            w: 140.,
            h: 100.,
        };
        let right = cpui::Rect { x: 162., ..left };
        for x in 146..169 {
            let point = (x as f32, 45.);
            let a = relative_point(left, point, 6.);
            let b = relative_point(right, point, 6.);
            assert_ne!(a.is_some(), b.is_some());
            assert!(a.is_some_and(|(u, _)| u > 0.7) || b.is_some_and(|(u, _)| u < 0.3));
        }
        assert!(relative_point(left, (45., 126.), 6.).is_none());
        assert!(relative_point(left, (45., 125.), 6.).is_some());
    }
    #[test]
    fn all_gaps_preserve_other_entries_in_order() {
        for n in 1..=20 {
            let initial: Vec<_> = (0..n).map(|i| drag(i).path).collect();
            for from in 0..n {
                for gap in 0..=n {
                    let mut actual = initial.clone();
                    let mut expected = initial.clone();
                    let moved = expected.remove(from);
                    expected.insert(if from < gap { gap - 1 } else { gap }, moved);
                    let res = apply(&mut actual, &drag(from), gap);
                    assert_eq!(res.is_ok(), initial != expected);
                    assert_eq!(actual, expected);
                }
            }
        }
    }
    #[test]
    fn page_edges_and_partial_tail() {
        assert_eq!(destination(0, 4, 7), Some(3));
        assert_eq!(destination(4, 2, 7), Some(2));
        assert_eq!(destination(5, 7, 7), Some(6));
        assert_eq!(destination(0, 0, 7), None);
        assert_eq!(destination(4, 5, 7), None);
    }
    #[test]
    fn reject_resize_or_stale_source_without_mutation() {
        let mut paths = vec![drag(0).path, drag(1).path];
        let expected = paths.clone();
        assert!(!drag(0).valid(4, Some(&paths[0])));
        let mut stale = drag(0);
        stale.path = drag(1).path;
        assert!(apply(&mut paths, &stale, 2).is_err());
        assert!(apply(&mut paths, &drag(0), 3).is_err());
        assert!(apply(&mut paths, &drag(9), 0).is_err());
        assert_eq!(paths, expected);
    }
}
