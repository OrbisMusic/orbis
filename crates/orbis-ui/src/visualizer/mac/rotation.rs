use super::*;

impl Rotation {
    /// New prefs from the UI: load the newly locked preset, unless it is the one already on screen.
    pub(super) fn on_prefs(&self, old: &Prefs, new: &Prefs, root: &Path) -> Option<Pick> {
        let lock = new.locked.as_ref().filter(|_| new.locked != old.locked)?;
        (self.current.as_ref() != Some(&root.join(lock))).then_some(Pick::Locked)
    }

    /// What the clock asks for when no key or pref did.
    pub(super) fn due(&self, prefs: &Prefs, time_up: bool, have_list: bool) -> Option<Pick> {
        if prefs.locked.is_some() {
            (self.current.is_none() && prefs.locked != self.lock_tried).then_some(Pick::Locked)
        } else {
            (time_up && have_list).then_some(Pick::Next)
        }
    }

    pub(super) fn path(&mut self, pick: Pick, prefs: &Prefs, root: &Path, list: &[PathBuf]) -> Option<PathBuf> {
        match pick {
            Pick::Locked => {
                self.lock_tried.clone_from(&prefs.locked);
                prefs.locked.as_ref().map(|r| root.join(r))
            }
            Pick::Prev => self.back.last().cloned(),
            Pick::Next => self.fwd.last().cloned().or_else(|| {
                // Favourites from a removed group are skipped; none left means the whole list.
                let favs: Vec<PathBuf> =
                    if prefs.favorites_only { prefs.favorites.iter().map(|r| root.join(r)).filter(|p| list.contains(p)).collect() } else { Vec::new() };
                let pool: &[PathBuf] = if favs.is_empty() { list } else { &favs };
                if pool.is_empty() {
                    return None;
                }
                self.rng ^= self.rng << 13;
                self.rng ^= self.rng >> 7;
                self.rng ^= self.rng << 17;
                let mut i = (self.rng % pool.len() as u64) as usize;
                if pool.len() > 1 && self.current.as_ref() == Some(&pool[i]) {
                    i = (i + 1) % pool.len();
                }
                Some(pool[i].clone())
            }),
        }
    }

    /// `path` is on screen now: move the history the way the pick went.
    pub(super) fn landed(&mut self, pick: Pick, path: PathBuf) {
        match pick {
            Pick::Prev => {
                self.back.pop();
                self.fwd.extend(self.current.take());
            }
            Pick::Next if self.fwd.last() == Some(&path) => {
                self.fwd.pop();
                self.back.extend(self.current.take());
            }
            _ => {
                self.back.extend(self.current.take());
                if self.back.len() > 64 {
                    self.back.remove(0);
                }
            }
        }
        self.current = Some(path);
    }
}
