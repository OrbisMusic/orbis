//! The UI side of the `orbis-shell` thread: requests go out without waiting, trees and actions come back.

use super::{ShellHostState, WindowListener};
use crate::frame_loop::tree_motion;
use crate::shell_tree::{each_child, node_id};
use orbis_shell::{ModActionRequest, OrbisHostSnapshot, ShellReply, ShellRequest, UiNodeSpec};
use std::sync::Arc;

impl ShellHostState {
    /// Queues `req` for the shell thread (no-op before the first mod mounts); never waits.
    pub(crate) fn send(&self, req: ShellRequest) {
        if let Some(rt) = &self.runtime {
            rt.send(req);
        }
    }

    /// Hands `snap` to the mods when its revision changed since the last one sent; they re-render on their thread.
    pub(crate) fn send_snapshot(&mut self, snap: &OrbisHostSnapshot) {
        if self.runtime.is_some() && self.sent_rev != Some(snap.revision) {
            self.sent_rev = Some(snap.revision);
            self.send(ShellRequest::Snapshot(Arc::new(snap.clone())));
        }
    }

    /// Takes the trees and actions the shell thread sent since the last call; `true` when a tree changed.
    pub(crate) fn apply_replies(&mut self) -> (bool, Vec<ModActionRequest>) {
        let (mut changed, mut actions) = (false, Vec::new());
        let now = self.elapsed_ms();
        let Some(rt) = &self.runtime else {
            return (changed, actions);
        };
        for reply in rt.drain() {
            match reply {
                // A tree sent before an unmount landed is dropped.
                ShellReply::Tree { mount_key, tree, error } if self.mounts.iter().any(|m| m.mount_key == mount_key) => {
                    match error {
                        Some(e) => self.errors.insert(mount_key.clone(), e),
                        None => self.errors.remove(&mount_key),
                    };
                    self.motion.entry(mount_key.clone()).or_default().follow(&mount_key, &tree, &self.workspace.theme.colors, now);
                    // Handlers are numbered anew in every tree; a drag ends with the element it began on.
                    if let Some(mut cap) = self.capture.take_if(|c| c.key == mount_key) {
                        self.capture = drag_handler(&tree, &mount_key, &mut String::from("0"), &cap.place).map(|handler| {
                            cap.handler = handler;
                            cap
                        });
                    }
                    self.trees.insert(mount_key, tree);
                    changed = true;
                }
                ShellReply::Restarted(key) => {
                    self.drawn.forget(&key);
                    changed = true;
                }
                ShellReply::Tree { .. } => {}
                ShellReply::Actions(a) => actions.extend(a),
            }
        }
        if changed {
            self.refresh_tree_facts();
        }
        (changed, actions)
    }

    /// Recomputes the window listeners and motion flags of the mounted trees.
    pub(crate) fn refresh_tree_facts(&mut self) {
        self.listeners.clear();
        self.lively.clear();
        (self.tree_anims, self.tree_meters) = (false, false);
        for m in &self.mounts {
            let Some(tree) = self.trees.get(&m.mount_key) else {
                continue;
            };
            let (anims, meters) = tree_motion(tree);
            self.tree_anims |= anims;
            self.tree_meters |= meters;
            if anims || meters {
                self.lively.insert(m.mount_key.clone());
            }
            collect_listeners(&m.mount_key, tree, &mut self.listeners);
        }
    }
}

/// The `on_drag` handler of the element `place` in `node`, which is at `path`.
fn drag_handler(node: &UiNodeSpec, key: &str, path: &mut String, place: &str) -> Option<u32> {
    if node.events.drag.is_some() && node_id(key, node, path) == place {
        return node.events.drag;
    }
    let mut found = None;
    each_child(node, path, |child, path| found = found.or_else(|| drag_handler(child, key, path, place)));
    found
}

fn collect_listeners(key: &str, node: &UiNodeSpec, out: &mut Vec<WindowListener>) {
    let ev = &node.events;
    for (name, id) in
        [("window_mouse_move", ev.window_mouse_move), ("window_mouse_up", ev.window_mouse_up), ("size_change", ev.size_change), ("key_down", ev.key_down)]
    {
        if let Some(id) = id {
            out.push((key.to_string(), name, id));
        }
    }
    node.children.iter().for_each(|c| collect_listeners(key, c, out));
}
