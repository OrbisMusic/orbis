use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

pub(super) const ENTER_SECS: f32 = 0.35;
pub(super) const EXIT_SECS: f32 = 0.34;
pub(super) const ICON_DELAY_SECS: f32 = 0.09;
pub(super) const ICON_POP_SECS: f32 = 0.28;
/// More live toasts than this collapse into a stack until the toaster is hovered.
pub(super) const STACK_AFTER: usize = 3;
/// Bell swing after a new notification lands.
pub(super) const RING_SECS: f32 = 1.1;
/// Notification center keeps the newest entries only.
const INBOX_CAP: usize = 60;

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

/// A settled toast kept for the notification center (newest first).
pub struct InboxEntry {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    pub at: Instant,
    pub unread: bool,
    /// Identical back-to-back messages fold into one entry ("×3").
    pub count: u32,
}

pub struct ToastQueue {
    pub items: Vec<ToastItem>,
    pub inbox: Vec<InboxEntry>,
    next_id: u64,
    /// Pointer is over the toaster: stack is expanded and timers pause.
    pub expanded: bool,
    last_step: Instant,
}

impl Default for ToastQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl ToastQueue {
    pub fn new() -> Self {
        Self { items: Vec::new(), inbox: Vec::new(), next_id: 1, expanded: false, last_step: Instant::now() }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// `true` while any toast has an active timer or exit animation (persistent Update/Loading toasts idle at 0Hz).
    pub fn animating(&self) -> bool {
        self.items.iter().any(|t| t.duration.is_some() || t.dismissed_at.is_some())
    }

    pub fn live_count(&self) -> usize {
        self.items.iter().filter(|t| t.dismissed_at.is_none()).count()
    }

    pub fn unread_count(&self) -> usize {
        self.inbox.iter().filter(|e| e.unread).count()
    }

    pub fn mark_all_read(&mut self) {
        self.inbox.iter_mut().for_each(|e| e.unread = false);
    }

    pub fn remove_entry(&mut self, id: u64) {
        self.inbox.retain(|e| e.id != id);
    }

    pub fn clear_inbox(&mut self) {
        self.inbox.clear();
    }

    /// Seconds since the newest unread entry arrived while the bell is still swinging.
    pub fn ring_secs(&self, now: Instant) -> Option<f32> {
        let e = self.inbox.first().filter(|e| e.unread)?;
        Some(now.saturating_duration_since(e.at).as_secs_f32()).filter(|s| *s < RING_SECS)
    }

    /// Loading is not news yet (it lands once resolved); Blank toasts only acknowledge what the
    /// user just did, so they never ring the bell. One toast id keeps one entry.
    fn log(&mut self, id: u64, kind: ToastKind, msg: &str, now: Instant) {
        if matches!(kind, ToastKind::Loading | ToastKind::Blank) {
            return;
        }
        let mut count = 1;
        if let Some(top) = self.inbox.first()
            && top.id != id
            && top.kind == kind
            && top.message == msg
        {
            count = top.count + 1;
            self.inbox.remove(0);
        }
        self.inbox.retain(|e| e.id != id && !(kind == ToastKind::Update && e.kind == ToastKind::Update));
        self.inbox.insert(0, InboxEntry { id, kind, message: msg.to_string(), at: now, unread: true, count });
        self.inbox.truncate(INBOX_CAP);
    }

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
        let message: String = msg.into();
        self.log(id, kind, &message, now);
        self.items.insert(
            0,
            ToastItem {
                id,
                kind,
                message,
                created_at: now,
                icon_at: now,
                duration: kind.default_duration(),
                elapsed_live: Duration::ZERO,
                dismissed_at: None,
                closable,
            },
        );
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
        if self.items.iter().any(|t| t.id == id) {
            let message: String = msg.into();
            self.log(id, kind, &message, now);
            let Some(item) = self.items.iter_mut().find(|t| t.id == id) else { return };
            item.kind = kind;
            item.message = message;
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
    }

    pub fn tick(&mut self, now: Instant) -> bool {
        let dt = now.saturating_duration_since(self.last_step);
        self.last_step = now;
        let mut changed = false;
        if !self.expanded {
            for item in &mut self.items {
                if item.dismissed_at.is_none()
                    && let Some(dur) = item.duration
                {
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
        self.items.retain(|t| t.dismissed_at.is_none_or(|d| now.saturating_duration_since(d).as_secs_f32() < EXIT_SECS));
        if self.items.is_empty() {
            self.expanded = false;
        }
        if self.items.len() != before {
            changed = true;
        }
        changed
    }

    pub fn step(&mut self, now: Instant) -> bool {
        self.tick(now);
        self.ring_secs(now).is_some()
            || self.items.iter().any(|t| {
                t.dismissed_at.is_some()
                    || t.kind == ToastKind::Loading
                    || now.saturating_duration_since(t.created_at).as_secs_f32() < ENTER_SECS
                    || (matches!(t.kind, ToastKind::Success | ToastKind::Error)
                        && now.saturating_duration_since(t.icon_at).as_secs_f32() < ICON_DELAY_SECS + ICON_POP_SECS + 0.05)
            })
    }
}
