use orbis_types::{AvatarKind, UserProfile};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WizardStep {
    #[default]
    Welcome = 0,
    Profile = 1,
    Audio = 2,
    Library = 3,
    Ready = 4,
}

impl WizardStep {
    pub const ALL: [Self; 5] = [Self::Welcome, Self::Profile, Self::Audio, Self::Library, Self::Ready];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn next(self) -> Option<Self> {
        match self {
            Self::Welcome => Some(Self::Profile),
            Self::Profile => Some(Self::Audio),
            Self::Audio => Some(Self::Library),
            Self::Library => Some(Self::Ready),
            Self::Ready => None,
        }
    }

    pub fn prev(self) -> Option<Self> {
        match self {
            Self::Welcome => None,
            Self::Profile => Some(Self::Welcome),
            Self::Audio => Some(Self::Profile),
            Self::Library => Some(Self::Audio),
            Self::Ready => Some(Self::Library),
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Welcome => "wizard.step.welcome",
            Self::Profile => "wizard.step.profile",
            Self::Audio => "wizard.step.audio",
            Self::Library => "wizard.step.library",
            Self::Ready => "wizard.step.ready",
        }
    }
}

#[derive(Debug, Clone)]
pub struct WizardState {
    pub active: bool,
    pub reopened: bool,
    pub step: WizardStep,
    pub name_buf: String,
    pub name_focused: bool,
    pub avatar: AvatarKind,
    pub anim_t: f32,
    pub last_interaction: Instant,
    pub last_tick: Instant,
}

impl Default for WizardState {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            active: false,
            reopened: false,
            step: WizardStep::Welcome,
            name_buf: String::new(),
            name_focused: false,
            avatar: AvatarKind::Initials,
            anim_t: 0.0,
            last_interaction: now,
            last_tick: now,
        }
    }
}

impl WizardState {
    pub fn from_profile(profile: &UserProfile, active: bool) -> Self {
        let now = Instant::now();
        Self {
            active,
            reopened: false,
            step: WizardStep::Welcome,
            name_buf: profile.display_name.clone(),
            name_focused: false,
            avatar: profile.avatar.clone(),
            anim_t: 0.0,
            last_interaction: now,
            last_tick: now,
        }
    }

    pub fn touch(&mut self) {
        self.last_interaction = Instant::now();
    }

    pub fn is_animating(&self, now: Instant, scanning: bool) -> bool {
        self.active && (scanning || now.duration_since(self.last_interaction) < Duration::from_secs(4))
    }

    pub fn step_phase(&mut self, now: Instant, scanning: bool) -> bool {
        if !self.is_animating(now, scanning) {
            self.last_tick = now;
            return false;
        }
        let dt = now.saturating_duration_since(self.last_tick).as_secs_f32().clamp(0.0, 0.05);
        self.last_tick = now;
        self.anim_t = (self.anim_t + dt) % 3600.0;
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn step_navigation_walks_all_five_steps() {
        let mut s = WizardStep::Welcome;
        for expected in [WizardStep::Profile, WizardStep::Audio, WizardStep::Library, WizardStep::Ready] {
            s = s.next().unwrap();
            assert_eq!(s, expected);
        }
        assert!(s.next().is_none());
        for expected in [WizardStep::Library, WizardStep::Audio, WizardStep::Profile, WizardStep::Welcome] {
            s = s.prev().unwrap();
            assert_eq!(s, expected);
        }
        assert!(s.prev().is_none());
    }
}
