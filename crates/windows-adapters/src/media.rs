//! Media state from the Global System Media Transport Controls (GSMTC): the same
//! source as the Windows volume flyout, so it covers Spotify, browsers and players.
//!
//! Everything is event driven. Handlers run on WinRT thread-pool threads, which is
//! also where the blocking `join()` calls happen: never on the UI thread.

use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread;

use topbar_core::media::{MediaListener, MediaSource, NowPlaying, PlaybackStatus};
use windows::Foundation::TypedEventHandler;

use crate::app_window;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};

#[derive(Default)]
pub struct WindowsMedia {
    shared: Arc<Shared>,
}

impl WindowsMedia {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sends a transport command to the current session without waiting for it.
    fn command<T>(&self, send: impl FnOnce(&Session) -> windows::core::Result<T>) {
        if let Some(session) = self.shared.current_session() {
            let _ = send(&session);
        }
    }
}

impl MediaSource for WindowsMedia {
    fn watch(&self, listener: MediaListener) {
        if self.shared.listener.set(listener).is_err() {
            return; // already watching
        }
        let shared = Arc::downgrade(&self.shared);
        let _ = thread::Builder::new()
            .name("media-watch".into())
            .spawn(move || {
                if let Err(err) = start(&shared) {
                    eprintln!("topbar: media controls unavailable: {err}");
                }
            });
    }

    fn toggle_play_pause(&self) {
        self.command(Session::TryTogglePlayPauseAsync);
    }

    fn next(&self) {
        self.command(Session::TrySkipNextAsync);
    }

    fn previous(&self) {
        self.command(Session::TrySkipPreviousAsync);
    }

    fn focus_source(&self) {
        let app_id = self.shared.current().as_ref().map(|watched| watched.app_id.clone());
        if let Some(app_id) = app_id
            && !app_window::focus(&app_id)
        {
            eprintln!("topbar: no window found for media app {app_id}");
        }
    }
}

/// State shared with the event handlers. Handlers hold a `Weak` to it, so dropping
/// `WindowsMedia` drops this too, and the RAII guards below unregister every handler.
#[derive(Default)]
struct Shared {
    listener: OnceLock<MediaListener>,
    manager: OnceLock<WatchedManager>,
    current: Mutex<Option<WatchedSession>>,
}

struct WatchedManager {
    manager: Manager,
    session_changed: i64,
}

impl Drop for WatchedManager {
    fn drop(&mut self) {
        let _ = self.manager.RemoveCurrentSessionChanged(self.session_changed);
    }
}

struct WatchedSession {
    session: Session,
    /// AppUserModelID of the app that owns the session, read once: it never changes.
    app_id: String,
    properties_changed: i64,
    playback_changed: i64,
}

impl Drop for WatchedSession {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.properties_changed);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_changed);
    }
}

fn start(shared: &Weak<Shared>) -> windows::core::Result<()> {
    let manager = Manager::RequestAsync()?.join()?;

    let weak = shared.clone();
    let session_changed = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        if let Some(shared) = weak.upgrade() {
            shared.track_current_session();
        }
        Ok(())
    }))?;

    let Some(shared) = shared.upgrade() else {
        return Ok(());
    };
    let _ = shared.manager.set(WatchedManager {
        manager,
        session_changed,
    });
    shared.track_current_session();
    Ok(())
}

impl Shared {
    fn current(&self) -> MutexGuard<'_, Option<WatchedSession>> {
        self.current.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn current_session(&self) -> Option<Session> {
        self.current().as_ref().map(|watched| watched.session.clone())
    }

    /// Follows whichever session Windows considers current (it changes when another app starts playing).
    fn track_current_session(self: &Arc<Self>) {
        let Some(watched_manager) = self.manager.get() else {
            return;
        };
        let watched = watched_manager
            .manager
            .GetCurrentSession()
            .ok()
            .and_then(|session| self.watch_session(session).ok());

        let previous = std::mem::replace(&mut *self.current(), watched);
        drop(previous); // unregisters the old handlers outside the lock
        self.publish();
    }

    fn watch_session(self: &Arc<Self>, session: Session) -> windows::core::Result<WatchedSession> {
        let weak = Arc::downgrade(self);
        let properties_changed = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            if let Some(shared) = weak.upgrade() {
                shared.publish();
            }
            Ok(())
        }))?;

        let weak = Arc::downgrade(self);
        let playback_changed = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            if let Some(shared) = weak.upgrade() {
                shared.publish();
            }
            Ok(())
        }))?;

        Ok(WatchedSession {
            app_id: session.SourceAppUserModelId()?.to_string(),
            session,
            properties_changed,
            playback_changed,
        })
    }

    fn publish(&self) {
        let now_playing = self
            .current_session()
            .and_then(|session| read(&session).ok())
            .filter(NowPlaying::has_metadata);

        if let Some(listener) = self.listener.get() {
            listener(now_playing);
        }
    }
}

fn read(session: &Session) -> windows::core::Result<NowPlaying> {
    let properties = session.TryGetMediaPropertiesAsync()?.join()?;
    let status = session.GetPlaybackInfo()?.PlaybackStatus()?;

    Ok(NowPlaying {
        title: properties.Title()?.to_string(),
        artist: properties.Artist()?.to_string(),
        status: playback_status(status),
    })
}

fn playback_status(status: Status) -> PlaybackStatus {
    if status == Status::Playing {
        PlaybackStatus::Playing
    } else if status == Status::Paused {
        PlaybackStatus::Paused
    } else {
        PlaybackStatus::Stopped
    }
}
