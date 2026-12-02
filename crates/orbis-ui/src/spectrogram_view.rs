use crate::i18n::{t, tf};
use crate::output_picker::reveal_eval;
use crate::state::OrbisApp;
use crate::theme::Palette;
use gpui::{
    AnyElement, Bounds, Context, Corners, FontWeight, InteractiveElement, IntoElement, ParentElement, RenderImage, Rgba, StatefulInteractiveElement, Styled,
    Window, canvas, div, fill, point, prelude::FluentBuilder, px, size,
};
use orbis_control::analysis::spectrogram::compute_spectrogram;
use orbis_types::spectro_verdict::{Claims, Finding, Verdict, assess};
use orbis_types::spectrogram::{Spectrogram, analysis_rate};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod drawer;
mod helpers;
mod state;
#[cfg(test)]
mod tests;

use helpers::*;

pub use drawer::render_spectro_drawer;
pub use state::{SpectroDrawer, SpectroState, SpectroStatus};
