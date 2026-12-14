//! The newest frame of each view, waiting for the shell to take it.
//!
//! WebKit draws about sixty frames a second whether or not anyone paints them, at up to 17 MB
//! each, so frames are never queued: a new frame replaces the one nobody took.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};

use crate::{Bitmap, ViewId};

#[derive(Clone, Default)]
pub(crate) struct LatestFrames {
    waiting: Arc<Mutex<HashMap<ViewId, Bitmap>>>,
}

impl LatestFrames {
    /// Returns whether the view had no frame waiting, which is when the shell needs telling.
    pub(crate) fn put(&self, view: ViewId, frame: Bitmap) -> bool {
        // The frame it replaces is freed after the lock is released.
        let replaced = self.waiting().insert(view, frame);
        replaced.is_none()
    }

    pub(crate) fn take(&self, view: ViewId) -> Option<Bitmap> {
        self.waiting().remove(&view)
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<ViewId, Bitmap>> {
        self.waiting
            .lock()
            .expect("no code panics while holding the frames")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: ViewId = ViewId(1);
    const OTHER_VIEW: ViewId = ViewId(2);

    fn frame(shade: u8) -> Bitmap {
        Bitmap {
            width: 1,
            height: 1,
            pixels: vec![shade; 4],
        }
    }

    #[test]
    fn only_the_newest_frame_is_kept() {
        let frames = LatestFrames::default();
        frames.put(VIEW, frame(1));
        frames.put(VIEW, frame(2));

        assert_eq!(frames.take(VIEW), Some(frame(2)));
        assert_eq!(frames.take(VIEW), None);
    }

    #[test]
    fn the_shell_is_told_once_per_taken_frame() {
        let frames = LatestFrames::default();

        assert!(frames.put(VIEW, frame(1)));
        assert!(!frames.put(VIEW, frame(2)));
        frames.take(VIEW);
        assert!(frames.put(VIEW, frame(3)));
    }

    #[test]
    fn views_do_not_share_a_frame() {
        let frames = LatestFrames::default();

        assert!(frames.put(VIEW, frame(1)));
        assert!(frames.put(OTHER_VIEW, frame(2)));
        assert_eq!(frames.take(VIEW), Some(frame(1)));
        assert_eq!(frames.take(OTHER_VIEW), Some(frame(2)));
    }
}
