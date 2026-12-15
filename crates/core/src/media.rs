//! Media playback: what is playing right now and how to control it.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
}

/// The track the system considers "current" (Spotify, a browser tab, a video player...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub status: PlaybackStatus,
}

impl NowPlaying {
    /// Some apps keep a media session open with no metadata at all; there is nothing to show then.
    pub fn has_metadata(&self) -> bool {
        !self.title.trim().is_empty() || !self.artist.trim().is_empty()
    }
}

/// Receives every change of the current track, `None` when nothing is playing.
/// Called from a background thread.
pub type MediaListener = Box<dyn Fn(Option<NowPlaying>) + Send + Sync>;

/// Port: an event-driven source of media state plus transport controls.
///
/// Implementations push changes instead of being polled, so an idle bar
/// does no work while the music plays on.
pub trait MediaSource {
    /// Starts watching in the background and reports the current state right away.
    fn watch(&self, listener: MediaListener);

    /// Controls are fire-and-forget: they never block the caller.
    fn toggle_play_pause(&self);
    fn next(&self);
    fn previous(&self);

    /// Brings the app that owns the current session to the front.
    fn focus_source(&self);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str) -> NowPlaying {
        NowPlaying {
            title: title.into(),
            artist: artist.into(),
            status: PlaybackStatus::Playing,
        }
    }

    #[test]
    fn title_or_artist_counts_as_metadata() {
        assert!(track("Song", "").has_metadata());
        assert!(track("", "Band").has_metadata());
    }

    #[test]
    fn blank_session_has_no_metadata() {
        assert!(!track("", "").has_metadata());
        assert!(!track("  ", "\t").has_metadata());
    }
}
