use std::time::{Duration, Instant};

pub(super) const ENTER_SECS: f32 = 0.35;
pub(super) const EXIT_SECS: f32 = 0.34;
pub(super) const ICON_DELAY_SECS: f32 = 0.09;
pub(super) const ICON_POP_SECS: f32 = 0.28;
const MAX_VISIBLE: usize = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Blank,
    Success,
    Error,
    Loading,
    Update,
}

impl ToastKind {
    fn default_duration(self) -> Option<Duration> {
        match self {
            Self::Success => Some(Duration::from_millis(2400)),
            Self::Blank => Some(Duration::from_millis(3000)),
            Self::Error => Some(Duration::from_millis(4000)),
            Self::Loading | Self::Update => None,
        }
    }
}

pub struct ToastItem {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub created_at: Instant,
    pub icon_at: Instant,
    pub duration: Option<Duration>,
    pub elapsed_live: Duration,
    pub dismissed_at: Option<Instant>,
    pub closable: bool,
}

pub struct ToastQueue {
    pub items: Vec<ToastItem>,
    next_id: u64,
    hovered_id: Option<u64>,
    last_step: Instant,
}

impl Default for ToastQueue {
    fn default() -> Self { Self::new() }
}

impl ToastQueue {
    pub fn new() -> Self {
        Self { items: Vec::new(), next_id: 1, hovered_id: None, last_step: Instant::now() }
    }

    pub fn is_empty(&self) -> bool { self.items.is_empty() }

    pub fn push(&mut self, kind: ToastKind, msg: impl Into<String>) -> u64 {
        self.push_at(kind, msg, Instant::now())
    }

    pub fn push_at(&mut self, kind: ToastKind, msg: impl Into<String>, now: Instant) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        if self.items.is_empty() {
            self.last_step = now;
        }
        let closable = kind == ToastKind::Update;
        self.items.insert(0, ToastItem {
            id,
            kind,
            message: msg.into(),
            created_at: now,
            icon_at: now,
            duration: kind.default_duration(),
            elapsed_live: Duration::ZERO,
            dismissed_at: None,
            closable,
        });
        let mut live = 0;
        for item in &mut self.items {
            if item.dismissed_at.is_none() && !item.closable {
                live += 1;
                if live > MAX_VISIBLE {
                    item.dismissed_at = Some(now);
                }
            }
        }
        id
    }

    pub fn push_update(&mut self, msg: impl Into<String>) -> u64 {
        self.items.retain(|t| t.kind != ToastKind::Update);
        self.push_at(ToastKind::Update, msg, Instant::now())
    }

    pub fn resolve(&mut self, id: u64, kind: ToastKind, msg: impl Into<String>) {
        self.resolve_at(id, kind, msg, Instant::now());
    }

    pub fn resolve_at(&mut self, id: u64, kind: ToastKind, msg: impl Into<String>, now: Instant) {
        if let Some(item) = self.items.iter_mut().find(|t| t.id == id) {
            item.kind = kind;
            item.message = msg.into();
            item.icon_at = now;
            item.duration = kind.default_duration();
            item.elapsed_live = Duration::ZERO;
            item.dismissed_at = None;
        } else {
            self.push_at(kind, msg, now);
        }
    }

    pub fn dismiss(&mut self, id: u64) {
        self.dismiss_at(id, Instant::now());
    }

    pub fn dismiss_at(&mut self, id: u64, now: Instant) {
        if let Some(item) = self.items.iter_mut().find(|t| t.id == id && t.dismissed_at.is_none()) {
            item.dismissed_at = Some(now);
        }
        if self.hovered_id == Some(id) {
            self.hovered_id = None;
        }
    }

    pub fn set_hovered(&mut self, id: u64, hovered: bool) {
        if hovered {
            self.hovered_id = Some(id);
        } else if self.hovered_id == Some(id) {
            self.hovered_id = None;
        }
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last_step);
        self.last_step = now;
        let mut changed = false;
        if self.hovered_id.is_none() {
            for item in &mut self.items {
                if item.dismissed_at.is_none() && let Some(dur) = item.duration {
                    let step = dt.min(now.saturating_duration_since(item.created_at));
                    item.elapsed_live += step;
                    if item.elapsed_live >= dur {
                        item.dismissed_at = Some(now);
                        changed = true;
                    }
                }
            }
        }
        let before = self.items.len();
        self.items.retain(|t| {
            t.dismissed_at.is_none_or(|d| now.saturating_duration_since(d).as_secs_f32() < EXIT_SECS)
        });
        if self.items.len() != before {
            changed = true;
            if let Some(hid) = self.hovered_id && !self.items.iter().any(|t| t.id == hid) {
                self.hovered_id = None;
            }
        }
        changed
    }

    pub fn step(&mut self, now: Instant) -> bool {
        self.tick(now);
        self.items.iter().any(|t| {
            t.dismissed_at.is_some()
                || t.kind == ToastKind::Loading
                || now.saturating_duration_since(t.created_at).as_secs_f32() < ENTER_SECS
                || (matches!(t.kind, ToastKind::Success | ToastKind::Error)
                    && now.saturating_duration_since(t.icon_at).as_secs_f32()
                        < ICON_DELAY_SECS + ICON_POP_SECS + 0.05)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queue_lifecycle_pause_cap_and_in_place_resolve() {
        let t0 = Instant::now();
        let mut q = ToastQueue::new();
        let id = q.push_at(ToastKind::Loading, "Scanning...", t0);
        assert!(q.step(t0 + Duration::from_secs(10)));
        assert_eq!(q.items.len(), 1);

        q.resolve_at(id, ToastKind::Success, "Imported 12 tracks", t0 + Duration::from_secs(10));
        assert_eq!(q.items[0].kind, ToastKind::Success);

        q.set_hovered(id, true);
        assert!(!q.tick(t0 + Duration::from_secs(15)));
        assert!(q.items[0].dismissed_at.is_none());

        q.set_hovered(id, false);
        assert!(q.tick(t0 + Duration::from_secs(18)));
        assert!(q.items[0].dismissed_at.is_some());
        assert!(q.tick(t0 + Duration::from_secs(19)));
        assert!(q.is_empty());

        for i in 0..6 {
            q.push_at(ToastKind::Blank, format!("msg {i}"), t0 + Duration::from_secs(20));
        }
        assert_eq!(q.items.iter().filter(|t| t.dismissed_at.is_none()).count(), MAX_VISIBLE);

        // Persistent update toast stays alive indefinitely even after transient toasts expire & exit.
        let upd_id = q.push_at(ToastKind::Update, "Update v0.2.0 available", t0 + Duration::from_secs(30));
        assert!(q.tick(t0 + Duration::from_secs(40))); // expires Blank toasts
        assert!(q.tick(t0 + Duration::from_secs(41))); // clears exit-finished Blank toasts
        assert!(!q.tick(t0 + Duration::from_secs(3600))); // update toast never auto-dismisses
        assert_eq!(q.items.len(), 1);
        assert!(q.items.iter().any(|t| t.id == upd_id && t.closable && t.dismissed_at.is_none()));
        q.dismiss_at(upd_id, t0 + Duration::from_secs(3601));
        assert!(q.items.iter().any(|t| t.id == upd_id && t.dismissed_at.is_some()));
    }
}
