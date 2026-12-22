//! The pictures a mod draws: files in its own folder, found and read here so that the UI thread never does.

use super::ModVmInstance;
use crate::canvas::{CanvasOp, visit_ops};
use crate::spec::{UiNodeKind, UiNodeSpec};
use crate::vm_bindings::push_capped;
use std::fs;
use std::path::Path;

/// Largest SVG, from a file or made by the mod.
const MAX_SVG_BYTES: usize = 256 * 1024;
/// Most drawings in one tree: each is a texture.
const MAX_DRAWINGS: usize = 256;
/// Most steps in all the canvases of one tree, and most text in their paths.
const MAX_CANVAS_OPS: usize = 4096;
const MAX_PATH_BYTES: usize = 64 * 1024;
/// Names remembered; past that they are all looked up again.
const MAX_ART: usize = 256;

impl ModVmInstance {
    /// Turns the picture names in `tree` into absolute paths and SVG files into drawings, and checks how much there
    /// is to draw.
    pub(super) fn find_art(&mut self, mut tree: UiNodeSpec) -> Result<UiNodeSpec, String> {
        let (mut drawings, mut ops, mut path_bytes) = (0, 0, 0);
        let mut stack = vec![&mut tree];
        while let Some(node) = stack.pop() {
            if let UiNodeKind::Image { path, fit } = &node.kind
                && !path.is_empty()
                && Path::new(path).is_relative()
            {
                let fit = fit.clone();
                let mut found = self.picture(path);
                if let UiNodeKind::Image { fit: slot, .. } = &mut found {
                    *slot = fit;
                }
                node.kind = found;
            }
            if let UiNodeKind::Drawing { svg } = &node.kind {
                drawings += 1;
                if svg.text().len() > MAX_SVG_BYTES || drawings > MAX_DRAWINGS {
                    return Err(format!("too much to draw: at most {MAX_DRAWINGS} drawings of {} KiB", MAX_SVG_BYTES / 1024));
                }
            }
            if let UiNodeKind::Canvas { ops: steps } = &node.kind {
                visit_ops(steps, &mut |op| {
                    ops += 1;
                    if let CanvasOp::Path { d, .. } = op {
                        path_bytes += d.len();
                    }
                });
                if ops > MAX_CANVAS_OPS || path_bytes > MAX_PATH_BYTES {
                    return Err(format!("too much on canvases: at most {MAX_CANVAS_OPS} shapes and {} KiB of paths", MAX_PATH_BYTES / 1024));
                }
            }
            stack.extend(&mut node.children);
        }
        Ok(tree)
    }

    fn picture(&mut self, name: &str) -> UiNodeKind {
        if let Some(known) = self.art.get(name) {
            return known.clone();
        }
        let kind = load(&self.mod_dir, name).unwrap_or_else(|e| {
            push_capped(&mut self.bridge.borrow_mut().check_warnings, format!("image {name:?}: {e}"));
            UiNodeKind::Div
        });
        if self.art.len() >= MAX_ART {
            self.art.clear();
        }
        self.art.insert(name.into(), kind.clone());
        kind
    }
}

fn load(mod_dir: &Path, name: &str) -> Result<UiNodeKind, String> {
    let find = |p: &Path| fs::canonicalize(p).map_err(|e| e.to_string());
    let path = find(&mod_dir.join(name))?;
    // Links are followed first, so none leads out of the folder.
    if !path.starts_with(find(mod_dir)?) {
        return Err("is outside the mod's folder".into());
    }
    let meta = fs::metadata(&path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("is not a file".into());
    }
    if !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg")) {
        return Ok(UiNodeKind::Image { path: path.to_string_lossy().into_owned(), fit: None });
    }
    if meta.len() > MAX_SVG_BYTES as u64 {
        return Err(format!("is larger than {} KiB", MAX_SVG_BYTES / 1024));
    }
    Ok(UiNodeKind::Drawing { svg: fs::read_to_string(&path).map_err(|e| e.to_string())?.into() })
}
