//! The file dialogs. They open without stopping the panel: a frame that asks
//! for one goes on drawing, and [`App::begin_frame`](super::App::begin_frame)
//! collects the answer from a later frame. (A dialog that blocked would run
//! the system's event loop from inside the frame being drawn.)

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll, Waker};

/// What the chosen files are for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Purpose {
    /// Samples for an engine.
    Samples(usize),
    /// Wavetables for an engine.
    Wavetables(usize),
    /// A recording for the wavetable editor to analyse.
    Analyse,
}

type Answer = Pin<Box<dyn Future<Output = Vec<PathBuf>>>>;

/// The file dialog that is open, if one is.
#[derive(Default)]
pub(crate) struct Picker {
    open: Option<(Purpose, Answer)>,
}

impl Picker {
    /// Shows the dialog for `purpose`, unless one is already open.
    pub(crate) fn open(&mut self, purpose: Purpose) {
        if self.open.is_some() {
            return;
        }
        let (title, kind) = match purpose {
            Purpose::Samples(_) => ("Load sample", "Audio (WAV)"),
            Purpose::Wavetables(_) => ("Import wavetable", "Wavetable (WAV)"),
            Purpose::Analyse => ("Wavetable from audio", "Audio (WAV)"),
        };
        let dialog = rfd::AsyncFileDialog::new().add_filter(kind, &["wav", "WAV"]).set_title(title);
        let answer: Answer = if purpose == Purpose::Analyse {
            let file = dialog.pick_file();
            Box::pin(async { file.await.iter().map(|f| f.path().to_path_buf()).collect() })
        } else {
            let files = dialog.pick_files();
            Box::pin(async { files.await.iter().flatten().map(|f| f.path().to_path_buf()).collect() })
        };
        self.open = Some((purpose, answer));
    }

    /// The files chosen, once, when the dialog closes: none if it was
    /// cancelled. Call every frame.
    pub(crate) fn poll(&mut self) -> Option<(Purpose, Vec<PathBuf>)> {
        let (purpose, answer) = self.open.as_mut()?;
        // no waker: the panel draws all the time, and asks again each frame
        let Poll::Ready(files) = answer.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            return None;
        };
        let purpose = *purpose;
        self.open = None;
        Some((purpose, files))
    }

    /// A dialog that has closed with `files`.
    #[cfg(test)]
    pub(crate) fn answered(purpose: Purpose, files: Vec<PathBuf>) -> Self {
        Self { open: Some((purpose, Box::pin(std::future::ready(files)))) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_given_once_and_frees_the_picker() {
        let mut waited = false;
        let answer = std::future::poll_fn(move |_| {
            if std::mem::replace(&mut waited, true) {
                Poll::Ready(vec![PathBuf::from("a.wav")])
            } else {
                Poll::Pending
            }
        });
        let mut picker = Picker { open: Some((Purpose::Samples(1), Box::pin(answer))) };
        assert_eq!(picker.poll(), None, "still open");
        assert!(picker.open.is_some());
        assert_eq!(picker.poll(), Some((Purpose::Samples(1), vec![PathBuf::from("a.wav")])));
        assert!(picker.open.is_none());
        assert_eq!(picker.poll(), None);
    }
}
