use gpui::{
    AnimationExt, AppContext, Bounds, Context, ElementId, Entity, EventEmitter, Image,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ParentElement, Pixels, Render, SpringAnimation, SpringConfig, StatefulInteractiveElement,
    Styled, Window, WindowControlArea, div, img, linear_color_stop, linear_gradient,
    prelude::FluentBuilder, px, svg,
};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::api::{
    self, ApiConnectDevice, ApiImportJob, ApiLyrics, ApiOAuthAccount, ApiPlaylist,
    ApiPlaylistItem, ApiTrack, ApiWrapped, UserProfile,
};
use crate::audio::AudioEngine;
use crate::components::text_input::TextInput;
use crate::components::titlebar::WindowChrome;
use crate::youtube::{self, DeviceAuthChallenge};
use crate::theme::{
    BG_ALABASTER, BG_HOVER, BG_SUBTLE, BG_WHITE, BORDER_DEFAULT, BORDER_SUBTLE, BRAND_HOVER,
    BRAND_PEACH, BRAND_PRIMARY, BRAND_TINT, DANGER, SUCCESS, TEXT_MUTED, TEXT_ON_BRAND,
    TEXT_PRIMARY, TEXT_SECONDARY, color, color_alpha, lerp_rgb, make_inset_shadow, make_shadow,
};

#[derive(Debug, Clone)]
pub enum HomeViewEvent {
    SignOut,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Home,
    Search,
    Library,
    Wrapped,
    Settings,
}

impl NavTab {
    fn top_index(self) -> Option<usize> {
        match self {
            NavTab::Home => Some(0),
            NavTab::Search => Some(1),
            NavTab::Library => Some(2),
            NavTab::Wrapped => Some(3),
            NavTab::Settings => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum LibrarySelection {
    Overview,
    LikedSongs,
    Playlist(String),
    Import,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Account,
    Playback,
    Integrations,
    Devices,
}

pub struct HomeView {
    token: String,
    user: UserProfile,
    active_tab: NavTab,
    lyrics_open: bool,
    window_chrome: Entity<WindowChrome>,

    // Search
    search_input: Entity<TextInput>,
    search_results: Vec<ApiTrack>,
    search_loading: bool,
    search_error: Option<String>,
    last_query: String,

    // Library & Playlists
    playlists: Vec<ApiPlaylist>,
    selected_library: LibrarySelection,
    active_playlist: Option<ApiPlaylist>,
    active_playlist_items: Vec<ApiPlaylistItem>,
    playlist_loading: bool,
    show_new_playlist: bool,
    new_playlist_input: Entity<TextInput>,
    creating_playlist: bool,
    add_target_playlist_idx: usize,

    // Import Playlist
    import_url_input: Entity<TextInput>,
    import_name_input: Entity<TextInput>,
    import_loading: bool,
    import_job: Option<ApiImportJob>,
    import_error: Option<String>,

    // Recommendations, History & Likes
    recommendations: Vec<ApiTrack>,
    recent_tracks: Vec<ApiTrack>,
    liked_tracks: Vec<ApiTrack>,
    liked_ids: HashSet<String>,

    // Wrapped
    wrapped_period: &'static str,
    wrapped_data: Option<ApiWrapped>,
    wrapped_loading: bool,

    // Settings
    settings_section: SettingsSection,
    settings_display_name: Entity<TextInput>,
    settings_username: Entity<TextInput>,
    settings_bio: Entity<TextInput>,
    settings_is_public: bool,
    settings_audio_quality: String,
    settings_saving: bool,
    oauth_accounts: Vec<ApiOAuthAccount>,
    connect_devices: Vec<ApiConnectDevice>,

    // Player & 60fps Progressive Lyrics
    audio: AudioEngine,
    audio_loading: bool,
    play_request_id: u64,
    video_id_cache: HashMap<String, String>,
    yt_connected: bool,
    yt_auth_challenge: Option<DeviceAuthChallenge>,
    yt_auth_loading: bool,
    queue: Vec<ApiTrack>,
    current_track: Option<ApiTrack>,
    is_playing: bool,
    shuffle: bool,
    repeat: bool,
    position_ms: u64,
    last_tick: Instant,
    volume: f32,
    muted: bool,
    last_volume: f32,
    seeking: bool,
    seek_bounds: Option<Bounds<Pixels>>,
    dragging_volume: bool,
    volume_bounds: Option<Bounds<Pixels>>,
    current_lyrics: Option<ApiLyrics>,
    lyrics_loading: bool,
    lyrics_error: Option<String>,

    // Remote image cache (album covers + user avatar, supports http & data:image)
    image_cache: HashMap<String, Arc<Image>>,
    image_inflight: HashSet<String>,

    // Feedback toast
    toast: Option<(String, bool)>,
}

impl EventEmitter<HomeViewEvent> for HomeView {}

impl HomeView {
    pub fn new(token: String, user: UserProfile, cx: &mut Context<Self>) -> Self {
        let window_chrome = cx.new(WindowChrome::new_inline);
        let search_input = cx.new(|cx| {
            TextInput::new("search-input", "", "Search songs, artists, albums...", false, cx)
        });
        let new_playlist_input = cx.new(|cx| {
            TextInput::new("new-pl-input", "", "Playlist name...", false, cx)
        });
        let import_url_input = cx.new(|cx| {
            TextInput::new(
                "import-url-input",
                "",
                "Paste Spotify, Deezer, YouTube, or Apple Music URL...",
                false,
                cx,
            )
        });
        let import_name_input = cx.new(|cx| {
            TextInput::new(
                "import-name-input",
                "",
                "Custom playlist name (optional)",
                false,
                cx,
            )
        });

        let settings_display_name = cx.new(|cx| {
            let mut input =
                TextInput::new("settings-dn-input", "", "Your display name", false, cx);
            if let Some(dn) = &user.display_name {
                input.set_value(dn.clone(), cx);
            }
            input
        });
        let settings_username = cx.new(|cx| {
            let mut input = TextInput::new("settings-un-input", "", "username", false, cx);
            input.set_value(user.username.clone(), cx);
            input
        });
        let settings_bio = cx.new(|cx| {
            let mut input = TextInput::new(
                "settings-bio-input",
                "",
                "Tell people what you listen to...",
                false,
                cx,
            );
            if let Some(bio) = &user.bio {
                input.set_value(bio.clone(), cx);
            }
            input
        });
        let settings_is_public = user.is_public;
        let settings_audio_quality = user
            .preferences
            .as_ref()
            .and_then(|p| p.audio_quality.clone())
            .unwrap_or_else(|| "high".to_string());

        let mut this = Self {
            token,
            user,
            active_tab: NavTab::Home,
            lyrics_open: false,
            window_chrome,
            search_input,
            search_results: Vec::new(),
            search_loading: false,
            search_error: None,
            last_query: String::new(),
            playlists: Vec::new(),
            selected_library: LibrarySelection::Overview,
            active_playlist: None,
            active_playlist_items: Vec::new(),
            playlist_loading: false,
            show_new_playlist: false,
            new_playlist_input,
            creating_playlist: false,
            add_target_playlist_idx: 0,
            import_url_input,
            import_name_input,
            import_loading: false,
            import_job: None,
            import_error: None,
            recommendations: Vec::new(),
            recent_tracks: Vec::new(),
            liked_tracks: Vec::new(),
            liked_ids: HashSet::new(),
            wrapped_period: "30d",
            wrapped_data: None,
            wrapped_loading: false,
            settings_section: SettingsSection::Account,
            settings_display_name,
            settings_username,
            settings_bio,
            settings_is_public,
            settings_audio_quality,
            settings_saving: false,
            oauth_accounts: Vec::new(),
            connect_devices: Vec::new(),
            audio: AudioEngine::new(),
            audio_loading: false,
            play_request_id: 0,
            video_id_cache: HashMap::new(),
            yt_connected: youtube::is_youtube_connected(),
            yt_auth_challenge: None,
            yt_auth_loading: false,
            queue: Vec::new(),
            current_track: None,
            is_playing: false,
            shuffle: false,
            repeat: false,
            position_ms: 0,
            last_tick: Instant::now(),
            volume: 0.78,
            muted: false,
            last_volume: 0.78,
            seeking: false,
            seek_bounds: None,
            dragging_volume: false,
            volume_bounds: None,
            current_lyrics: None,
            lyrics_loading: false,
            lyrics_error: None,
            image_cache: HashMap::new(),
            image_inflight: HashSet::new(),
            toast: None,
        };

        this.ensure_user_avatar_loaded(cx);
        this.load_initial_data(cx);
        this.start_playback_ticker(cx);
        this
    }

    pub fn set_session(&mut self, token: String, user: UserProfile, cx: &mut Context<Self>) {
        self.token = token;
        self.user = user;
        self.sync_settings_inputs(cx);
        self.ensure_user_avatar_loaded(cx);
        self.load_initial_data(cx);
        cx.notify();
    }

    fn sync_settings_inputs(&mut self, cx: &mut Context<Self>) {
        let dn = self.user.display_name.clone().unwrap_or_default();
        let un = self.user.username.clone();
        let bio = self.user.bio.clone().unwrap_or_default();
        self.settings_display_name
            .update(cx, |i, cx| i.set_value(dn, cx));
        self.settings_username
            .update(cx, |i, cx| i.set_value(un, cx));
        self.settings_bio.update(cx, |i, cx| i.set_value(bio, cx));
        self.settings_is_public = self.user.is_public;
        self.settings_audio_quality = self
            .user
            .preferences
            .as_ref()
            .and_then(|p| p.audio_quality.clone())
            .unwrap_or_else(|| "high".to_string());
    }

    fn ensure_user_avatar_loaded(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.user.avatar_url.clone() {
            self.ensure_image_loaded(&url, cx);
        }
    }

    fn ensure_image_loaded(&mut self, url: &str, cx: &mut Context<Self>) {
        if url.is_empty() || self.image_cache.contains_key(url) || self.image_inflight.contains(url)
        {
            return;
        }
        self.image_inflight.insert(url.to_string());
        let url_owned = url.to_string();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_remote_image(&url_owned).map(|res| (url_owned, res)) });

        cx.spawn(async move |this, cx| {
            if let Ok((url_key, (format, bytes))) = task.await {
                let image = Arc::new(Image::from_bytes(format, bytes));
                let _ = this.update(cx, |view, cx| {
                    view.image_inflight.remove(&url_key);
                    view.image_cache.insert(url_key, image);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn preload_track_covers(&mut self, tracks: &[ApiTrack], cx: &mut Context<Self>) {
        for t in tracks {
            if let Some(url) = &t.cover_url {
                self.ensure_image_loaded(url, cx);
            }
        }
    }

    fn start_playback_ticker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor()
                .timer(Duration::from_millis(16))
                .await;
            let keep_going = this.update(cx, |view, cx| {
                let now = Instant::now();
                view.last_tick = now;

                if view.audio.take_finished() {
                    if view.repeat {
                        if let Some(cur) = view.current_track.clone() {
                            view.play_track(cur, None, cx);
                        }
                    } else {
                        view.position_ms = 0;
                        view.is_playing = false;
                        view.play_next(cx);
                    }
                    cx.notify();
                    return;
                }

                if view.is_playing && !view.seeking && view.audio.has_track() {
                    let real_pos = view.audio.position_ms();
                    if real_pos != view.position_ms {
                        view.position_ms = real_pos;
                        cx.notify();
                    }
                }
            });
            if keep_going.is_err() {
                break;
            }
        })
        .detach();
    }

    fn show_toast(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        let text = msg.into();
        self.toast = Some((text.clone(), is_error));
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(3)).await;
            let _ = this.update(cx, |view, cx| {
                if let Some((cur, _)) = &view.toast {
                    if cur == &text {
                        view.toast = None;
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let task = cx.background_executor().spawn(async move {
            let playlists = api::fetch_playlists(&token).unwrap_or_default();
            let likes = api::fetch_likes(&token).unwrap_or_default();
            let history = api::fetch_history(&token).unwrap_or_default();
            let recs = api::fetch_recommendations(&token).unwrap_or_default();
            let accounts = api::fetch_oauth_accounts(&token).unwrap_or_default();
            let devices = api::fetch_connect_devices(&token).unwrap_or_default();
            (playlists, likes, history, recs, accounts, devices)
        });

        cx.spawn(async move |this, cx| {
            let (playlists, likes, history, recs, accounts, devices) = task.await;
            let _ = this.update(cx, |view, cx| {
                let pl_covers: Vec<String> = playlists
                    .iter()
                    .filter_map(|pl| pl.cover_url.clone())
                    .collect();
                view.playlists = playlists;
                for url in pl_covers {
                    view.ensure_image_loaded(&url, cx);
                }

                view.liked_ids.clear();
                view.liked_tracks.clear();
                for like in likes {
                    view.liked_ids.insert(like.target_id.clone());
                    let title = like
                        .metadata
                        .get("title")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Liked track")
                        .to_string();
                    let artists: Vec<String> = like
                        .metadata
                        .get("artists")
                        .and_then(|v| v.as_array())
                        .map(|arr| {
                            arr.iter()
                                .filter_map(|x| x.as_str().map(String::from))
                                .collect()
                        })
                        .unwrap_or_default();
                    let album = like
                        .metadata
                        .get("album")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    let duration_ms = like
                        .metadata
                        .get("durationMs")
                        .and_then(|v| v.as_u64())
                        .unwrap_or(210_000);
                    let cover_url = like
                        .metadata
                        .get("coverUrl")
                        .and_then(|v| v.as_str())
                        .map(String::from);
                    view.liked_tracks.push(ApiTrack {
                        id: like.target_id,
                        title,
                        artists,
                        album,
                        duration_ms,
                        cover_url,
                    });
                }

                view.recent_tracks = history;
                view.recommendations = recs;
                view.oauth_accounts = accounts;
                view.connect_devices = devices;

                let rec_clone = view.recommendations.clone();
                let hist_clone = view.recent_tracks.clone();
                let liked_clone = view.liked_tracks.clone();
                view.preload_track_covers(&rec_clone, cx);
                view.preload_track_covers(&hist_clone, cx);
                view.preload_track_covers(&liked_clone, cx);

                if view.current_track.is_none() {
                    if let Some(first) = view
                        .recent_tracks
                        .first()
                        .or_else(|| view.recommendations.first())
                        .or_else(|| view.liked_tracks.first())
                        .cloned()
                    {
                        view.current_track = Some(first);
                        view.queue = if !view.recent_tracks.is_empty() {
                            view.recent_tracks.clone()
                        } else if !view.recommendations.is_empty() {
                            view.recommendations.clone()
                        } else {
                            view.liked_tracks.clone()
                        };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn load_wrapped(&mut self, period: &'static str, cx: &mut Context<Self>) {
        self.wrapped_period = period;
        self.wrapped_loading = true;
        cx.notify();

        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_wrapped(&token, period) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.wrapped_loading = false;
                if let Ok(wrapped) = res {
                    for t in &wrapped.top_tracks {
                        if let Some(url) = &t.cover_url {
                            view.ensure_image_loaded(url, cx);
                        }
                    }
                    view.wrapped_data = Some(wrapped);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().trim().to_string();
        if query.is_empty() {
            return;
        }
        self.search_loading = true;
        self.search_error = None;
        self.last_query = query.clone();
        cx.notify();

        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::search_tracks(&token, &query) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.search_loading = false;
                match result {
                    Ok(tracks) => {
                        view.preload_track_covers(&tracks, cx);
                        view.search_results = tracks;
                    }
                    Err(e) => view.search_error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn open_playlist(&mut self, playlist_id: String, cx: &mut Context<Self>) {
        self.active_tab = NavTab::Library;
        self.lyrics_open = false;
        self.selected_library = LibrarySelection::Playlist(playlist_id.clone());
        self.playlist_loading = true;
        cx.notify();

        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_playlist_detail(&token, &playlist_id) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.playlist_loading = false;
                if let Ok((pl, items)) = result {
                    if let Some(url) = &pl.cover_url {
                        view.ensure_image_loaded(url, cx);
                    }
                    let tracks: Vec<ApiTrack> = items.iter().map(|i| i.track.clone()).collect();
                    view.preload_track_covers(&tracks, cx);
                    view.active_playlist = Some(pl);
                    view.active_playlist_items = items;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn create_playlist(&mut self, cx: &mut Context<Self>) {
        let name = self.new_playlist_input.read(cx).value().trim().to_string();
        if name.is_empty() || self.creating_playlist {
            return;
        }
        self.creating_playlist = true;
        cx.notify();

        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::create_playlist(&token, &name) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.creating_playlist = false;
                match result {
                    Ok(pl) => {
                        let id = pl.id.clone();
                        let name = pl.name.clone();
                        view.playlists.insert(0, pl);
                        view.new_playlist_input.update(cx, |i, cx| i.clear(cx));
                        view.show_new_playlist = false;
                        view.show_toast(format!("Created playlist \"{name}\""), false, cx);
                        view.open_playlist(id, cx);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn delete_active_playlist(&mut self, playlist_id: String, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let pid = playlist_id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::delete_playlist(&token, &pid) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => {
                    view.playlists.retain(|p| p.id != playlist_id);
                    view.active_playlist = None;
                    view.active_playlist_items.clear();
                    view.selected_library = LibrarySelection::LikedSongs;
                    view.show_toast("Playlist deleted", false, cx);
                    cx.notify();
                }
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    fn toggle_active_playlist_public(&mut self, cx: &mut Context<Self>) {
        let Some(pl) = self.active_playlist.clone() else {
            return;
        };
        let next_public = !pl.is_public;
        let token = self.token.clone();
        let pid = pl.id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::toggle_playlist_public(&token, &pid, next_public) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(updated) => {
                    for p in &mut view.playlists {
                        if p.id == updated.id {
                            p.is_public = updated.is_public;
                        }
                    }
                    view.active_playlist = Some(updated);
                    view.show_toast(
                        if next_public {
                            "Playlist is now Public"
                        } else {
                            "Playlist is now Private"
                        },
                        false,
                        cx,
                    );
                    cx.notify();
                }
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    fn remove_item_from_active_playlist(&mut self, item_id: String, cx: &mut Context<Self>) {
        let Some(pl) = &self.active_playlist else {
            return;
        };
        let playlist_id = pl.id.clone();
        self.active_playlist_items.retain(|i| i.id != item_id);
        cx.notify();

        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::remove_track_from_playlist(&token, &playlist_id, &item_id) });

        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await {
                let _ = this.update(cx, |view, cx| view.show_toast(e, true, cx));
            }
        })
        .detach();
    }

    fn add_track_to_target_playlist(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        if self.playlists.is_empty() {
            self.show_toast("Create a playlist in Library first", true, cx);
            return;
        }
        let idx = self.add_target_playlist_idx % self.playlists.len();
        let target = self.playlists[idx].clone();
        let token = self.token.clone();
        let tid = track.id.clone();
        let pid = target.id.clone();
        let pname = target.name.clone();

        let task = cx
            .background_executor()
            .spawn(async move { api::add_track_to_playlist(&token, &pid, &tid) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => view.show_toast(format!("Added to \"{pname}\""), false, cx),
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    fn start_import_playlist(&mut self, cx: &mut Context<Self>) {
        let url = self.import_url_input.read(cx).value().trim().to_string();
        if url.is_empty() || self.import_loading {
            return;
        }
        let custom_name = self.import_name_input.read(cx).value().trim().to_string();
        self.import_loading = true;
        self.import_error = None;
        self.import_job = None;
        cx.notify();

        let token = self.token.clone();
        let task = cx.background_executor().spawn(async move {
            let name_opt = if custom_name.is_empty() {
                None
            } else {
                Some(custom_name.as_str())
            };
            api::import_playlist(&token, &url, name_opt)
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.import_loading = false;
                match res {
                    Ok(job) => {
                        let job_id = job.id.clone();
                        view.import_job = Some(job);
                        view.import_url_input.update(cx, |i, cx| i.clear(cx));
                        view.import_name_input.update(cx, |i, cx| i.clear(cx));
                        view.poll_import_job(job_id, cx);
                    }
                    Err(e) => view.import_error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_import_job(&mut self, job_id: String, cx: &mut Context<Self>) {
        let token = self.token.clone();
        cx.spawn(async move |this, cx| {
            for _ in 0..45 {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let t = token.clone();
                let jid = job_id.clone();
                let job_res = cx
                    .background_executor()
                    .spawn(async move { api::fetch_import_job(&t, &jid) })
                    .await;

                let done = this
                    .update(cx, |view, cx| match job_res {
                        Ok(job) => {
                            let finished =
                                job.status == "completed" || job.status == "failed";
                            let target_pid = job.target_playlist_id.clone();
                            let status = job.status.clone();
                            view.import_job = Some(job);
                            if status == "completed" {
                                view.show_toast("Playlist imported!", false, cx);
                                view.load_initial_data(cx);
                                if let Some(pid) = target_pid {
                                    view.open_playlist(pid, cx);
                                }
                            }
                            cx.notify();
                            finished
                        }
                        Err(_) => true,
                    })
                    .unwrap_or(true);

                if done {
                    break;
                }
            }
        })
        .detach();
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        if self.settings_saving {
            return;
        }
        let display_name = self.settings_display_name.read(cx).value().to_string();
        let username = self.settings_username.read(cx).value().to_string();
        let bio = self.settings_bio.read(cx).value().to_string();
        let is_public = self.settings_is_public;
        let audio_quality = self.settings_audio_quality.clone();
        let token = self.token.clone();

        self.settings_saving = true;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            api::update_me(&token, &display_name, &username, &bio, is_public, &audio_quality)
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.settings_saving = false;
                match res {
                    Ok(updated) => {
                        view.user = updated;
                        view.ensure_user_avatar_loaded(cx);
                        view.show_toast("Profile & preferences saved", false, cx);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn start_youtube_connect(&mut self, cx: &mut Context<Self>) {
        if self.yt_auth_loading {
            return;
        }
        self.yt_auth_loading = true;
        self.yt_auth_challenge = None;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { youtube::start_device_auth() });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.yt_auth_loading = false;
                match res {
                    Ok(challenge) => {
                        let _ = api::open_system_browser(&challenge.verification_url);
                        let device_code = challenge.device_code.clone();
                        let interval = challenge.interval_secs;
                        let max_polls = (challenge.expires_in_secs / interval.max(3)).min(90);
                        view.yt_auth_challenge = Some(challenge);
                        view.poll_youtube_connect(device_code, interval, max_polls, cx);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn poll_youtube_connect(
        &mut self,
        device_code: String,
        interval_secs: u64,
        max_polls: u64,
        cx: &mut Context<Self>,
    ) {
        cx.spawn(async move |this, cx| {
            for _ in 0..max_polls {
                cx.background_executor()
                    .timer(Duration::from_secs(interval_secs))
                    .await;
                let code = device_code.clone();
                let res = cx
                    .background_executor()
                    .spawn(async move { youtube::poll_device_auth_once(&code) })
                    .await;

                let done = this
                    .update(cx, |view, cx| {
                        if view.yt_auth_challenge.is_none() {
                            return true;
                        }
                        match res {
                            Ok(Some(_state)) => {
                                view.yt_connected = true;
                                view.yt_auth_challenge = None;
                                view.show_toast("YouTube connected for playback!", false, cx);
                                cx.notify();
                                true
                            }
                            Ok(None) => false,
                            Err(e) => {
                                view.yt_auth_challenge = None;
                                view.show_toast(e, true, cx);
                                cx.notify();
                                true
                            }
                        }
                    })
                    .unwrap_or(true);

                if done {
                    break;
                }
            }
        })
        .detach();
    }

    fn disconnect_youtube(&mut self, cx: &mut Context<Self>) {
        youtube::disconnect_youtube();
        self.yt_connected = false;
        self.yt_auth_challenge = None;
        self.show_toast("YouTube disconnected", false, cx);
        cx.notify();
    }

    fn play_track(&mut self, track: ApiTrack, new_queue: Option<Vec<ApiTrack>>, cx: &mut Context<Self>) {
        if let Some(q) = new_queue {
            self.queue = q;
        }
        if let Some(url) = &track.cover_url {
            self.ensure_image_loaded(url, cx);
        }

        self.play_request_id = self.play_request_id.wrapping_add(1);
        let req_id = self.play_request_id;
        let track_id = track.id.clone();
        let cached_vid = self.video_id_cache.get(&track_id).cloned();
        let quality = self.settings_audio_quality.clone();
        let volume = if self.muted { 0.0 } else { self.volume };

        self.audio.stop();
        self.current_track = Some(track.clone());
        self.audio_loading = true;
        self.is_playing = false;
        self.position_ms = 0;
        self.last_tick = Instant::now();
        self.current_lyrics = None;
        self.lyrics_error = None;
        self.fetch_lyrics_for(&track_id, cx);
        cx.notify();

        let track_for_yt = track.clone();
        let token_for_fallback = self.token.clone();
        let tid_for_fallback = track_id.clone();
        let task = cx.background_executor().spawn(async move {
            let vid = match cached_vid {
                Some(v) => v,
                None => youtube::find_youtube_video_id(&track_for_yt)?,
            };
            match youtube::resolve_and_download_audio(&vid, &quality) {
                Ok((resolved, bytes)) => Ok::<_, String>((
                    vid,
                    resolved.duration_ms,
                    resolved.is_partial_preview,
                    bytes,
                )),
                Err(yt_err) => {
                    // Only fall back to Loom server if YouTube completely failed
                    if let Ok(srv) =
                        api::resolve_track_stream(&token_for_fallback, &tid_for_fallback, &quality)
                    {
                        if let Ok(srv_bytes) =
                            youtube::download_direct_url(&srv.url, srv.headers.as_ref())
                        {
                            return Ok::<_, String>((vid, 0, false, srv_bytes));
                        }
                    }
                    Err(yt_err)
                }
            }
        });

        let token_for_history = self.token.clone();
        let track_for_history = track;

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                if view.play_request_id != req_id {
                    return;
                }
                view.audio_loading = false;
                match res {
                    Ok((vid, stream_dur_ms, _is_partial, bytes)) => {
                        view.video_id_cache.insert(track_id.clone(), vid);
                        if let Some(cur) = &mut view.current_track {
                            if cur.duration_ms == 0 && stream_dur_ms > 0 {
                                cur.duration_ms = stream_dur_ms;
                            }
                        }
                        view.audio.load_and_play(bytes, volume);
                        view.is_playing = true;
                        view.position_ms = 0;
                        view.last_tick = Instant::now();

                        cx.background_executor()
                            .spawn(async move {
                                api::record_history(&token_for_history, &track_for_history, 15_000);
                            })
                            .detach();
                    }
                    Err(e) => {
                        view.is_playing = false;
                        view.show_toast(e, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn fetch_lyrics_for(&mut self, track_id: &str, cx: &mut Context<Self>) {
        self.lyrics_loading = true;
        self.lyrics_error = None;
        let token = self.token.clone();
        let tid = track_id.to_string();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_lyrics(&token, &tid).map(|l| (tid, l)) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.lyrics_loading = false;
                match result {
                    Ok((tid, lyrics)) => {
                        if view.current_track.as_ref().map(|t| t.id.as_str()) == Some(tid.as_str())
                        {
                            view.current_lyrics = Some(lyrics);
                        }
                    }
                    Err(e) => view.lyrics_error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn play_next(&mut self, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            return;
        }
        let next_idx = if self.shuffle && self.queue.len() > 1 {
            let cur_idx = self
                .current_track
                .as_ref()
                .and_then(|c| self.queue.iter().position(|t| t.id == c.id))
                .unwrap_or(0);
            let salt = self.last_tick.elapsed().subsec_nanos() as usize;
            let pick = (cur_idx + 1 + (salt % (self.queue.len() - 1))) % self.queue.len();
            pick
        } else if let Some(cur) = &self.current_track {
            self.queue
                .iter()
                .position(|t| t.id == cur.id)
                .map(|i| (i + 1) % self.queue.len())
                .unwrap_or(0)
        } else {
            0
        };
        let next = self.queue[next_idx].clone();
        self.play_track(next, None, cx);
    }

    fn play_prev(&mut self, cx: &mut Context<Self>) {
        if self.position_ms > 3000 {
            self.position_ms = 0;
            self.audio.seek(0);
            cx.notify();
            return;
        }
        if self.queue.is_empty() {
            return;
        }
        let prev_idx = if let Some(cur) = &self.current_track {
            self.queue
                .iter()
                .position(|t| t.id == cur.id)
                .map(|i| if i == 0 { self.queue.len() - 1 } else { i - 1 })
                .unwrap_or(0)
        } else {
            0
        };
        let prev = self.queue[prev_idx].clone();
        self.play_track(prev, None, cx);
    }

    fn toggle_like(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let was_liked = self.liked_ids.contains(&track.id);
        if was_liked {
            self.liked_ids.remove(&track.id);
            self.liked_tracks.retain(|t| t.id != track.id);
            let tid = track.id.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = api::unlike_track(&token, &tid);
                })
                .detach();
        } else {
            self.liked_ids.insert(track.id.clone());
            self.liked_tracks.insert(0, track.clone());
            cx.background_executor()
                .spawn(async move {
                    let _ = api::like_track(&token, &track);
                })
                .detach();
        }
        cx.notify();
    }

    fn seek_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.seek_bounds else {
            return;
        };
        let width: f32 = bounds.size.width.into();
        if width <= 1.0 {
            return;
        }
        let left: f32 = bounds.origin.x.into();
        let mx: f32 = mouse_x.into();
        let frac = ((mx - left) / width).clamp(0.0, 1.0);
        if let Some(track) = &self.current_track {
            let dur = track.duration_ms.max(1);
            let target_ms = ((dur as f64) * (frac as f64)).round() as u64;
            self.position_ms = target_ms;
            self.audio.seek(target_ms);
            self.last_tick = Instant::now();
            cx.notify();
        }
    }

    fn volume_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.volume_bounds else {
            return;
        };
        let width: f32 = bounds.size.width.into();
        if width <= 1.0 {
            return;
        }
        let left: f32 = bounds.origin.x.into();
        let mx: f32 = mouse_x.into();
        let frac = ((mx - left) / width).clamp(0.0, 1.0);
        self.volume = frac;
        self.muted = frac <= 0.005;
        if frac > 0.02 {
            self.last_volume = frac;
        }
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        cx.notify();
    }

    fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.muted || self.volume <= 0.005 {
            self.muted = false;
            self.volume = self.last_volume.max(0.25);
        } else {
            self.last_volume = self.volume;
            self.muted = true;
            self.volume = 0.0;
        }
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        cx.notify();
    }

    fn render_cover(&self, cover_url: Option<&str>, size_px: f32, radius_px: f32) -> gpui::Div {
        let cached = cover_url.and_then(|u| self.image_cache.get(u)).cloned();
        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .bg(color(BG_SUBTLE))
            .flex()
            .items_center()
            .justify_center()
            .child(if let Some(image) = cached {
                img(image)
                    .size(px(size_px))
                    .rounded(px(radius_px))
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .rounded(px(radius_px))
                    .bg(linear_gradient(
                        135.0,
                        linear_color_stop(color(BRAND_PEACH), 0.0),
                        linear_color_stop(color(BRAND_PRIMARY), 1.0),
                    ))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg()
                            .path("icons/loom-white.svg")
                            .size(px((size_px * 0.42).max(16.0)))
                            .text_color(color_alpha(0xFFFFFFCC)),
                    )
                    .into_any_element()
            })
    }

    fn render_user_avatar(&self, size_px: f32) -> gpui::Div {
        let cached = self
            .user
            .avatar_url
            .as_deref()
            .and_then(|u| self.image_cache.get(u))
            .cloned();
        let initial = self
            .user
            .display_name
            .as_deref()
            .unwrap_or(&self.user.username)
            .chars()
            .next()
            .unwrap_or('L')
            .to_uppercase()
            .to_string();

        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(color(BRAND_PRIMARY))
            .flex()
            .items_center()
            .justify_center()
            .child(if let Some(image) = cached {
                img(image)
                    .size(px(size_px))
                    .rounded_full()
                    .into_any_element()
            } else {
                div()
                    .text_size(px(size_px * 0.44))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(color(TEXT_ON_BRAND))
                    .child(initial)
                    .into_any_element()
            })
    }

    fn render_domed_primary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        let label_s: gpui::SharedString = label.into();
        div()
            .id(id)
            .h(px(36.0))
            .px(px(16.0))
            .rounded(px(12.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(color(0xF6966F), 0.0),
                linear_color_stop(color(BRAND_PRIMARY), 1.0),
            ))
            .border_1()
            .border_color(color(0xD8683C))
            .shadow(vec![
                make_inset_shadow(0xFFFFFF, 0.34, 1.5, 2.5),
                make_inset_shadow(0x9E3D18, 0.16, -1.5, 2.5),
                make_shadow(BRAND_PRIMARY, 0.28, 3.0, 10.0),
            ])
            .hover(|s| {
                s.bg(linear_gradient(
                    180.0,
                    linear_color_stop(color(0xF8A17D), 0.0),
                    linear_color_stop(color(BRAND_HOVER), 1.0),
                ))
            })
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(7.0))
            .cursor_pointer()
            .when_some(icon_path, |d, icon| {
                d.child(
                    svg()
                        .path(icon)
                        .size(px(13.0))
                        .text_color(color(TEXT_ON_BRAND)),
                )
            })
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT_ON_BRAND))
                    .child(label_s),
            )
    }

    fn render_domed_secondary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        let label_s: gpui::SharedString = label.into();
        div()
            .id(id)
            .h(px(36.0))
            .px(px(14.0))
            .rounded(px(12.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(color(BG_WHITE), 0.0),
                linear_color_stop(color(0xF7F3EE), 1.0),
            ))
            .border_1()
            .border_color(color(BORDER_DEFAULT))
            .shadow(vec![
                make_inset_shadow(0xFFFFFF, 0.9, 1.0, 2.0),
                make_shadow(0x181512, 0.05, 1.5, 5.0),
            ])
            .hover(|s| s.bg(color(BG_SUBTLE)).border_color(color(0xD8CFC5)))
            .flex()
            .flex_row()
            .items_center()
            .justify_center()
            .gap(px(7.0))
            .cursor_pointer()
            .when_some(icon_path, |d, icon| {
                d.child(
                    svg()
                        .path(icon)
                        .size(px(13.0))
                        .text_color(color(TEXT_SECONDARY)),
                )
            })
            .child(
                div()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(color(TEXT_PRIMARY))
                    .child(label_s),
            )
    }

    fn render_top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_items: [(NavTab, &str, &str); 4] = [
            (NavTab::Home, "Home", "icons/home.svg"),
            (NavTab::Search, "Search", "icons/search.svg"),
            (NavTab::Library, "Library", "icons/library.svg"),
            (NavTab::Wrapped, "Wrapped", "icons/wrapped.svg"),
        ];

        let pill_index = if self.lyrics_open {
            None
        } else {
            self.active_tab.top_index()
        };
        let display_name = self
            .user
            .display_name
            .clone()
            .unwrap_or_else(|| self.user.username.clone());
        let on_settings = !self.lyrics_open && self.active_tab == NavTab::Settings;

        div()
            .h(px(56.0))
            .w_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .border_b_1()
            .border_color(color(BORDER_SUBTLE))
            .px(px(16.0))
            .flex()
            .flex_row()
            .items_center()
            // Brand (Left)
            .child(
                div()
                    .id("top-brand")
                    .h(px(36.0))
                    .px(px(8.0))
                    .rounded(px(10.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(9.0))
                    .cursor_pointer()
                    .hover(|s| s.bg(color(BG_ALABASTER)))
                    .on_click(cx.listener(|this, _ev, _win, cx| {
                        this.lyrics_open = false;
                        this.active_tab = NavTab::Home;
                        cx.notify();
                    }))
                    .child(
                        svg()
                            .path("icons/loom.svg")
                            .size(px(24.0))
                            .text_color(color(BRAND_PRIMARY)),
                    )
                    .child(
                        div()
                            .text_size(px(16.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Loom"),
                    ),
            )
            // Drag Spacer 1 (only empty space drags window!)
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // Center Segmented Nav (Home, Search, Library, Wrapped — NO Lyrics tab!)
            .child(
                div()
                    .relative()
                    .h(px(38.0))
                    .p(px(3.0))
                    .rounded(px(13.0))
                    .bg(color(BG_SUBTLE))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_row()
                    .items_center()
                    .when_some(pill_index, |d, idx| {
                        let target_x = (idx as f32) * 96.0;
                        d.child(
                            div()
                                .absolute()
                                .top(px(3.0))
                                .left(px(3.0))
                                .w(px(96.0))
                                .h(px(30.0))
                                .rounded(px(10.0))
                                .bg(color(BG_WHITE))
                                .shadow(vec![make_shadow(0x181512, 0.08, 1.5, 5.0)])
                                .with_spring(
                                    "top-nav-pill",
                                    SpringAnimation::new(SpringConfig::new(420.0, 32.0, 1.0))
                                        .to(target_x),
                                    |el, x| el.left(px(3.0 + x)),
                                ),
                        )
                    })
                    .children(nav_items.into_iter().map(|(tab, label, icon)| {
                        let is_active = !self.lyrics_open && self.active_tab == tab;
                        div()
                            .id(ElementId::Name(format!("nav-{label}").into()))
                            .relative()
                            .w(px(96.0))
                            .h(px(30.0))
                            .rounded(px(10.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.lyrics_open = false;
                                this.active_tab = tab;
                                if tab == NavTab::Wrapped && this.wrapped_data.is_none() {
                                    this.load_wrapped(this.wrapped_period, cx);
                                }
                                cx.notify();
                            }))
                            .child(svg().path(icon).size(px(13.0)).text_color(if is_active {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_MUTED)
                            }))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(if is_active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if is_active {
                                        color(TEXT_PRIMARY)
                                    } else {
                                        color(TEXT_SECONDARY)
                                    })
                                    .child(label),
                            )
                    })),
            )
            // Drag Spacer 2
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // Account / Settings Pill + Divider + Inline Window Controls (pixel-aligned!)
            .child(
                div()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("top-profile-btn")
                            .h(px(36.0))
                            .pl(px(5.0))
                            .pr(px(11.0))
                            .rounded_full()
                            .bg(if on_settings {
                                color(BRAND_TINT)
                            } else {
                                color(BG_ALABASTER)
                            })
                            .border_1()
                            .border_color(if on_settings {
                                color(BRAND_PEACH)
                            } else {
                                color(BORDER_SUBTLE)
                            })
                            .hover(|s| s.bg(color(BG_SUBTLE)).border_color(color(BORDER_DEFAULT)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.lyrics_open = false;
                                this.active_tab = NavTab::Settings;
                                cx.notify();
                            }))
                            .child(self.render_user_avatar(26.0))
                            .child(
                                div()
                                    .max_w(px(110.0))
                                    .overflow_hidden()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(display_name),
                            )
                            .child(
                                svg()
                                    .path("icons/settings.svg")
                                    .size(px(13.0))
                                    .text_color(if on_settings {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(TEXT_MUTED)
                                    }),
                            ),
                    )
                    .child(div().w(px(1.0)).h(px(18.0)).bg(color(BORDER_SUBTLE)))
                    .child(self.window_chrome.clone()),
            )
    }

    fn render_track_row(
        &self,
        id_prefix: &'static str,
        idx: usize,
        track: ApiTrack,
        queue: Vec<ApiTrack>,
        removable_item_id: Option<String>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let is_current = self
            .current_track
            .as_ref()
            .map(|c| c.id == track.id)
            .unwrap_or(false);
        let is_liked = self.liked_ids.contains(&track.id);
        let title = track.title.clone();
        let artist = track.artist_line();
        let album = track.album.clone().unwrap_or_default();
        let dur = if track.duration_ms > 0 {
            track.formatted_duration()
        } else {
            "—".to_string()
        };
        let cover_url = track.cover_url.clone();

        let track_play = track.clone();
        let track_like = track.clone();
        let track_add = track;

        div()
            .id(ElementId::Name(format!("{id_prefix}-{idx}").into()))
            .h(px(58.0))
            .w_full()
            .px(px(12.0))
            .rounded(px(12.0))
            .bg(if is_current {
                color(BRAND_TINT)
            } else {
                color(BG_WHITE)
            })
            .hover(|s| {
                s.bg(if is_current {
                    color(BRAND_TINT)
                } else {
                    color(BG_ALABASTER)
                })
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(12.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.play_track(track_play.clone(), Some(queue.clone()), cx);
            }))
            .child(
                div()
                    .w(px(24.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(if is_current {
                        color(BRAND_PRIMARY)
                    } else {
                        color(TEXT_MUTED)
                    })
                    .child(if is_current && self.is_playing {
                        "▸".to_string()
                    } else {
                        format!("{}", idx + 1)
                    }),
            )
            .child(self.render_cover(cover_url.as_deref(), 40.0, 9.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if is_current {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_PRIMARY)
                            })
                            .overflow_hidden()
                            .child(title),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(color(TEXT_SECONDARY))
                            .overflow_hidden()
                            .child(artist),
                    ),
            )
            .when(!album.is_empty(), |d| {
                d.child(
                    div()
                        .w(px(170.0))
                        .overflow_hidden()
                        .text_size(px(12.0))
                        .text_color(color(TEXT_MUTED))
                        .child(album),
                )
            })
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-like-{idx}").into()))
                    .size(px(30.0))
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.toggle_like(track_like.clone(), cx);
                    }))
                    .child(svg().path("icons/heart.svg").size(px(14.0)).text_color(
                        if is_liked {
                            color(BRAND_PRIMARY)
                        } else {
                            color(0xC9BFB5)
                        },
                    )),
            )
            .child(if let Some(item_id) = removable_item_id {
                div()
                    .id(ElementId::Name(format!("{id_prefix}-rem-{idx}").into()))
                    .size(px(30.0))
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(0xFEE2E2)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.remove_item_from_active_playlist(item_id.clone(), cx);
                    }))
                    .child(
                        svg()
                            .path("icons/trash.svg")
                            .size(px(13.0))
                            .text_color(color(TEXT_MUTED)),
                    )
                    .into_any_element()
            } else {
                div()
                    .id(ElementId::Name(format!("{id_prefix}-add-{idx}").into()))
                    .size(px(30.0))
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.add_track_to_target_playlist(track_add.clone(), cx);
                    }))
                    .child(
                        svg()
                            .path("icons/plus.svg")
                            .size(px(14.0))
                            .text_color(color(TEXT_MUTED)),
                    )
                    .into_any_element()
            })
            .child(
                div()
                    .w(px(44.0))
                    .flex()
                    .justify_end()
                    .text_size(px(12.0))
                    .text_color(color(TEXT_MUTED))
                    .child(dur),
            )
    }

    fn render_home_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .user
            .display_name
            .clone()
            .unwrap_or_else(|| self.user.username.clone());
        let recs_queue = self.recommendations.clone();
        let recent_queue = self.recent_tracks.clone();

        div()
            .w_full()
            .max_w(px(1140.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(30.0))
            // Editorial Welcome Header
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("LOOM STUDIO"),
                            )
                            .child(
                                div()
                                    .text_size(px(30.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(format!("Welcome back, {name}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                self.render_domed_primary_btn(
                                    "home-play-liked",
                                    "Play Liked",
                                    Some("icons/play.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    if let Some(first) = this
                                        .liked_tracks
                                        .first()
                                        .or_else(|| this.recommendations.first())
                                        .or_else(|| this.recent_tracks.first())
                                        .cloned()
                                    {
                                        let q = if !this.liked_tracks.is_empty() {
                                            this.liked_tracks.clone()
                                        } else {
                                            this.recommendations.clone()
                                        };
                                        this.play_track(first, Some(q), cx);
                                    } else {
                                        this.active_tab = NavTab::Search;
                                        cx.notify();
                                    }
                                })),
                            )
                            .child(
                                self.render_domed_secondary_btn(
                                    "home-import-shortcut",
                                    "Import Playlist",
                                    Some("icons/import.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.active_tab = NavTab::Library;
                                    this.selected_library = LibrarySelection::Import;
                                    cx.notify();
                                })),
                            ),
                    ),
            )
            // Quick Library Strip
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(17.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Your Library"),
                            )
                            .child(
                                div()
                                    .id("home-see-lib")
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(BRAND_PRIMARY))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.active_tab = NavTab::Library;
                                        cx.notify();
                                    }))
                                    .child("Open Library →"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(12.0))
                            // Liked Songs Card
                            .child(
                                div()
                                    .id("home-card-liked")
                                    .w(px(230.0))
                                    .h(px(64.0))
                                    .p(px(8.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .hover(|s| {
                                        s.bg(color(BG_SUBTLE)).border_color(color(BORDER_DEFAULT))
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.active_tab = NavTab::Library;
                                        this.selected_library = LibrarySelection::LikedSongs;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .relative()
                                            .size(px(46.0))
                                            .rounded(px(10.0))
                                            .overflow_hidden()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                img("images/gradient.jpeg")
                                                    .size(px(46.0))
                                                    .rounded(px(10.0)),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .inset_0()
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .child(
                                                        svg()
                                                            .path("icons/heart.svg")
                                                            .size(px(18.0))
                                                            .text_color(color(TEXT_ON_BRAND)),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Liked Songs"),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(color(TEXT_MUTED))
                                                    .child(format!(
                                                        "{} track{}",
                                                        self.liked_tracks.len(),
                                                        if self.liked_tracks.len() == 1 {
                                                            ""
                                                        } else {
                                                            "s"
                                                        }
                                                    )),
                                            ),
                                    ),
                            )
                            // Up to 3 user playlists
                            .children(self.playlists.iter().take(3).enumerate().map(|(i, pl)| {
                                let pid = pl.id.clone();
                                let pname = pl.name.clone();
                                let cov = pl.cover_url.clone();
                                let vis = if pl.is_public { "Public" } else { "Private" };
                                div()
                                    .id(ElementId::Name(format!("home-pl-{i}").into()))
                                    .w(px(230.0))
                                    .h(px(64.0))
                                    .p(px(8.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .hover(|s| {
                                        s.bg(color(BG_SUBTLE)).border_color(color(BORDER_DEFAULT))
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(12.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.open_playlist(pid.clone(), cx);
                                    }))
                                    .child(self.render_cover(cov.as_deref(), 46.0, 10.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .overflow_hidden()
                                                    .child(pname),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(color(TEXT_MUTED))
                                                    .child(format!("Playlist • {vis}")),
                                            ),
                                    )
                            })),
                    ),
            )
            // Recommendations Row (GET /me/recommendations)
            .when(!self.recommendations.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .text_size(px(17.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Picked for you"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(self.recommendations.iter().take(5).enumerate().map(
                                    |(i, track)| {
                                        let t_play = track.clone();
                                        let q = recs_queue.clone();
                                        let title = track.title.clone();
                                        let artist = track.artist_line();
                                        let cov = track.cover_url.clone();
                                        div()
                                            .id(ElementId::Name(format!("home-rec-{i}").into()))
                                            .w(px(184.0))
                                            .p(px(10.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_ALABASTER))
                                            .border_1()
                                            .border_color(color(BORDER_SUBTLE))
                                            .hover(|s| {
                                                s.bg(color(BG_WHITE))
                                                    .border_color(color(BORDER_DEFAULT))
                                                    .shadow(vec![make_shadow(
                                                        0x181512, 0.08, 6.0, 18.0,
                                                    )])
                                            })
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_track(
                                                    t_play.clone(),
                                                    Some(q.clone()),
                                                    cx,
                                                );
                                            }))
                                            .child(self.render_cover(cov.as_deref(), 162.0, 12.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .overflow_hidden()
                                                            .child(title),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .overflow_hidden()
                                                            .child(artist),
                                                    ),
                                            )
                                    },
                                )),
                        ),
                )
            })
            // Recently Played
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(17.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Recently Played"),
                    )
                    .child(if self.recent_tracks.is_empty() {
                        div()
                            .p(px(24.0))
                            .rounded(px(16.0))
                            .bg(color(BG_ALABASTER))
                            .border_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child("Your listening history will appear here once you play a track."),
                            )
                            .child(
                                self.render_domed_secondary_btn(
                                    "home-empty-search",
                                    "Explore Search",
                                    Some("icons/search.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.active_tab = NavTab::Search;
                                    cx.notify();
                                })),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .children(self.recent_tracks.iter().take(10).enumerate().map(
                                |(i, t)| {
                                    self.render_track_row(
                                        "recent",
                                        i,
                                        t.clone(),
                                        recent_queue.clone(),
                                        None,
                                        cx,
                                    )
                                },
                            ))
                            .into_any_element()
                    }),
            )
    }

    fn render_search_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let target_pl_name = self
            .playlists
            .get(self.add_target_playlist_idx % self.playlists.len().max(1))
            .map(|p| p.name.clone());
        let results_queue = self.search_results.clone();

        div()
            .w_full()
            .max_w(px(1040.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(22.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Search"),
                    )
                    .when_some(target_pl_name, |d, pname| {
                        d.child(
                            div()
                                .id("search-target-pl")
                                .h(px(32.0))
                                .px(px(12.0))
                                .rounded_full()
                                .bg(color(BG_ALABASTER))
                                .border_1()
                                .border_color(color(BORDER_SUBTLE))
                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    if !this.playlists.is_empty() {
                                        this.add_target_playlist_idx =
                                            (this.add_target_playlist_idx + 1)
                                                % this.playlists.len();
                                        cx.notify();
                                    }
                                }))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("+ adds to:"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(BRAND_PRIMARY))
                                        .child(pname),
                                ),
                        )
                    }),
            )
            // Search Input + Button
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _win, cx| {
                        if ev.keystroke.key == "enter" {
                            this.run_search(cx);
                        }
                    }))
                    .child(div().flex_1().child(self.search_input.clone()))
                    .child(
                        self.render_domed_primary_btn(
                            "search-submit",
                            if self.search_loading {
                                "Searching..."
                            } else {
                                "Search"
                            },
                            Some("icons/search.svg"),
                        )
                        .h(px(44.0))
                        .px(px(20.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.run_search(cx);
                        })),
                    ),
            )
            .when_some(self.search_error.clone(), |d, err| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(12.0))
                        .bg(color(0xFEF2F2))
                        .border_1()
                        .border_color(color(0xFECACA))
                        .text_size(px(13.0))
                        .text_color(color(DANGER))
                        .child(err),
                )
            })
            .child(if self.search_results.is_empty() {
                div()
                    .py(px(48.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(8.0))
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .size(px(28.0))
                            .text_color(color(0xD5CCC2)),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(color(TEXT_MUTED))
                            .child(if self.last_query.is_empty() {
                                "Search across Loom's multi-source catalog — press Enter to search."
                                    .to_string()
                            } else {
                                format!("No results found for \"{}\".", self.last_query)
                            }),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.search_results.iter().enumerate().map(|(i, t)| {
                        self.render_track_row(
                            "search",
                            i,
                            t.clone(),
                            results_queue.clone(),
                            None,
                            cx,
                        )
                    }))
                    .into_any_element()
            })
    }

    fn render_library_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on_overview = self.selected_library == LibrarySelection::Overview;
        let on_liked = self.selected_library == LibrarySelection::LikedSongs;
        let on_import = self.selected_library == LibrarySelection::Import;

        div()
            .w_full()
            .max_w(px(1140.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(if on_overview {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .id("lib-pill-all")
                                    .h(px(34.0))
                                    .px(px(14.0))
                                    .rounded(px(10.0))
                                    .bg(color(BRAND_PRIMARY))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_ON_BRAND))
                                            .child("All"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("lib-pill-liked")
                                    .h(px(34.0))
                                    .px(px(14.0))
                                    .rounded(px(10.0))
                                    .bg(color(BG_SUBTLE))
                                    .hover(|s| s.bg(color(BG_HOVER)))
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.selected_library = LibrarySelection::LikedSongs;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Liked Songs"),
                                    ),
                            )
                            .child(
                                div()
                                    .id("lib-pill-import")
                                    .h(px(34.0))
                                    .px(px(14.0))
                                    .rounded(px(10.0))
                                    .bg(color(BG_SUBTLE))
                                    .hover(|s| s.bg(color(BG_HOVER)))
                                    .flex()
                                    .items_center()
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.selected_library = LibrarySelection::Import;
                                        cx.notify();
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/import.svg")
                                            .size(px(13.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Import"),
                                    ),
                            )
                            .into_any_element()
                    } else {
                        self.render_domed_secondary_btn(
                            "lib-back-btn",
                            "Back to Library",
                            Some("icons/chevron-left.svg"),
                        )
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.selected_library = LibrarySelection::Overview;
                            cx.notify();
                        }))
                        .into_any_element()
                    })
                    .child(
                        self.render_domed_primary_btn(
                            "lib-toggle-new",
                            if self.show_new_playlist {
                                "Cancel"
                            } else {
                                "Create Playlist"
                            },
                            Some("icons/plus.svg"),
                        )
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.show_new_playlist = !this.show_new_playlist;
                            cx.notify();
                        })),
                    ),
            )
            .when(self.show_new_playlist, |d| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(16.0))
                        .bg(color(BG_ALABASTER))
                        .border_1()
                        .border_color(color(BORDER_SUBTLE))
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(10.0))
                        .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _win, cx| {
                            if ev.keystroke.key == "enter" {
                                this.create_playlist(cx);
                            }
                        }))
                        .child(div().flex_1().child(self.new_playlist_input.clone()))
                        .child(
                            self.render_domed_primary_btn(
                                "lib-create-pl-submit",
                                if self.creating_playlist {
                                    "Creating..."
                                } else {
                                    "Create"
                                },
                                None,
                            )
                            .h(px(42.0))
                            .px(px(20.0))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.create_playlist(cx);
                            })),
                        ),
                )
            })
            .child(if on_overview {
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(22.0))
                    .child(
                        div()
                            .id("lib-card-liked")
                            .w(px(176.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.selected_library = LibrarySelection::LikedSongs;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .relative()
                                    .size(px(176.0))
                                    .rounded(px(18.0))
                                    .overflow_hidden()
                                    .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 6.0, 20.0)])
                                    .child(
                                        img("images/gradient.jpeg")
                                            .size(px(176.0))
                                            .rounded(px(18.0)),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .inset_0()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(
                                                svg()
                                                    .path("icons/heart.svg")
                                                    .size(px(54.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Liked Songs"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(format!(
                                                "{} track{}",
                                                self.liked_tracks.len(),
                                                if self.liked_tracks.len() == 1 {
                                                    ""
                                                } else {
                                                    "s"
                                                }
                                            )),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .id("lib-card-import")
                            .w(px(176.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.selected_library = LibrarySelection::Import;
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .size(px(176.0))
                                    .rounded(px(18.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .hover(|s| {
                                        s.bg(color(BG_SUBTLE)).border_color(color(BORDER_DEFAULT))
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path("icons/import.svg")
                                            .size(px(42.0))
                                            .text_color(color(BRAND_PRIMARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Import Playlist"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Spotify, Deezer, YT..."),
                                    ),
                            ),
                    )
                    .children(self.playlists.iter().enumerate().map(|(i, pl)| {
                        let pid = pl.id.clone();
                        let pname = pl.name.clone();
                        let cov = pl.cover_url.clone();
                        let vis = if pl.is_public { "Public" } else { "Private" };
                        div()
                            .id(ElementId::Name(format!("lib-pl-{i}").into()))
                            .w(px(176.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.open_playlist(pid.clone(), cx);
                            }))
                            .child(
                                div()
                                    .rounded(px(18.0))
                                    .shadow(vec![make_shadow(0x111114, 0.08, 4.0, 14.0)])
                                    .child(self.render_cover(cov.as_deref(), 176.0, 18.0)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .overflow_hidden()
                                            .child(pname),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(format!("Playlist • {vis}")),
                                    ),
                            )
                    }))
                    .into_any_element()
            } else if on_liked {
                self.render_liked_songs_page(cx).into_any_element()
            } else if on_import {
                self.render_import_panel(cx).into_any_element()
            } else {
                self.render_playlist_page(cx).into_any_element()
            })
    }

    fn render_liked_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let queue = self.liked_tracks.clone();
        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(22.0))
                    .child(
                        div()
                            .relative()
                            .size(px(136.0))
                            .rounded(px(20.0))
                            .overflow_hidden()
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.25, 8.0, 24.0)])
                            .child(
                                img("images/gradient.jpeg")
                                    .size(px(136.0))
                                    .rounded(px(20.0)),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        svg()
                                            .path("icons/heart.svg")
                                            .size(px(46.0))
                                            .text_color(color(TEXT_ON_BRAND)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("COLLECTION"),
                            )
                            .child(
                                div()
                                    .text_size(px(30.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Liked Songs"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(format!("{} saved tracks", self.liked_tracks.len())),
                            )
                            .child(
                                div().pt(px(4.0)).child(
                                    self.render_domed_primary_btn(
                                        "liked-play-all",
                                        "Play All",
                                        Some("icons/play.svg"),
                                    )
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if let Some(first) = this.liked_tracks.first().cloned() {
                                            this.play_track(
                                                first,
                                                Some(this.liked_tracks.clone()),
                                                cx,
                                            );
                                        }
                                    })),
                                ),
                            ),
                    ),
            )
            .child(if self.liked_tracks.is_empty() {
                div()
                    .p(px(28.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .text_size(px(13.5))
                    .text_color(color(TEXT_MUTED))
                    .child("Tap the heart on any track to build your Liked Songs collection.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.liked_tracks.iter().enumerate().map(|(i, t)| {
                        self.render_track_row("liked", i, t.clone(), queue.clone(), None, cx)
                    }))
                    .into_any_element()
            })
    }

    fn render_playlist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.playlist_loading {
            return div()
                .py(px(48.0))
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Loading playlist...")
                .into_any_element();
        }
        let Some(pl) = &self.active_playlist else {
            return div()
                .py(px(48.0))
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Select a playlist from the left sidebar.")
                .into_any_element();
        };

        let cover_url = pl.cover_url.as_deref().or_else(|| {
            self.active_playlist_items
                .first()
                .and_then(|i| i.track.cover_url.as_deref())
        });
        let queue: Vec<ApiTrack> = self
            .active_playlist_items
            .iter()
            .map(|i| i.track.clone())
            .collect();
        let pid_del = pl.id.clone();

        div()
            .flex()
            .flex_col()
            .gap(px(24.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(22.0))
                    .child(
                        div()
                            .rounded(px(20.0))
                            .shadow(vec![make_shadow(0x181512, 0.14, 8.0, 24.0)])
                            .child(self.render_cover(cover_url, 136.0, 20.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .flex()
                            .flex_col()
                            .gap(px(7.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(BRAND_PRIMARY))
                                            .child("PLAYLIST"),
                                    )
                                    .child(
                                        div()
                                            .id("pl-toggle-vis")
                                            .px(px(8.0))
                                            .py(px(2.0))
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .hover(|s| s.bg(color(BG_HOVER)))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(color(TEXT_SECONDARY))
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.toggle_active_playlist_public(cx);
                                            }))
                                            .child(if pl.is_public {
                                                "Public"
                                            } else {
                                                "Private"
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(28.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(pl.name.clone()),
                            )
                            .when_some(pl.description.clone().filter(|s| !s.is_empty()), |d, desc| {
                                d.child(
                                    div()
                                        .text_size(px(13.0))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(desc),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child(format!(
                                        "{} track{}",
                                        self.active_playlist_items.len(),
                                        if self.active_playlist_items.len() == 1 {
                                            ""
                                        } else {
                                            "s"
                                        }
                                    )),
                            )
                            .child(
                                div()
                                    .pt(px(4.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        self.render_domed_primary_btn(
                                            "pl-play-all",
                                            "Play All",
                                            Some("icons/play.svg"),
                                        )
                                        .on_click(cx.listener({
                                            let q = queue.clone();
                                            move |this, _ev, _win, cx| {
                                                if let Some(first) = q.first().cloned() {
                                                    this.play_track(first, Some(q.clone()), cx);
                                                }
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_domed_secondary_btn(
                                            "pl-delete",
                                            "Delete",
                                            Some("icons/trash.svg"),
                                        )
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.delete_active_playlist(pid_del.clone(), cx);
                                        })),
                                    ),
                            ),
                    ),
            )
            .child(if self.active_playlist_items.is_empty() {
                div()
                    .p(px(28.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("This playlist is empty. Search for tracks and click + to add them."),
                    )
                    .child(
                        self.render_domed_secondary_btn(
                            "pl-empty-search",
                            "Add Tracks",
                            Some("icons/search.svg"),
                        )
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.active_tab = NavTab::Search;
                            cx.notify();
                        })),
                    )
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(self.active_playlist_items.iter().enumerate().map(|(i, item)| {
                        self.render_track_row(
                            "pl-item",
                            i,
                            item.track.clone(),
                            queue.clone(),
                            Some(item.id.clone()),
                            cx,
                        )
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    fn render_import_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(620.0))
            .flex()
            .flex_col()
            .gap(px(18.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(11.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(BRAND_PRIMARY))
                            .child("PLAYLIST IMPORTER"),
                    )
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Import from anywhere"),
                    )
                    .child(
                        div()
                            .text_size(px(13.5))
                            .text_color(color(TEXT_SECONDARY))
                            .child("Paste a public playlist link from Spotify, Deezer, YouTube, SoundCloud, or Apple Music. Loom matches every track automatically."),
                    ),
            )
            .child(
                div()
                    .p(px(20.0))
                    .rounded(px(18.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Playlist URL"),
                            )
                            .child(self.import_url_input.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Custom Name (optional)"),
                            )
                            .child(self.import_name_input.clone()),
                    )
                    .child(
                        self.render_domed_primary_btn(
                            "import-start-btn",
                            if self.import_loading {
                                "Starting import..."
                            } else {
                                "Import Playlist"
                            },
                            Some("icons/import.svg"),
                        )
                        .h(px(40.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.start_import_playlist(cx);
                        })),
                    ),
            )
            .when_some(self.import_error.clone(), |d, err| {
                d.child(
                    div()
                        .p(px(14.0))
                        .rounded(px(12.0))
                        .bg(color(0xFEF2F2))
                        .border_1()
                        .border_color(color(0xFECACA))
                        .text_size(px(13.0))
                        .text_color(color(DANGER))
                        .child(err),
                )
            })
            .when_some(self.import_job.clone(), |d, job| {
                let pct = if job.total_tracks > 0 {
                    ((job.matched_tracks + job.failed_tracks) as f32 / job.total_tracks as f32)
                        .clamp(0.0, 1.0)
                } else if job.status == "completed" {
                    1.0
                } else {
                    0.15
                };
                d.child(
                    div()
                        .p(px(18.0))
                        .rounded(px(16.0))
                        .bg(color(BG_WHITE))
                        .border_1()
                        .border_color(color(BORDER_DEFAULT))
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_size(px(13.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(format!(
                                            "Importing from {} ({})",
                                            job.platform, job.status
                                        )),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(format!(
                                            "{} / {} matched",
                                            job.matched_tracks, job.total_tracks
                                        )),
                                ),
                        )
                        .child(
                            div()
                                .h(px(6.0))
                                .w_full()
                                .rounded_full()
                                .bg(color(BG_SUBTLE))
                                .overflow_hidden()
                                .child(
                                    div()
                                        .h_full()
                                        .w(gpui::relative(pct))
                                        .rounded_full()
                                        .bg(color(BRAND_PRIMARY)),
                                ),
                        )
                        .when_some(job.error, |d2, err| {
                            d2.child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(color(DANGER))
                                    .child(err),
                            )
                        }),
                )
            })
    }

    fn render_wrapped_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let periods: [(&'static str, &'static str); 5] = [
            ("7d", "7 Days"),
            ("30d", "30 Days"),
            ("90d", "90 Days"),
            ("1y", "1 Year"),
            ("all", "All Time"),
        ];

        div()
            .w_full()
            .max_w(px(1080.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            // Header + Period selector
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("LISTENING INSIGHTS"),
                            )
                            .child(
                                div()
                                    .text_size(px(28.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Your Loom Wrapped"),
                            ),
                    )
                    .child(
                        div()
                            .p(px(3.0))
                            .rounded(px(12.0))
                            .bg(color(BG_SUBTLE))
                            .border_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_row()
                            .gap(px(2.0))
                            .children(periods.into_iter().map(|(code, label)| {
                                let active = self.wrapped_period == code;
                                div()
                                    .id(ElementId::Name(format!("wrap-{code}").into()))
                                    .h(px(30.0))
                                    .px(px(12.0))
                                    .rounded(px(9.0))
                                    .bg(if active {
                                        color(BG_WHITE)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .when(active, |d| {
                                        d.shadow(vec![make_shadow(0x181512, 0.06, 1.0, 4.0)])
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.load_wrapped(code, cx);
                                    }))
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .font_weight(if active {
                                                gpui::FontWeight::SEMIBOLD
                                            } else {
                                                gpui::FontWeight::MEDIUM
                                            })
                                            .text_color(if active {
                                                color(TEXT_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            })
                                            .child(label),
                                    )
                            })),
                    ),
            )
            .child(if self.wrapped_loading {
                div()
                    .py(px(64.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.0))
                    .text_color(color(TEXT_MUTED))
                    .child("Calculating your listening stats...")
                    .into_any_element()
            } else if let Some(w) = &self.wrapped_data {
                let peak_str = w
                    .peak_listening_hour
                    .map(|h| format!("{h:02}:00"))
                    .unwrap_or_else(|| "—".to_string());
                let max_artist_plays = w
                    .top_artists
                    .first()
                    .map(|a| a.plays.max(1))
                    .unwrap_or(1);

                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    // 4 KPI Cards
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(14.0))
                            .children(
                                [
                                    ("Total Plays", format!("{}", w.total_plays)),
                                    ("Minutes Listened", format!("{} min", w.total_minutes)),
                                    ("Active Days", format!("{}", w.active_days_count)),
                                    ("Peak Hour", peak_str),
                                ]
                                .into_iter()
                                .map(|(label, val)| {
                                    div()
                                        .flex_1()
                                        .p(px(18.0))
                                        .rounded(px(16.0))
                                        .bg(color(BG_ALABASTER))
                                        .border_1()
                                        .border_color(color(BORDER_SUBTLE))
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(color(TEXT_MUTED))
                                                .child(label),
                                        )
                                        .child(
                                            div()
                                                .text_size(px(26.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(val),
                                        )
                                }),
                            ),
                    )
                    // 2-column Top Artists + Top Tracks
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(20.0))
                            // Top Artists
                            .child(
                                div()
                                    .flex_1()
                                    .p(px(20.0))
                                    .rounded(px(18.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(14.0))
                                    .child(
                                        div()
                                            .text_size(px(15.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Top Artists"),
                                    )
                                    .child(if w.top_artists.is_empty() {
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Play a few tracks to see your top artists.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(12.0))
                                            .children(w.top_artists.iter().take(6).map(|a| {
                                                let ratio =
                                                    (a.plays as f32 / max_artist_plays as f32)
                                                        .clamp(0.08, 1.0);
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(5.0))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .justify_between()
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child(a.name.clone()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(format!(
                                                                        "{} plays",
                                                                        a.plays
                                                                    )),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .h(px(6.0))
                                                            .w_full()
                                                            .rounded_full()
                                                            .bg(color(BG_SUBTLE))
                                                            .overflow_hidden()
                                                            .child(
                                                                div()
                                                                    .h_full()
                                                                    .w(gpui::relative(ratio))
                                                                    .rounded_full()
                                                                    .bg(color(BRAND_PRIMARY)),
                                                            ),
                                                    )
                                            }))
                                            .into_any_element()
                                    }),
                            )
                            // Top Tracks
                            .child(
                                div()
                                    .flex_1()
                                    .p(px(20.0))
                                    .rounded(px(18.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .text_size(px(15.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Top Tracks"),
                                    )
                                    .child(if w.top_tracks.is_empty() {
                                        div()
                                            .text_size(px(13.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Your most played tracks will appear here.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .children(w.top_tracks.iter().take(6).enumerate().map(
                                                |(i, t)| {
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(10.0))
                                                        .child(
                                                            div()
                                                                .w(px(18.0))
                                                                .text_size(px(12.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(BRAND_PRIMARY))
                                                                .child(format!("{}", i + 1)),
                                                        )
                                                        .child(self.render_cover(
                                                            t.cover_url.as_deref(),
                                                            38.0,
                                                            8.0,
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .overflow_hidden()
                                                                .child(t.title.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(12.0))
                                                                .text_color(color(TEXT_MUTED))
                                                                .child(format!("{} plays", t.plays)),
                                                        )
                                                },
                                            ))
                                            .into_any_element()
                                    }),
                            ),
                    )
                    .into_any_element()
            } else {
                div()
                    .py(px(48.0))
                    .text_size(px(14.0))
                    .text_color(color(TEXT_MUTED))
                    .child("No Wrapped data yet.")
                    .into_any_element()
            })
    }

    fn render_settings_tab(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let email = self
            .user
            .email
            .clone()
            .unwrap_or_else(|| "No email linked".to_string());
        let qualities = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
        let sections: [(SettingsSection, &str, &str); 4] = [
            (SettingsSection::Account, "Account", "icons/settings.svg"),
            (SettingsSection::Playback, "Playback", "icons/play.svg"),
            (
                SettingsSection::Integrations,
                "Integrations",
                "icons/sliders.svg",
            ),
            (SettingsSection::Devices, "Devices", "icons/devices.svg"),
        ];

        div()
            .w_full()
            .max_w(px(1020.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(28.0))
            // Left Clean Neutral Section Sidebar
            .child(
                div()
                    .w(px(220.0))
                    .flex_shrink_0()
                    .p(px(12.0))
                    .rounded(px(18.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(TEXT_MUTED))
                            .child("SETTINGS"),
                    )
                    .children(sections.into_iter().map(|(sec, label, icon)| {
                        let active = self.settings_section == sec;
                        div()
                            .id(ElementId::Name(format!("set-nav-{label}").into()))
                            .h(px(36.0))
                            .px(px(10.0))
                            .rounded(px(10.0))
                            .bg(if active {
                                color(BG_WHITE)
                            } else {
                                color_alpha(0x00000000)
                            })
                            .when(active, |d| {
                                d.shadow(vec![make_shadow(0x111114, 0.06, 1.0, 4.0)])
                            })
                            .hover(|s| {
                                if active {
                                    s.bg(color(BG_WHITE))
                                } else {
                                    s.bg(color(BG_SUBTLE))
                                }
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(9.0))
                            .cursor_pointer()
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.settings_section = sec;
                                cx.notify();
                            }))
                            .child(svg().path(icon).size(px(13.0)).text_color(if active {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_MUTED)
                            }))
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(if active {
                                        gpui::FontWeight::SEMIBOLD
                                    } else {
                                        gpui::FontWeight::MEDIUM
                                    })
                                    .text_color(if active {
                                        color(TEXT_PRIMARY)
                                    } else {
                                        color(TEXT_SECONDARY)
                                    })
                                    .child(label),
                            )
                    }))
                    .child(
                        div()
                            .mt(px(12.0))
                            .pt(px(12.0))
                            .border_t_1()
                            .border_color(color(BORDER_SUBTLE))
                            .child(
                                self.render_domed_secondary_btn(
                                    "settings-sidebar-signout",
                                    "Sign out",
                                    None,
                                )
                                .w_full()
                                .on_click(cx.listener(|_this, _ev, _win, cx| {
                                    cx.emit(HomeViewEvent::SignOut);
                                })),
                            ),
                    ),
            )
            // Right Pure-White Settings Panel
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(22.0))
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child(match self.settings_section {
                                SettingsSection::Account => "Account",
                                SettingsSection::Playback => "Playback",
                                SettingsSection::Integrations => "Integrations",
                                SettingsSection::Devices => "Devices",
                            }),
                    )
            // Profile Card
            .child(
                div()
                    .p(px(22.0))
                    .rounded(px(18.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(16.0))
                            .child(self.render_user_avatar(62.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .text_size(px(17.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(
                                                self.user
                                                    .display_name
                                                    .clone()
                                                    .unwrap_or_else(|| self.user.username.clone()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child(format!("@{} • {}", self.user.username, email)),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(14.0))
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_SECONDARY))
                                            .child("Display Name"),
                                    )
                                    .child(self.settings_display_name.clone()),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_SECONDARY))
                                            .child("Username"),
                                    )
                                    .child(self.settings_username.clone()),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_SECONDARY))
                                    .child("Bio"),
                            )
                            .child(self.settings_bio.clone()),
                    )
                    // Public profile + Audio quality
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .pt(px(4.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Public Profile"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Allow friends to discover your profile and public playlists."),
                                    ),
                            )
                            .child(
                                div()
                                    .id("settings-toggle-public")
                                    .w(px(44.0))
                                    .h(px(24.0))
                                    .p(px(2.0))
                                    .rounded_full()
                                    .bg(if self.settings_is_public {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(0xD6CFC7)
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_end()
                                    .when(!self.settings_is_public, |d| d.justify_start())
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.settings_is_public = !this.settings_is_public;
                                        cx.notify();
                                    }))
                                    .child(
                                        div()
                                            .size(px(20.0))
                                            .rounded_full()
                                            .bg(color(BG_WHITE))
                                            .shadow(vec![make_shadow(0x181512, 0.14, 1.0, 3.0)]),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Audio Quality"),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Preferred streaming bitrate across devices."),
                                    ),
                            )
                            .child(
                                div()
                                    .p(px(3.0))
                                    .rounded(px(10.0))
                                    .bg(color(BG_SUBTLE))
                                    .flex()
                                    .flex_row()
                                    .gap(px(2.0))
                                    .children(qualities.into_iter().map(|(val, label)| {
                                        let active = self.settings_audio_quality == val;
                                        div()
                                            .id(ElementId::Name(format!("qual-{val}").into()))
                                            .h(px(28.0))
                                            .px(px(12.0))
                                            .rounded(px(8.0))
                                            .bg(if active {
                                                color(BG_WHITE)
                                            } else {
                                                color_alpha(0x00000000)
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.settings_audio_quality = val.to_string();
                                                cx.notify();
                                            }))
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(if active {
                                                        gpui::FontWeight::SEMIBOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .text_color(if active {
                                                        color(TEXT_PRIMARY)
                                                    } else {
                                                        color(TEXT_SECONDARY)
                                                    })
                                                    .child(label),
                                            )
                                    })),
                            ),
                    )
                    .child(
                        div()
                            .pt(px(4.0))
                            .flex()
                            .justify_end()
                            .child(
                                self.render_domed_primary_btn(
                                    "settings-save-btn",
                                    if self.settings_saving {
                                        "Saving..."
                                    } else {
                                        "Save Changes"
                                    },
                                    Some("icons/check.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.save_settings(cx);
                                })),
                            ),
                    ),
            )
            // Connected Accounts & Devices
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex_1()
                            .p(px(18.0))
                            .rounded(px(16.0))
                            .bg(color(BG_ALABASTER))
                            .border_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Connected Accounts"),
                            )
                            // YouTube Music Playback Connection (ANDROID_VR + TVHTML5 OAuth2)
                            .child(
                                div()
                                    .p(px(12.0))
                                    .rounded(px(12.0))
                                    .bg(color(BG_WHITE))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("YouTube Music"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(11.5))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(if self.yt_connected {
                                                                "Connected — reliable VR/TV audio"
                                                            } else {
                                                                "Optional — boosts stream reliability"
                                                            }),
                                                    ),
                                            )
                                            .child(if self.yt_connected {
                                                self.render_domed_secondary_btn(
                                                    "yt-disconnect-btn",
                                                    "Disconnect",
                                                    None,
                                                )
                                                .h(px(30.0))
                                                .px(px(10.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.disconnect_youtube(cx);
                                                }))
                                                .into_any_element()
                                            } else {
                                                self.render_domed_primary_btn(
                                                    "yt-connect-btn",
                                                    if self.yt_auth_loading {
                                                        "Starting..."
                                                    } else {
                                                        "Connect"
                                                    },
                                                    None,
                                                )
                                                .h(px(30.0))
                                                .px(px(12.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.start_youtube_connect(cx);
                                                }))
                                                .into_any_element()
                                            }),
                                    )
                                    .when_some(self.yt_auth_challenge.clone(), |d, ch| {
                                        let url_open = ch.verification_url.clone();
                                        d.child(
                                            div()
                                                .p(px(10.0))
                                                .rounded(px(10.0))
                                                .bg(color(BRAND_TINT))
                                                .border_1()
                                                .border_color(color(BRAND_PEACH))
                                                .flex()
                                                .flex_col()
                                                .gap(px(6.0))
                                                .child(
                                                    div()
                                                        .text_size(px(11.5))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child(format!(
                                                            "Enter this code at {}:",
                                                            ch.verification_url
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .justify_between()
                                                        .child(
                                                            div()
                                                                .text_size(px(18.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(color(BRAND_PRIMARY))
                                                                .child(ch.user_code.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .id("yt-reopen-browser")
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(BRAND_PRIMARY))
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |_this, _ev, _win, _cx| {
                                                                        let _ = api::open_system_browser(
                                                                            &url_open,
                                                                        );
                                                                    },
                                                                ))
                                                                .child("Open page →"),
                                                        ),
                                                ),
                                        )
                                    }),
                            )
                            .child(if self.oauth_accounts.is_empty() {
                                div()
                                    .text_size(px(12.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child("Signed in with Email & Password.")
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .children(self.oauth_accounts.iter().map(|acc| {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(acc.provider.to_uppercase()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .text_color(color(TEXT_MUTED))
                                                    .child(
                                                        acc.email
                                                            .clone()
                                                            .unwrap_or_else(|| "Linked".into()),
                                                    ),
                                            )
                                    }))
                                    .into_any_element()
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .p(px(18.0))
                            .rounded(px(16.0))
                            .bg(color(BG_ALABASTER))
                            .border_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .text_size(px(14.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Loom Connect Devices"),
                            )
                            .child(if self.connect_devices.is_empty() {
                                div()
                                    .text_size(px(12.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child("This Desktop (Ready)")
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(8.0))
                                    .children(self.connect_devices.iter().map(|dev| {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(dev.device_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .text_color(if dev.is_active {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_MUTED)
                                                    })
                                                    .child(if dev.is_active {
                                                        "Active".to_string()
                                                    } else {
                                                        dev.device_type.clone()
                                                    }),
                                            )
                                    }))
                                    .into_any_element()
                            }),
                    ),
            )
            // Sign out
            .child(
                div()
                    .flex()
                    .justify_between()
                    .items_center()
                    .pt(px(6.0))
                    .child(
                        div()
                            .text_size(px(12.5))
                            .text_color(color(TEXT_MUTED))
                            .child("Loom Desktop • Connected to api.nordicproject.tech"),
                    )
                    .child(
                        self.render_domed_secondary_btn("settings-signout", "Sign out", None)
                            .on_click(cx.listener(|_this, _ev, _win, cx| {
                                cx.emit(HomeViewEvent::SignOut);
                            })),
                    ),
            ))
    }

    /// Smooth 60fps progressive two-color syllable lyrics overlay (opened from the player bar only!)
    fn render_lyrics_overlay(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(track) = self.current_track.clone() else {
            return div()
                .size_full()
                .bg(color(BG_ALABASTER))
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(15.0))
                .text_color(color(TEXT_MUTED))
                .child("Play a track to view live lyrics.")
                .into_any_element();
        };

        let is_liked = self.liked_ids.contains(&track.id);
        let track_like = track.clone();
        let pos_ms = self.position_ms as i64;
        let dur_ms = track.duration_ms.max(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);

        div()
            .size_full()
            .bg(linear_gradient(
                145.0,
                linear_color_stop(color(0x161419), 0.0),
                linear_color_stop(color(0x21191C), 1.0),
            ))
            .flex()
            .flex_col()
            // Clean Theater Top Bar
            .child(
                div()
                    .h(px(52.0))
                    .w_full()
                    .px(px(20.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                svg()
                                    .path("icons/loom-white.svg")
                                    .size(px(20.0))
                                    .text_color(color(BRAND_PRIMARY)),
                            )
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color_alpha(0xFFFFFFCC))
                                    .child("Loom Lyrics"),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(
                        div()
                            .id("lyrics-close-btn")
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(9.0))
                            .bg(color_alpha(0xFFFFFF16))
                            .hover(|s| s.bg(color_alpha(0xFFFFFF28)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.lyrics_open = false;
                                cx.notify();
                            }))
                            .child(
                                svg()
                                    .path("icons/close.svg")
                                    .size(px(13.0))
                                    .text_color(color(TEXT_ON_BRAND)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(TEXT_ON_BRAND))
                                    .child("Close"),
                            ),
                    ),
            )
            // Main Theater Split
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .px(px(56.0))
                    .pb(px(36.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(64.0))
                    // Left: Large Album Art + Track Meta + Integrated Player Controls
                    .child(
                        div()
                            .w(px(308.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_col()
                            .gap(px(18.0))
                            .child(
                                div()
                                    .rounded(px(22.0))
                                    .shadow(vec![make_shadow(0x000000, 0.45, 18.0, 48.0)])
                                    .child(self.render_cover(
                                        track.cover_url.as_deref(),
                                        300.0,
                                        22.0,
                                    )),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(3.0))
                                            .child(
                                                div()
                                                    .text_size(px(19.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(color(TEXT_ON_BRAND))
                                                    .overflow_hidden()
                                                    .child(track.title.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .text_color(color_alpha(0xFFFFFF99))
                                                    .overflow_hidden()
                                                    .child(track.artist_line()),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("lyrics-like-btn")
                                            .size(px(36.0))
                                            .rounded(px(10.0))
                                            .bg(color_alpha(0xFFFFFF12))
                                            .hover(|s| s.bg(color_alpha(0xFFFFFF24)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.toggle_like(track_like.clone(), cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/heart.svg")
                                                    .size(px(16.0))
                                                    .text_color(if is_liked {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color_alpha(0xFFFFFFAA)
                                                    }),
                                            ),
                                    ),
                            )
                            // Integrated Seek Bar
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(6.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .on_children_prepainted({
                                                let entity = cx.entity().clone();
                                                move |bounds_list, _win, cx| {
                                                    if let Some(b) = bounds_list.first().copied() {
                                                        entity.update(cx, |this, _| {
                                                            this.seek_bounds = Some(b);
                                                        });
                                                    }
                                                }
                                            })
                                            .child(
                                                div()
                                                    .id("lyrics-seek-track")
                                                    .h(px(16.0))
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_mouse_down(
                                                        MouseButton::Left,
                                                        cx.listener(
                                                            |this, ev: &MouseDownEvent, _win, cx| {
                                                                this.seeking = true;
                                                                this.seek_from_mouse_x(
                                                                    ev.position.x,
                                                                    cx,
                                                                );
                                                            },
                                                        ),
                                                    )
                                                    .child(
                                                        div()
                                                            .relative()
                                                            .h(px(4.5))
                                                            .w_full()
                                                            .rounded_full()
                                                            .bg(color_alpha(0xFFFFFF24))
                                                            .child(
                                                                div()
                                                                    .h_full()
                                                                    .w(gpui::relative(progress))
                                                                    .rounded_full()
                                                                    .bg(color(TEXT_ON_BRAND)),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .justify_between()
                                            .text_size(px(11.0))
                                            .text_color(color_alpha(0xFFFFFF77))
                                            .child(api::format_ms(self.position_ms))
                                            .child(api::format_ms(dur_ms)),
                                    ),
                            )
                            // Integrated Playback Controls
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(20.0))
                                    .child(
                                        div()
                                            .id("lyr-prev")
                                            .size(px(36.0))
                                            .rounded(px(10.0))
                                            .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.play_prev(cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/prev.svg")
                                                    .size(px(18.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("lyr-play")
                                            .size(px(46.0))
                                            .rounded(px(15.0))
                                            .bg(color(BRAND_PRIMARY))
                                            .hover(|s| s.bg(color(BRAND_HOVER)))
                                            .shadow(vec![make_shadow(
                                                BRAND_PRIMARY,
                                                0.40,
                                                6.0,
                                                18.0,
                                            )])
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                if this.is_playing {
                                                    this.audio.pause();
                                                    this.is_playing = false;
                                                } else if this.audio.has_track() {
                                                    this.audio.play();
                                                    this.is_playing = true;
                                                    this.last_tick = Instant::now();
                                                }
                                                cx.notify();
                                            }))
                                            .child(
                                                svg()
                                                    .path(if self.is_playing {
                                                        "icons/pause.svg"
                                                    } else {
                                                        "icons/play.svg"
                                                    })
                                                    .size(px(18.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("lyr-next")
                                            .size(px(36.0))
                                            .rounded(px(10.0))
                                            .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.play_next(cx);
                                            }))
                                            .child(
                                                svg()
                                                    .path("icons/next.svg")
                                                    .size(px(18.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    ),
                            ),
                    )
                    // Right: Progressive 60fps Two-Color Sweep Lyrics
                    .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .overflow_hidden()
                    .child(if self.lyrics_loading {
                        div()
                            .text_size(px(16.0))
                            .text_color(color(TEXT_MUTED))
                            .child("Loading synced lyrics...")
                            .into_any_element()
                    } else if let Some(lyrics) = &self.current_lyrics {
                        let effective_ms = (pos_ms + lyrics.offset_ms).max(0) as u64;
                        if !lyrics.synced_lines.is_empty() {
                            let active_idx = lyrics
                                .synced_lines
                                .iter()
                                .rposition(|l| effective_ms >= l.start_ms)
                                .unwrap_or(0);
                            let start = active_idx.saturating_sub(2);
                            let end = (active_idx + 6).min(lyrics.synced_lines.len());

                            div()
                                .flex()
                                .flex_col()
                                .gap(px(22.0))
                                .children((start..end).map(|line_idx| {
                                    let line = &lyrics.synced_lines[line_idx];
                                    let is_active = line_idx == active_idx;
                                    let is_past = line_idx < active_idx;
                                    let jump_ms = line.start_ms;

                                    if line.is_instrumental {
                                        let line_end = line.end_ms.unwrap_or(line.start_ms + 4000);
                                        let span = line_end.saturating_sub(line.start_ms).max(1) as f32;
                                        let p = if is_active {
                                            ((effective_ms.saturating_sub(line.start_ms)) as f32 / span)
                                                .clamp(0.0, 1.0)
                                        } else if is_past {
                                            1.0
                                        } else {
                                            0.0
                                        };
                                        return div()
                                            .id(ElementId::Name(format!("lyr-line-{line_idx}").into()))
                                            .py(px(6.0))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(12.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.position_ms = jump_ms;
                                                this.audio.seek(jump_ms);
                                                this.last_tick = Instant::now();
                                                cx.notify();
                                            }))
                                            .children((0..3).map(|dot| {
                                                let dot_t = ((p * 3.2) - (dot as f32)).clamp(0.0, 1.0);
                                                let sz = if is_active {
                                                    9.0 + 4.0 * dot_t
                                                } else {
                                                    7.0
                                                };
                                                div()
                                                    .size(px(sz))
                                                    .rounded_full()
                                                    .bg(lerp_rgb(0x4A4854, BRAND_PRIMARY, dot_t))
                                            }))
                                            .into_any_element();
                                    }

                                    // Active line: smooth progressive character-by-character color sweep!
                                    if is_active && !line.words.is_empty() {
                                        return div()
                                            .id(ElementId::Name(format!("lyr-line-{line_idx}").into()))
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_baseline()
                                            .gap_x(px(8.0))
                                            .gap_y(px(4.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.position_ms = jump_ms;
                                                this.audio.seek(jump_ms);
                                                this.last_tick = Instant::now();
                                                cx.notify();
                                            }))
                                            .children(line.words.iter().map(|word| {
                                                if !word.syllables.is_empty() {
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .children(word.syllables.iter().map(|syl| {
                                                            let span = syl
                                                                .end_ms
                                                                .saturating_sub(syl.start_ms)
                                                                .max(1)
                                                                as f32;
                                                            let raw_p = if effective_ms <= syl.start_ms {
                                                                0.0
                                                            } else if effective_ms >= syl.end_ms {
                                                                1.0
                                                            } else {
                                                                (effective_ms - syl.start_ms) as f32
                                                                    / span
                                                            };
                                                            // Smooth cubic ease for fluid sweep
                                                            let p = raw_p * raw_p * (3.0 - 2.0 * raw_p);
                                                            let chars: Vec<char> =
                                                                syl.text.chars().collect();
                                                            let n = chars.len().max(1) as f32;

                                                            div()
                                                                .flex()
                                                                .flex_row()
                                                                .children(
                                                                    chars.into_iter().enumerate().map(
                                                                        |(ci, ch)| {
                                                                            let ct = ((p * (n + 1.6))
                                                                                - (ci as f32))
                                                                                .clamp(0.0, 1.0);
                                                                            div()
                                                                                .text_size(px(33.0))
                                                                                .font_weight(
                                                                                    gpui::FontWeight::BOLD,
                                                                                )
                                                                                .text_color(lerp_rgb(
                                                                                    0x6A6874,
                                                                                    0xFFFFFF,
                                                                                    ct,
                                                                                ))
                                                                                .child(ch.to_string())
                                                                        },
                                                                    ),
                                                                )
                                                        }))
                                                        .into_any_element()
                                                } else {
                                                    let span = word
                                                        .end_ms
                                                        .saturating_sub(word.start_ms)
                                                        .max(1)
                                                        as f32;
                                                    let raw_p = if effective_ms <= word.start_ms {
                                                        0.0
                                                    } else if effective_ms >= word.end_ms {
                                                        1.0
                                                    } else {
                                                        (effective_ms - word.start_ms) as f32 / span
                                                    };
                                                    let p = raw_p * raw_p * (3.0 - 2.0 * raw_p);
                                                    let chars: Vec<char> =
                                                        word.text.chars().collect();
                                                    let n = chars.len().max(1) as f32;
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .children(chars.into_iter().enumerate().map(
                                                            |(ci, ch)| {
                                                                let ct = ((p * (n + 1.6))
                                                                    - (ci as f32))
                                                                    .clamp(0.0, 1.0);
                                                                div()
                                                                    .text_size(px(33.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(lerp_rgb(
                                                                        0x6A6874,
                                                                        0xFFFFFF,
                                                                        ct,
                                                                    ))
                                                                    .child(ch.to_string())
                                                            },
                                                        ))
                                                        .into_any_element()
                                                }
                                            }))
                                            .into_any_element();
                                    }

                                    // Active line without word timings OR past / upcoming line
                                    div()
                                        .id(ElementId::Name(format!("lyr-line-{line_idx}").into()))
                                        .text_size(if is_active { px(33.0) } else { px(24.0) })
                                        .font_weight(if is_active {
                                            gpui::FontWeight::BOLD
                                        } else {
                                            gpui::FontWeight::SEMIBOLD
                                        })
                                        .text_color(if is_active {
                                            color(0xFFFFFF)
                                        } else if is_past {
                                            color(0x74727E)
                                        } else {
                                            color(0x52505C)
                                        })
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.position_ms = jump_ms;
                                            this.last_tick = Instant::now();
                                            cx.notify();
                                        }))
                                        .child(line.text.clone())
                                        .into_any_element()
                                }))
                                .into_any_element()
                        } else if let Some(plain) = &lyrics.plain_text {
                            div()
                                .id("lyrics-plain-scroll")
                                .h_full()
                                .overflow_y_scroll()
                                .text_size(px(18.0))
                                .line_height(px(32.0))
                                .text_color(color_alpha(0xFFFFFFCC))
                                .child(plain.clone())
                                .into_any_element()
                        } else {
                            div()
                                .text_size(px(16.0))
                                .text_color(color_alpha(0xFFFFFF88))
                                .child("No lyrics available for this track.")
                                .into_any_element()
                        }
                    } else {
                        div()
                            .text_size(px(16.0))
                            .text_color(color_alpha(0xFFFFFF88))
                            .child(
                                self.lyrics_error
                                    .clone()
                                    .unwrap_or_else(|| "Lyrics unavailable for this track.".into()),
                            )
                            .into_any_element()
                    }),
            ))
            .into_any_element()
    }

    fn render_player_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let track = self.current_track.clone();
        let dur_ms = track.as_ref().map(|t| t.duration_ms.max(1)).unwrap_or(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let vol_ratio = if self.muted { 0.0 } else { self.volume };
        let is_liked = track
            .as_ref()
            .map(|t| self.liked_ids.contains(&t.id))
            .unwrap_or(false);

        div()
            .h(px(84.0))
            .w_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .border_t_1()
            .border_color(color(BORDER_SUBTLE))
            .shadow(vec![make_shadow(0x181512, 0.05, -4.0, 16.0)])
            .px(px(20.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            // Left: Track Cover (click -> Lyrics) + Title/Artist + Like
            .child(
                div()
                    .w(px(300.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("player-cover-btn")
                            .rounded(px(11.0))
                            .cursor_pointer()
                            .shadow(vec![make_shadow(0x181512, 0.10, 2.0, 8.0)])
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                if this.current_track.is_some() {
                                    this.lyrics_open = !this.lyrics_open;
                                    cx.notify();
                                }
                            }))
                            .child(self.render_cover(
                                track.as_ref().and_then(|t| t.cover_url.as_deref()),
                                48.0,
                                11.0,
                            )),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .overflow_hidden()
                                    .child(
                                        track
                                            .as_ref()
                                            .map(|t| t.title.clone())
                                            .unwrap_or_else(|| "Nothing playing".into()),
                                    ),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(color(TEXT_MUTED))
                                    .overflow_hidden()
                                    .child(
                                        track
                                            .as_ref()
                                            .map(|t| t.artist_line())
                                            .unwrap_or_else(|| "Pick a track to start".into()),
                                    ),
                            ),
                    )
                    .when_some(track.clone(), |d, t_like| {
                        d.child(
                            div()
                                .id("player-like")
                                .size(px(32.0))
                                .rounded(px(9.0))
                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.toggle_like(t_like.clone(), cx);
                                }))
                                .child(svg().path("icons/heart.svg").size(px(15.0)).text_color(
                                    if is_liked {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(TEXT_MUTED)
                                    },
                                )),
                        )
                    }),
            )
            // Center: Controls + Interactive Seek Bar
            .child(
                div()
                    .flex_1()
                    .max_w(px(520.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(14.0))
                            .child(
                                div()
                                    .id("player-shuffle")
                                    .size(px(30.0))
                                    .rounded(px(8.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.shuffle = !this.shuffle;
                                        cx.notify();
                                    }))
                                    .child(svg().path("icons/shuffle.svg").size(px(14.0)).text_color(
                                        if self.shuffle {
                                            color(BRAND_PRIMARY)
                                        } else {
                                            color(TEXT_MUTED)
                                        },
                                    )),
                            )
                            .child(
                                div()
                                    .id("player-prev")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.play_prev(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/prev.svg")
                                            .size(px(16.0))
                                            .text_color(color(TEXT_PRIMARY)),
                                    ),
                            )
                            // Domed 3D Squircle Play/Pause
                            .child(
                                div()
                                    .id("player-play-pause")
                                    .size(px(38.0))
                                    .rounded(px(12.0))
                                    .bg(linear_gradient(
                                        180.0,
                                        linear_color_stop(color(0xF6966F), 0.0),
                                        linear_color_stop(color(BRAND_PRIMARY), 1.0),
                                    ))
                                    .border_1()
                                    .border_color(color(0xD8683C))
                                    .shadow(vec![
                                        make_inset_shadow(0xFFFFFF, 0.35, 1.5, 2.5),
                                        make_shadow(BRAND_PRIMARY, 0.30, 3.0, 10.0),
                                    ])
                                    .hover(|s| {
                                        s.bg(linear_gradient(
                                            180.0,
                                            linear_color_stop(color(0xF8A17D), 0.0),
                                            linear_color_stop(color(BRAND_HOVER), 1.0),
                                        ))
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.audio_loading {
                                            return;
                                        }
                                        if let Some(cur) = this.current_track.clone() {
                                            if !this.audio.has_track() {
                                                this.play_track(cur, None, cx);
                                            } else if this.is_playing {
                                                this.audio.pause();
                                                this.is_playing = false;
                                                cx.notify();
                                            } else {
                                                this.audio.play();
                                                this.is_playing = true;
                                                this.last_tick = Instant::now();
                                                cx.notify();
                                            }
                                        }
                                    }))
                                    .child(if self.audio_loading {
                                        div()
                                            .text_size(px(13.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_ON_BRAND))
                                            .child("•••")
                                            .into_any_element()
                                    } else {
                                        svg()
                                            .path(if self.is_playing {
                                                "icons/pause.svg"
                                            } else {
                                                "icons/play.svg"
                                            })
                                            .size(px(15.0))
                                            .text_color(color(TEXT_ON_BRAND))
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .id("player-next")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.play_next(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/next.svg")
                                            .size(px(16.0))
                                            .text_color(color(TEXT_PRIMARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-repeat")
                                    .size(px(30.0))
                                    .rounded(px(8.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.repeat = !this.repeat;
                                        cx.notify();
                                    }))
                                    .child(svg().path("icons/repeat.svg").size(px(14.0)).text_color(
                                        if self.repeat {
                                            color(BRAND_PRIMARY)
                                        } else {
                                            color(TEXT_MUTED)
                                        },
                                    )),
                            ),
                    )
                    // Interactive Seek Bar
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .w(px(38.0))
                                    .text_size(px(11.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child(api::format_ms(self.position_ms)),
                            )
                            .child(
                                div()
                                    .flex_1()
                                    .on_children_prepainted({
                                        let entity = cx.entity().clone();
                                        move |bounds_list, _win, cx| {
                                            if let Some(b) = bounds_list.first().copied() {
                                                entity.update(cx, |this, _| {
                                                    this.seek_bounds = Some(b);
                                                });
                                            }
                                        }
                                    })
                                    .child(
                                        div()
                                            .id("player-seek-track")
                                            .h(px(18.0))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(|this, ev: &MouseDownEvent, _win, cx| {
                                                    this.seeking = true;
                                                    this.seek_from_mouse_x(ev.position.x, cx);
                                                }),
                                            )
                                            .child(
                                                div()
                                                    .relative()
                                                    .h(px(5.0))
                                                    .w_full()
                                                    .rounded_full()
                                                    .bg(color(BG_SUBTLE))
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(gpui::relative(progress))
                                                            .rounded_full()
                                                            .bg(color(BRAND_PRIMARY)),
                                                    )
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top(px(-3.5))
                                                            .left(gpui::relative(progress))
                                                            .ml(px(-6.0))
                                                            .size(px(12.0))
                                                            .rounded_full()
                                                            .bg(color(BG_WHITE))
                                                            .border_2()
                                                            .border_color(color(BRAND_PRIMARY))
                                                            .shadow(vec![make_shadow(
                                                                BRAND_PRIMARY,
                                                                0.30,
                                                                1.0,
                                                                4.0,
                                                            )]),
                                                    ),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(38.0))
                                    .flex()
                                    .justify_end()
                                    .text_size(px(11.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child(if track.is_some() {
                                        api::format_ms(dur_ms)
                                    } else {
                                        "00:00".to_string()
                                    }),
                            ),
                    ),
            )
            // Right: Lyrics Toggle + Volume Slider
            .child(
                div()
                    .w(px(300.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("player-lyrics-toggle")
                            .h(px(32.0))
                            .px(px(11.0))
                            .rounded(px(10.0))
                            .bg(if self.lyrics_open {
                                color(BRAND_TINT)
                            } else {
                                color(BG_ALABASTER)
                            })
                            .border_1()
                            .border_color(if self.lyrics_open {
                                color(BRAND_PEACH)
                            } else {
                                color(BORDER_SUBTLE)
                            })
                            .hover(|s| s.bg(color(BG_SUBTLE)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.lyrics_open = !this.lyrics_open;
                                cx.notify();
                            }))
                            .child(svg().path("icons/lyrics.svg").size(px(13.0)).text_color(
                                if self.lyrics_open {
                                    color(BRAND_PRIMARY)
                                } else {
                                    color(TEXT_SECONDARY)
                                },
                            ))
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(if self.lyrics_open {
                                        color(BRAND_PRIMARY)
                                    } else {
                                        color(TEXT_SECONDARY)
                                    })
                                    .child("Lyrics"),
                            ),
                    )
                    .child(
                        div()
                            .id("player-mute-btn")
                            .size(px(30.0))
                            .rounded(px(8.0))
                            .hover(|s| s.bg(color(BG_SUBTLE)))
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.toggle_mute(cx);
                            }))
                            .child(
                                svg()
                                    .path(if vol_ratio <= 0.005 {
                                        "icons/volume-mute.svg"
                                    } else {
                                        "icons/volume.svg"
                                    })
                                    .size(px(15.0))
                                    .text_color(color(TEXT_SECONDARY)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(96.0))
                            .on_children_prepainted({
                                let entity = cx.entity().clone();
                                move |bounds_list, _win, cx| {
                                    if let Some(b) = bounds_list.first().copied() {
                                        entity.update(cx, |this, _| {
                                            this.volume_bounds = Some(b);
                                        });
                                    }
                                }
                            })
                            .child(
                                div()
                                    .id("player-vol-track")
                                    .h(px(18.0))
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|this, ev: &MouseDownEvent, _win, cx| {
                                            this.dragging_volume = true;
                                            this.volume_from_mouse_x(ev.position.x, cx);
                                        }),
                                    )
                                    .child(
                                        div()
                                            .relative()
                                            .h(px(4.5))
                                            .w_full()
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(gpui::relative(vol_ratio))
                                                    .rounded_full()
                                                    .bg(color(TEXT_PRIMARY)),
                                            )
                                            .child(
                                                div()
                                                    .absolute()
                                                    .top(px(-3.5))
                                                    .left(gpui::relative(vol_ratio))
                                                    .ml(px(-5.5))
                                                    .size(px(11.0))
                                                    .rounded_full()
                                                    .bg(color(BG_WHITE))
                                                    .border_2()
                                                    .border_color(color(TEXT_PRIMARY)),
                                            ),
                                    ),
                            ),
                    ),
            )
    }
}

impl Render for HomeView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .bg(color(BG_WHITE))
            .flex()
            .flex_col()
            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _win, cx| {
                if this.seeking {
                    this.seek_from_mouse_x(ev.position.x, cx);
                }
                if this.dragging_volume {
                    this.volume_from_mouse_x(ev.position.x, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    if this.seeking || this.dragging_volume {
                        this.seeking = false;
                        this.dragging_volume = false;
                        cx.notify();
                    }
                }),
            )
            // Full-bleed Theater Lyrics OR Standard Pure-White Studio Shell
            .child(if self.lyrics_open {
                div()
                    .size_full()
                    .child(self.render_lyrics_overlay(cx))
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(color(BG_WHITE))
                    // Unified 56px Top Bar (100% clickable, pixel-aligned)
                    .child(self.render_top_bar(cx))
                    // Scrollable Pure-White Main Body (properly top-aligned, zero clipping!)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("main-content-scroll")
                                    .size_full()
                                    .overflow_y_scroll()
                                    .bg(color(BG_WHITE))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .flex_shrink_0()
                                            .child(match self.active_tab {
                                                NavTab::Home => {
                                                    self.render_home_tab(cx).into_any_element()
                                                }
                                                NavTab::Search => {
                                                    self.render_search_tab(cx).into_any_element()
                                                }
                                                NavTab::Library => {
                                                    self.render_library_tab(cx).into_any_element()
                                                }
                                                NavTab::Wrapped => {
                                                    self.render_wrapped_tab(cx).into_any_element()
                                                }
                                                NavTab::Settings => {
                                                    self.render_settings_tab(cx).into_any_element()
                                                }
                                            }),
                                    ),
                            ),
                    )
                    // Bottom Studio Player Bar
                    .child(self.render_player_bar(cx))
                    .into_any_element()
            })
            // Floating Toast notification
            .when_some(self.toast.clone(), |d, (msg, is_err)| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(96.0))
                        .right(px(24.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .rounded(px(12.0))
                        .bg(if is_err {
                            color(DANGER)
                        } else {
                            color(TEXT_PRIMARY)
                        })
                        .shadow(vec![make_shadow(0x181512, 0.22, 6.0, 18.0)])
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(8.0))
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(if is_err {
                                    color(TEXT_ON_BRAND)
                                } else {
                                    color(SUCCESS)
                                }),
                        )
                        .child(
                            div()
                                .text_size(px(13.0))
                                .font_weight(gpui::FontWeight::MEDIUM)
                                .text_color(color(TEXT_ON_BRAND))
                                .child(msg),
                        ),
                )
            })
    }
}
