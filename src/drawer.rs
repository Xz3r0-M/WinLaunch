//! Edge activation and panel travel are independent of both layout and drag ownership.
use std::time::{Duration, Instant};
const DWELL: Duration = Duration::from_millis(130);
const TRAVEL: Duration = Duration::from_millis(145);
#[derive(Default)]
pub struct Drawer {
    edge_since: Option<Instant>,
    blocked: bool,
    entered: bool,
    motion: Option<(Instant, bool)>,
    visible: bool,
}
impl Drawer {
    // Never require a sample on the boundary itself. Once inside, *any*
    // subsequent sample outside (including a missing pointer) ends the visit.
    pub fn leave(&mut self, inside: bool, carrying: bool) -> bool {
        self.entered |= inside || carrying;
        self.entered && !inside
    }
    pub fn reset(&mut self) {
        self.entered = false;
        self.edge_since = None;
        self.blocked = true;
    }
    fn edge(&mut self, now: Instant, in_strip: bool, allowed: bool) -> bool {
        if !in_strip {
            self.blocked = false;
            self.edge_since = None;
            return false;
        }
        if !allowed || self.blocked {
            self.blocked = true;
            self.edge_since = None;
            return false;
        }
        let since = *self.edge_since.get_or_insert(now);
        if now.duration_since(since) < DWELL {
            return false;
        }
        self.reset();
        self.entered = true;
        true
    }
    pub fn trigger(&mut self, ui: &mut cpui::Ui<'_>, allowed: bool) -> bool {
        let (w, h) = ui.window_size();
        let now = Instant::now();
        let strip = ui
            .pointer()
            .is_some_and(|(x, y)| x >= 0. && x < w && y >= h - 6. && y <= h);
        let show = self.edge(
            now,
            strip,
            allowed && !ui.input().down && !ui.input().released && !ui.is_dragging(),
        );
        if let Some(since) = self.edge_since {
            ui.request_repaint_after(DWELL.saturating_sub(now.duration_since(since)));
        }
        show
    }
    pub fn fraction(&mut self, ui: &mut cpui::Ui<'_>, open: bool) -> f32 {
        let now = Instant::now();
        if open != self.visible {
            self.visible = open;
            let reverse = self.motion.map_or(Duration::ZERO, |(start, _)| {
                TRAVEL.saturating_sub(now.duration_since(start))
            });
            self.motion = Some((now - reverse, open));
            if !open {
                self.reset();
            }
        }
        if let Some((start, opening)) = self.motion {
            let t = now.duration_since(start).as_secs_f32() / TRAVEL.as_secs_f32();
            if t < 1. {
                ui.request_repaint_after(Duration::from_millis(12));
                let smooth = t * t * (3. - 2. * t);
                return if opening { smooth } else { 1. - smooth };
            }
            self.motion = None;
        }
        if open { 1. } else { 0. }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fast_exit_and_button_approach() {
        let mut d = Drawer::default();
        assert!(!d.leave(false, false));
        assert!(!d.leave(true, false));
        assert!(d.leave(false, false));
        d.reset();
        assert!(d.leave(false, true));
    }
    #[test]
    fn bottom_does_not_reopen_while_carrying() {
        let mut d = Drawer::default();
        let now = Instant::now();
        assert!(!d.edge(now, true, true));
        assert!(d.edge(now + DWELL, true, true));
        d.reset();
        assert!(!d.edge(now, true, false));
        assert!(!d.edge(now + DWELL, true, true));
        assert!(!d.edge(now, false, true));
        assert!(!d.edge(now, true, true));
        assert!(d.edge(now + DWELL, true, true));
    }
}
