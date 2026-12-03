//! Local listener profile stored in `orbis-db` (`user_profile` table).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_PROFILE_ID: &str = "default";
pub const AVATAR_PRESET_COUNT: u8 = 6;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case", tag = "kind", content = "value")]
pub enum AvatarKind {
    #[default]
    Initials,
    Preset(u8),
    CustomFile(PathBuf),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct UserProfile {
    pub id: String,
    pub display_name: String,
    pub avatar: AvatarKind,
    pub onboarding_completed: bool,
    pub updated_at_unix: u64,
}

impl Default for UserProfile {
    fn default() -> Self {
        Self { id: DEFAULT_PROFILE_ID.to_string(), display_name: String::new(), avatar: AvatarKind::Initials, onboarding_completed: false, updated_at_unix: 0 }
    }
}

impl UserProfile {
    /// First uppercase character of `display_name`, or `"O"` (Orbis) when empty.
    pub fn initial_char(&self) -> String {
        self.display_name.trim().chars().next().map(|c| c.to_uppercase().collect::<String>()).filter(|s| !s.is_empty()).unwrap_or_else(|| "O".to_string())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn initial_char_handles_empty_and_unicode() {
        let empty = UserProfile::default();
        assert_eq!(empty.initial_char(), "O");

        let named = UserProfile { display_name: "  hùng ".into(), ..Default::default() };
        assert_eq!(named.initial_char(), "H");
    }

    #[test]
    fn avatar_kind_roundtrips_json() {
        let p = UserProfile {
            id: DEFAULT_PROFILE_ID.into(),
            display_name: "Boss".into(),
            avatar: AvatarKind::Preset(3),
            onboarding_completed: true,
            updated_at_unix: 1_700_000_000,
        };
        let raw = serde_json::to_string(&p).unwrap();
        let back: UserProfile = serde_json::from_str(&raw).unwrap();
        assert_eq!(p, back);
    }
}
