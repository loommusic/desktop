use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, PlatformConfig};
use std::sync::mpsc::{self, Receiver};

#[derive(Debug, Clone, Copy)]
pub enum SystemMediaAction {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
}

pub struct SystemMediaBridge {
    controls: Option<MediaControls>,
    rx: Receiver<SystemMediaAction>,
}

impl SystemMediaBridge {
    pub fn new(hwnd: Option<*mut std::ffi::c_void>) -> Self {
        let (tx, rx) = mpsc::channel();

        let config = PlatformConfig {
            dbus_name: "loom_desktop",
            display_name: "Loom",
            hwnd,
        };

        let controls = match MediaControls::new(config) {
            Ok(mut mc) => {
                let _ = mc.attach(move |event: MediaControlEvent| {
                    let action = match event {
                        MediaControlEvent::Play => Some(SystemMediaAction::Play),
                        MediaControlEvent::Pause => Some(SystemMediaAction::Pause),
                        MediaControlEvent::Toggle => Some(SystemMediaAction::Toggle),
                        MediaControlEvent::Next => Some(SystemMediaAction::Next),
                        MediaControlEvent::Previous => Some(SystemMediaAction::Previous),
                        MediaControlEvent::Stop => Some(SystemMediaAction::Stop),
                        _ => None,
                    };
                    if let Some(a) = action {
                        let _ = tx.send(a);
                    }
                });
                Some(mc)
            }
            Err(_) => None,
        };

        Self { controls, rx }
    }

    pub fn poll_actions(&self) -> Vec<SystemMediaAction> {
        let mut out = Vec::new();
        while let Ok(a) = self.rx.try_recv() {
            out.push(a);
        }
        out
    }

    pub fn set_metadata(
        &mut self,
        title: &str,
        artist: &str,
        album: Option<&str>,
        cover_url: Option<&str>,
        duration_ms: u64,
    ) {
        if let Some(mc) = &mut self.controls {
            let duration = if duration_ms > 0 {
                Some(std::time::Duration::from_millis(duration_ms))
            } else {
                None
            };
            let _ = mc.set_metadata(MediaMetadata {
                title: Some(title),
                artist: Some(artist),
                album,
                cover_url,
                duration,
            });
        }
    }

    pub fn set_playback(&mut self, playing: bool) {
        if let Some(mc) = &mut self.controls {
            let state = if playing {
                MediaPlayback::Playing { progress: None }
            } else {
                MediaPlayback::Paused { progress: None }
            };
            let _ = mc.set_playback(state);
        }
    }
}
