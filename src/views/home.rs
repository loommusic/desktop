use gpui::{
    Animation, AnimationExt, AppContext, Bounds, Context, ElementId, Entity, EventEmitter, Image,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement, Pixels, Render, SpringAnimation, SpringConfig,
    StatefulInteractiveElement, Styled, StyledImage, Window, WindowControlArea, div, img,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, px, svg,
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
use crate::theme::{
    BG_ALABASTER, BG_HOVER, BG_SUBTLE, BG_WHITE, BORDER_DEFAULT, BORDER_SUBTLE, BRAND_HOVER,
    BRAND_PEACH, BRAND_PRIMARY, BRAND_TINT, DANGER, SUCCESS, TEXT_MUTED, TEXT_ON_BRAND,
    TEXT_PRIMARY, TEXT_SECONDARY, color, color_alpha, make_inset_shadow, make_shadow,
};
use crate::youtube::{self, DeviceAuthChallenge};

#[derive(Clone)]
struct AmbientScene {
    base_rgb: u32,
    orbs: Vec<Arc<Image>>,
}

#[derive(Debug, Clone)]
pub enum HomeViewEvent {
    SignOut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Home,
    Search,
    Library,
    LikedSongs,
    Playlist(String),
    Import,
    Wrapped,
    Settings,
}

impl Page {
    fn top_nav_index(&self) -> Option<usize> {
        match self {
            Page::Home => Some(0),
            Page::Search => Some(1),
            Page::Library | Page::LikedSongs | Page::Playlist(_) | Page::Import => Some(2),
            Page::Wrapped => Some(3),
            Page::Settings => None,
        }
    }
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
    window_chrome: Entity<WindowChrome>,

    // Real page navigation history & smooth transition animations
    page: Page,
    nav_history: Vec<Page>,
    nav_pos: usize,
    page_anim_rev: u64,
    lyrics_open: bool,
    lyrics_anim_rev: u64,

    // Search
    search_input: Entity<TextInput>,
    search_results: Vec<ApiTrack>,
    search_loading: bool,
    search_error: Option<String>,
    last_query: String,

    // Library & Playlists
    playlists: Vec<ApiPlaylist>,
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

    // Home Feeds & Likes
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

    // Native Audio Player & 60fps Lyrics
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
    display_pos_ms: f64,
    anim_time_s: f32,
    lyrics_scroll_y: f32,
    lyrics_scroll_vel: f32,
    lyrics_scroll_init: bool,
    lyrics_line_focus: HashMap<usize, f32>,
    lyrics_wave_line: Option<usize>,
    lyrics_wave_pos: f32,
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

    // Remote image cache + GPU-blurred multi-orb ambient album-art scenes
    image_cache: HashMap<String, Arc<Image>>,
    ambient_cache: HashMap<String, AmbientScene>,
    image_inflight: HashSet<String>,

    // Toast notification
    toast: Option<(String, bool)>,

    // Responsive viewport tracking (for fullscreen / high-res scaling)
    viewport_w: f32,
    viewport_h: f32,
}

#[derive(Clone, Copy)]
struct LyricsMetrics {
    stage_max_w: f32,
    stage_px: f32,
    stage_gap: f32,
    cover_size: f32,
    cover_radius: f32,
    deck_gap: f32,
    deck_title_sz: f32,
    deck_artist_sz: f32,
    play_btn_sz: f32,
    ctrl_btn_sz: f32,
    ctrl_icon_sz: f32,
    font_sz: f32,
    line_lh: f32,
    word_gap: f32,
    dot_sz: f32,
    anchor_y: f32,
    chars_per_row: f32,
}

impl EventEmitter<HomeViewEvent> for HomeView {}

impl HomeView {
    pub fn new(token: String, user: UserProfile, cx: &mut Context<Self>) -> Self {
        let window_chrome = cx.new(WindowChrome::new_inline);
        let search_input = cx.new(|cx| {
            TextInput::new(
                "search-input",
                "",
                "Search songs, artists, albums...",
                false,
                cx,
            )
        });
        let new_playlist_input =
            cx.new(|cx| TextInput::new("new-pl-input", "", "Give your playlist a name...", false, cx));
        let import_url_input = cx.new(|cx| {
            TextInput::new(
                "import-url-input",
                "",
                "Paste Spotify, Deezer, YouTube, SoundCloud, or Apple Music URL...",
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
            let mut input = TextInput::new("settings-dn-input", "", "Your display name", false, cx);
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
            let mut input =
                TextInput::new("settings-bio-input", "", "A short bio about your taste...", false, cx);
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
            window_chrome,
            page: Page::Home,
            nav_history: vec![Page::Home],
            nav_pos: 0,
            page_anim_rev: 1,
            lyrics_open: false,
            lyrics_anim_rev: 0,
            search_input,
            search_results: Vec::new(),
            search_loading: false,
            search_error: None,
            last_query: String::new(),
            playlists: Vec::new(),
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
            display_pos_ms: 0.0,
            anim_time_s: 0.0,
            lyrics_scroll_y: 200.0,
            lyrics_scroll_vel: 0.0,
            lyrics_scroll_init: false,
            lyrics_line_focus: HashMap::new(),
            lyrics_wave_line: None,
            lyrics_wave_pos: -3.0,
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
            ambient_cache: HashMap::new(),
            image_inflight: HashSet::new(),
            toast: None,
            viewport_w: 1160.0,
            viewport_h: 740.0,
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

    // ─── Navigation ─────────────────────────────────────────────────────────────

    fn set_lyrics_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if self.lyrics_open != open {
            self.lyrics_open = open;
            self.lyrics_anim_rev = self.lyrics_anim_rev.wrapping_add(1);
            self.window_chrome.update(cx, |wc, cx| wc.set_dark(open, cx));
            cx.notify();
        }
    }

    fn navigate(&mut self, target: Page, cx: &mut Context<Self>) {
        self.set_lyrics_open(false, cx);
        if self.page == target {
            return;
        }
        self.nav_history.truncate(self.nav_pos + 1);
        self.nav_history.push(target.clone());
        self.nav_pos = self.nav_history.len() - 1;
        self.apply_page(target, cx);
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.lyrics_open {
            self.set_lyrics_open(false, cx);
            return;
        }
        if self.nav_pos > 0 {
            self.nav_pos -= 1;
            let target = self.nav_history[self.nav_pos].clone();
            self.apply_page(target, cx);
        }
    }

    fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.nav_pos + 1 < self.nav_history.len() {
            self.nav_pos += 1;
            let target = self.nav_history[self.nav_pos].clone();
            self.apply_page(target, cx);
        }
    }

    fn apply_page(&mut self, target: Page, cx: &mut Context<Self>) {
        self.page = target.clone();
        self.page_anim_rev = self.page_anim_rev.wrapping_add(1);
        match target {
            Page::Wrapped if self.wrapped_data.is_none() => {
                self.load_wrapped(self.wrapped_period, cx);
            }
            Page::Playlist(id) => {
                self.fetch_playlist_contents(id, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    // ─── Data & Image Loading ───────────────────────────────────────────────────

    fn sync_settings_inputs(&mut self, cx: &mut Context<Self>) {
        let dn = self.user.display_name.clone().unwrap_or_default();
        let un = self.user.username.clone();
        let bio = self.user.bio.clone().unwrap_or_default();
        self.settings_display_name.update(cx, |i, cx| i.set_value(dn, cx));
        self.settings_username.update(cx, |i, cx| i.set_value(un, cx));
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
            self.ensure_image_loaded(&url, false, cx);
        }
    }

    fn ensure_image_loaded(&mut self, url: &str, build_ambient: bool, cx: &mut Context<Self>) {
        if url.is_empty() {
            return;
        }
        let has_img = self.image_cache.contains_key(url);
        let has_amb = !build_ambient || self.ambient_cache.contains_key(url);
        if (has_img && has_amb) || self.image_inflight.contains(url) {
            return;
        }
        self.image_inflight.insert(url.to_string());
        let url_owned = url.to_string();
        let task = cx.background_executor().spawn(async move {
            let (format, bytes) = api::fetch_remote_image(&url_owned)?;
            let ambient = if build_ambient {
                api::build_ambient_backdrop(&bytes)
            } else {
                None
            };
            Ok::<_, String>((url_owned, format, bytes, ambient))
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok((url_key, format, bytes, ambient_opt)) => {
                    view.image_inflight.remove(&url_key);
                    view.image_cache
                        .insert(url_key.clone(), Arc::new(Image::from_bytes(format, bytes)));
                    if let Some(amb_data) = ambient_opt {
                        let orbs = amb_data
                            .orb_pngs
                            .into_iter()
                            .map(|png| Arc::new(Image::from_bytes(gpui::ImageFormat::Png, png)))
                            .collect();
                        view.ambient_cache.insert(
                            url_key,
                            AmbientScene {
                                base_rgb: amb_data.base_rgb,
                                orbs,
                            },
                        );
                    }
                    cx.notify();
                }
                Err(_) => {}
            });
        })
        .detach();
    }

    fn preload_track_covers(&mut self, tracks: &[ApiTrack], cx: &mut Context<Self>) {
        for t in tracks {
            if let Some(url) = &t.cover_url {
                self.ensure_image_loaded(url, false, cx);
            }
        }
    }

    fn dedup_tracks(tracks: Vec<ApiTrack>) -> Vec<ApiTrack> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for t in tracks {
            let key = format!(
                "{}|{}",
                t.title.to_lowercase().trim(),
                t.artists
                    .first()
                    .map(|a| a.to_lowercase())
                    .unwrap_or_default()
            );
            if seen.insert(t.id.clone()) && seen.insert(key) {
                out.push(t);
            }
        }
        out
    }

    fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let task = cx.background_executor().spawn(async move {
            let playlists = api::fetch_playlists(&token).unwrap_or_default();
            let likes = api::fetch_likes(&token).unwrap_or_default();
            let history = api::fetch_history(&token).unwrap_or_default();
            let mut recs = api::fetch_recommendations(&token).unwrap_or_default();
            // Keep Home rich and alive even for newer accounts
            if recs.len() < 5 {
                if let Ok(discover) = api::search_tracks(&token, "Tame Impala Daft Punk The Weeknd") {
                    for t in discover {
                        if !recs.iter().any(|r| r.id == t.id) {
                            recs.push(t);
                        }
                        if recs.len() >= 10 {
                            break;
                        }
                    }
                }
            }
            let accounts = api::fetch_oauth_accounts(&token).unwrap_or_default();
            let devices = api::fetch_connect_devices(&token).unwrap_or_default();
            (playlists, likes, history, recs, accounts, devices)
        });

        cx.spawn(async move |this, cx| {
            let (playlists, likes, history, recs, accounts, devices) = task.await;
            let _ = this.update(cx, |view, cx| {
                let pl_covers: Vec<String> =
                    playlists.iter().filter_map(|p| p.cover_url.clone()).collect();
                view.playlists = playlists;
                for u in pl_covers {
                    view.ensure_image_loaded(&u, false, cx);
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
                        .unwrap_or(0);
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

                // Deduplicate Recently Played so the same song never repeats 150 times!
                view.recent_tracks = Self::dedup_tracks(history);
                view.recommendations = Self::dedup_tracks(recs);
                view.oauth_accounts = accounts;
                view.connect_devices = devices;

                let rec_c = view.recommendations.clone();
                let hist_c = view.recent_tracks.clone();
                let liked_c = view.liked_tracks.clone();
                view.preload_track_covers(&rec_c, cx);
                view.preload_track_covers(&hist_c, cx);
                view.preload_track_covers(&liked_c, cx);

                if view.current_track.is_none() {
                    if let Some(first) = view
                        .recent_tracks
                        .first()
                        .or_else(|| view.recommendations.first())
                        .or_else(|| view.liked_tracks.first())
                        .cloned()
                    {
                        if let Some(url) = &first.cover_url {
                            view.ensure_image_loaded(url, true, cx);
                        }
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

    fn lyrics_metrics(&self) -> LyricsMetrics {
        let vw = self.viewport_w.max(980.0);
        let vh = self.viewport_h.max(660.0);
        let scale = ((vw / 1280.0).min(vh / 800.0)).clamp(0.86, 1.48);
        let stage_max_w = (1380.0 + (vw - 1280.0).max(0.0) * 0.34).clamp(1380.0, 1660.0);
        let stage_px = (56.0 * scale).clamp(36.0, 92.0);
        let stage_gap = (74.0 * scale).clamp(48.0, 118.0);
        let cover_size = (320.0 * scale).clamp(276.0, 448.0);
        let cover_radius = (20.0 * scale).clamp(18.0, 28.0);
        let deck_gap = (18.0 * scale).clamp(15.0, 26.0);
        let deck_title_sz = (19.5 * scale).clamp(18.0, 26.0);
        let deck_artist_sz = (14.0 * scale).clamp(13.0, 18.0);
        let play_btn_sz = (46.0 * scale).clamp(44.0, 58.0);
        let ctrl_btn_sz = (36.0 * scale).clamp(34.0, 44.0);
        let ctrl_icon_sz = (18.0 * scale).clamp(17.0, 22.0);
        let font_sz = (33.0 * scale).clamp(28.0, 44.0);
        let line_lh = (font_sz * 1.32).round();
        let word_gap = (font_sz * 0.27).clamp(8.0, 12.5);
        let dot_sz = (11.0 * scale).clamp(10.0, 15.0);
        let anchor_y = ((vh - 64.0) * 0.36).clamp(165.0, 440.0);

        let effective_stage_w = vw.min(stage_max_w);
        let lyrics_col_w = (effective_stage_w - stage_px * 2.0 - cover_size - stage_gap).max(320.0);
        let chars_per_row = (lyrics_col_w / (font_sz * 0.56)).clamp(18.0, 44.0);

        LyricsMetrics {
            stage_max_w,
            stage_px,
            stage_gap,
            cover_size,
            cover_radius,
            deck_gap,
            deck_title_sz,
            deck_artist_sz,
            play_btn_sz,
            ctrl_btn_sz,
            ctrl_icon_sz,
            font_sz,
            line_lh,
            word_gap,
            dot_sz,
            anchor_y,
            chars_per_row,
        }
    }

    fn estimate_line_heights(lyrics: &ApiLyrics, m: LyricsMetrics) -> Vec<f32> {
        lyrics
            .synced_lines
            .iter()
            .map(|l| {
                if l.is_instrumental {
                    (m.line_lh * 1.55).round()
                } else {
                    let chars = l.text.chars().count();
                    let rows = ((chars as f32 / m.chars_per_row).ceil() as u32).clamp(1, 3);
                    (m.line_lh * 0.62) + (rows as f32) * (m.line_lh + 2.0)
                }
            })
            .collect()
    }

    fn compute_target_wave_pos(
        line: &api::ApiLyricLine,
        next_start_ms: Option<u64>,
        effective_ms_f: f64,
    ) -> f32 {
        if line.words.is_empty() {
            // Smooth fallback sweep for line-synced lyrics without syllable/word timestamps
            let total_chars = line.text.chars().count().max(1) as f32;
            let start_f = line.start_ms as f64;
            let end_f = line
                .end_ms
                .or(next_start_ms)
                .map(|e| e.max(line.start_ms + 400))
                .unwrap_or(line.start_ms + 3200) as f64;
            let dur = (end_f - start_f).max(250.0);
            let frac = ((effective_ms_f - start_f) / dur).clamp(0.0, 1.15) as f32;
            return -2.5 + (total_chars + 5.5) * frac;
        }

        let mut segs: Vec<(f64, f64, usize, usize)> = Vec::new();
        let mut cursor_idx = 0usize;
        for (wi, word) in line.words.iter().enumerate() {
            if wi > 0 {
                cursor_idx += 1;
            }
            if !word.syllables.is_empty() {
                for syl in &word.syllables {
                    let len = syl.text.chars().count().max(1);
                    segs.push((
                        syl.start_ms as f64,
                        syl.end_ms.max(syl.start_ms + 40) as f64,
                        cursor_idx,
                        cursor_idx + len,
                    ));
                    cursor_idx += len;
                }
            } else {
                let len = word.text.chars().count().max(1);
                segs.push((
                    word.start_ms as f64,
                    word.end_ms.max(word.start_ms + 40) as f64,
                    cursor_idx,
                    cursor_idx + len,
                ));
                cursor_idx += len;
            }
        }

        let mut wave_pos: f32 = -3.4;
        for (si, &(s_ms, e_ms, c0, c1)) in segs.iter().enumerate() {
            if effective_ms_f < s_ms {
                if si == 0 {
                    let pre = ((effective_ms_f - (s_ms - 220.0)) / 220.0).clamp(0.0, 1.0) as f32;
                    wave_pos = -3.4 + 3.4 * pre;
                } else {
                    let prev_e = segs[si - 1].1;
                    let prev_c = segs[si - 1].3 as f32;
                    let gap = (s_ms - prev_e).max(1.0);
                    let gp = ((effective_ms_f - prev_e) / gap).clamp(0.0, 1.0) as f32;
                    wave_pos = prev_c + ((c0 as f32) - prev_c) * gp;
                }
                break;
            } else if effective_ms_f <= e_ms {
                let frac = ((effective_ms_f - s_ms) / (e_ms - s_ms).max(1.0)).clamp(0.0, 1.0)
                    as f32;
                wave_pos = (c0 as f32) + ((c1 - c0) as f32) * frac;
                break;
            } else {
                // Smooth post-word tail ramp instead of snapping +4 chars in 1 frame
                let tail = ((effective_ms_f - e_ms) / 220.0).clamp(0.0, 1.0) as f32;
                wave_pos = (c1 as f32) + 4.2 * tail;
            }
        }
        wave_pos
    }

    fn step_lyrics_physics(&mut self, dt_s: f32) {
        let Some(lyrics) = &self.current_lyrics else {
            return;
        };
        if lyrics.synced_lines.is_empty() {
            return;
        }
        let effective_ms_f = (self.display_pos_ms + lyrics.offset_ms as f64).max(0.0);
        let effective_ms = effective_ms_f as u64;
        let active_idx = lyrics
            .synced_lines
            .iter()
            .rposition(|l| effective_ms >= l.start_ms)
            .unwrap_or(0);

        // 1. Critically-damped spring physics for smooth rising lyrics column (scaled to viewport!)
        let m = self.lyrics_metrics();
        let heights = Self::estimate_line_heights(lyrics, m);
        let y_before: f32 = heights[..active_idx].iter().sum();
        let target_y = m.anchor_y - y_before;
        if !self.lyrics_scroll_init {
            self.lyrics_scroll_y = target_y;
            self.lyrics_scroll_vel = 0.0;
            self.lyrics_scroll_init = true;
        } else {
            let stiffness = 115.0f32;
            let damping = 20.5f32;
            let accel = (target_y - self.lyrics_scroll_y) * stiffness
                - self.lyrics_scroll_vel * damping;
            self.lyrics_scroll_vel += accel * dt_s;
            self.lyrics_scroll_y += self.lyrics_scroll_vel * dt_s;
        }

        // 2. Smooth per-line focus bloom/dimming (zero 1-frame opacity snap!)
        let blend = 1.0 - (-dt_s * 10.5).exp();
        let start = active_idx.saturating_sub(9);
        let end = (active_idx + 10).min(lyrics.synced_lines.len());
        for i in start..end {
            let target_f = if i == active_idx { 1.0 } else { 0.0 };
            let entry = self.lyrics_line_focus.entry(i).or_insert(target_f);
            *entry += (target_f - *entry) * blend;
        }

        // 3. Low-pass smoothed liquid wave cursor across active line (works for syllable & line-synced!)
        let active_line = &lyrics.synced_lines[active_idx];
        if !active_line.is_instrumental {
            let next_start = lyrics.synced_lines.get(active_idx + 1).map(|l| l.start_ms);
            let target_wave =
                Self::compute_target_wave_pos(active_line, next_start, effective_ms_f);
            if self.lyrics_wave_line != Some(active_idx) {
                self.lyrics_wave_line = Some(active_idx);
                self.lyrics_wave_pos = target_wave.min(-3.0);
            } else {
                let w_blend = 1.0 - (-dt_s * 18.0).exp();
                self.lyrics_wave_pos += (target_wave - self.lyrics_wave_pos) * w_blend;
            }
        }
    }

    fn start_playback_ticker(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| loop {
            let interval_ms = this
                .read_with(cx, |view, _| if view.lyrics_open { 8 } else { 16 })
                .unwrap_or(16);
            cx.background_executor()
                .timer(Duration::from_millis(interval_ms))
                .await;
            let keep_going = this.update(cx, |view, cx| {
                let now = Instant::now();
                let dt_s = now.duration_since(view.last_tick).as_secs_f32().clamp(0.001, 0.05);
                let dt_ms = (dt_s as f64) * 1000.0;
                view.last_tick = now;

                if view.lyrics_open {
                    view.anim_time_s += dt_s;
                }

                if view.audio.take_finished() {
                    if view.repeat {
                        if let Some(cur) = view.current_track.clone() {
                            view.play_track(cur, None, cx);
                        }
                    } else {
                        view.position_ms = 0;
                        view.display_pos_ms = 0.0;
                        view.is_playing = false;
                        view.play_next(cx);
                    }
                    cx.notify();
                    return;
                }

                let mut needs_redraw = view.lyrics_open;
                if view.is_playing && !view.seeking && view.audio.has_track() {
                    view.display_pos_ms += dt_ms;
                    let hw_ms = view.audio.position_ms() as f64;
                    let diff = hw_ms - view.display_pos_ms;
                    if diff.abs() > 140.0 {
                        view.display_pos_ms = hw_ms;
                    } else {
                        view.display_pos_ms += diff * 0.05;
                    }
                    view.position_ms = view.display_pos_ms.max(0.0) as u64;
                    needs_redraw = true;
                }

                if view.lyrics_open {
                    view.step_lyrics_physics(dt_s);
                }

                if needs_redraw {
                    cx.notify();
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

    // ─── API Actions ────────────────────────────────────────────────────────────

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
                    let urls: Vec<String> = wrapped
                        .top_tracks
                        .iter()
                        .filter_map(|t| t.cover_url.clone())
                        .collect();
                    view.wrapped_data = Some(wrapped);
                    for u in urls {
                        view.ensure_image_loaded(&u, false, cx);
                    }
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
        self.navigate(Page::Playlist(playlist_id), cx);
    }

    fn fetch_playlist_contents(&mut self, playlist_id: String, cx: &mut Context<Self>) {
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
                        view.ensure_image_loaded(url, false, cx);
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
                    view.show_toast("Playlist deleted", false, cx);
                    view.navigate(Page::Library, cx);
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
                            let finished = job.status == "completed" || job.status == "failed";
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
                        view.show_toast("Changes saved", false, cx);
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
                            Ok(Some(_)) => {
                                view.yt_connected = true;
                                view.yt_auth_challenge = None;
                                view.show_toast("YouTube Music connected", false, cx);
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

    // ─── Playback & Lyrics ──────────────────────────────────────────────────────

    fn play_track(
        &mut self,
        track: ApiTrack,
        new_queue: Option<Vec<ApiTrack>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(q) = new_queue {
            self.queue = q;
        }
        if let Some(url) = &track.cover_url {
            self.ensure_image_loaded(url, true, cx);
        }

        // Update local deduplicated Recently Played immediately
        self.recent_tracks.retain(|t| t.id != track.id);
        self.recent_tracks.insert(0, track.clone());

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
        self.display_pos_ms = 0.0;
        self.lyrics_scroll_init = false;
        self.lyrics_line_focus.clear();
        self.lyrics_wave_line = None;
        self.lyrics_wave_pos = -3.0;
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
                Ok((resolved, bytes)) => Ok::<_, String>((vid, resolved.duration_ms, bytes)),
                Err(yt_err) => {
                    if let Ok(srv) =
                        api::resolve_track_stream(&token_for_fallback, &tid_for_fallback, &quality)
                    {
                        if let Ok(srv_bytes) =
                            youtube::download_direct_url(&srv.url, srv.headers.as_ref())
                        {
                            return Ok::<_, String>((vid, 0, srv_bytes));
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
                    Ok((vid, stream_dur_ms, bytes)) => {
                        view.video_id_cache.insert(track_id.clone(), vid);
                        if let Some(cur) = &mut view.current_track {
                            if cur.duration_ms == 0 && stream_dur_ms > 0 {
                                cur.duration_ms = stream_dur_ms;
                            }
                        }
                        view.audio.load_and_play(bytes, volume);
                        view.is_playing = true;
                        view.position_ms = 0;
                        view.display_pos_ms = 0.0;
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
                            view.lyrics_scroll_init = false;
                            view.lyrics_line_focus.clear();
                            view.lyrics_wave_line = None;
                            view.lyrics_wave_pos = -3.4;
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
            (cur_idx + 1 + (salt % (self.queue.len() - 1))) % self.queue.len()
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
            self.display_pos_ms = 0.0;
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

    fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if self.audio_loading {
            return;
        }
        if let Some(cur) = self.current_track.clone() {
            if !self.audio.has_track() {
                self.play_track(cur, None, cx);
            } else if self.is_playing {
                self.audio.pause();
                self.is_playing = false;
                cx.notify();
            } else {
                self.audio.play();
                self.is_playing = true;
                self.last_tick = Instant::now();
                cx.notify();
            }
        }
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
            self.display_pos_ms = target_ms as f64;
            self.lyrics_wave_line = None;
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

    // ─── Shared UI Primitives (ObjectFit::Cover Squares, Zero Wrapping, Domed Squircles) ─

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
                    .object_fit(ObjectFit::Cover)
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
                            .path("icons/music-notes.svg")
                            .size(px((size_px * 0.36).max(16.0)))
                            .text_color(color_alpha(0xFFFFFFDD)),
                    )
                    .into_any_element()
            })
    }

    /// True 1:1 square Liked Songs artwork using ObjectFit::Cover (never letterboxed 16:9!)
    fn render_liked_art(&self, size_px: f32, radius_px: f32, heart_px: f32) -> gpui::Div {
        div()
            .relative()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .child(
                img("images/gradient.jpeg")
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px)),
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
                            .size(px(heart_px))
                            .text_color(color(TEXT_ON_BRAND)),
                    ),
            )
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
                    .object_fit(ObjectFit::Cover)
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

    fn render_primary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        let label_s: gpui::SharedString = label.into();
        div()
            .id(id)
            .h(px(38.0))
            .px(px(16.0))
            .rounded(px(12.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(color(0xF6956E), 0.0),
                linear_color_stop(color(BRAND_PRIMARY), 1.0),
            ))
            .border_1()
            .border_color(color(0xD8683C))
            .shadow(vec![
                make_inset_shadow(0xFFFFFF, 0.34, 1.5, 2.5),
                make_inset_shadow(0x9E3D18, 0.16, -1.5, 2.5),
                make_shadow(BRAND_PRIMARY, 0.26, 3.0, 10.0),
            ])
            .hover(|s| {
                s.bg(linear_gradient(
                    180.0,
                    linear_color_stop(color(0xF8A17D), 0.0),
                    linear_color_stop(color(BRAND_HOVER), 1.0),
                ))
            })
            .active(|s| s.opacity(0.92))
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
                        .size(px(14.0))
                        .text_color(color(TEXT_ON_BRAND)),
                )
            })
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(color(TEXT_ON_BRAND))
                    .child(label_s),
            )
    }

    fn render_secondary_btn(
        &self,
        id: &'static str,
        label: impl Into<gpui::SharedString>,
        icon_path: Option<&'static str>,
    ) -> gpui::Stateful<gpui::Div> {
        let label_s: gpui::SharedString = label.into();
        div()
            .id(id)
            .h(px(38.0))
            .px(px(14.0))
            .rounded(px(12.0))
            .bg(linear_gradient(
                180.0,
                linear_color_stop(color(BG_WHITE), 0.0),
                linear_color_stop(color(0xF5F5F8), 1.0),
            ))
            .border_1()
            .border_color(color(BORDER_DEFAULT))
            .shadow(vec![
                make_inset_shadow(0xFFFFFF, 0.9, 1.0, 2.0),
                make_shadow(0x111114, 0.04, 1.5, 4.0),
            ])
            .hover(|s| s.bg(color(BG_SUBTLE)).border_color(color(0xD0D0DA)))
            .active(|s| s.opacity(0.92))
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
                        .size(px(14.0))
                        .text_color(color(TEXT_SECONDARY)),
                )
            })
            .child(
                div()
                    .whitespace_nowrap()
                    .text_size(px(13.0))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(color(TEXT_PRIMARY))
                    .child(label_s),
            )
    }

    // ─── Unified 52px Top Bar (Always Present, Even on Live Lyrics!) ────────────

    fn render_top_bar(&self, dark: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let nav_items: [(Page, &str, &str, &str); 4] = [
            (Page::Home, "Home", "icons/home.svg", "icons/home-outline.svg"),
            (Page::Search, "Search", "icons/search.svg", "icons/search.svg"),
            (
                Page::Library,
                "Library",
                "icons/library.svg",
                "icons/library-outline.svg",
            ),
            (
                Page::Wrapped,
                "Wrapped",
                "icons/wrapped.svg",
                "icons/wrapped-outline.svg",
            ),
        ];

        let pill_index = if dark { None } else { self.page.top_nav_index() };
        let can_back = self.lyrics_open || self.nav_pos > 0;
        let can_fwd = !self.lyrics_open && self.nav_pos + 1 < self.nav_history.len();
        let display_name = self
            .user
            .display_name
            .clone()
            .unwrap_or_else(|| self.user.username.clone());
        let on_settings = !dark && self.page == Page::Settings;

        div()
            .h(px(52.0))
            .w_full()
            .flex_shrink_0()
            .bg(if dark {
                color_alpha(0x00000000)
            } else {
                color(BG_WHITE)
            })
            .when(!dark, |d| d.border_b_1().border_color(color(BORDER_SUBTLE)))
            .pl(px(14.0))
            .pr(px(8.0))
            .flex()
            .flex_row()
            .items_center()
            // Left: Brand + Real Back/Forward Page History
            .child(
                div()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .child(if dark {
                        div()
                            .id("lyrics-back-pill")
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(10.0))
                            .bg(color_alpha(0xFFFFFF16))
                            .hover(|s| s.bg(color_alpha(0xFFFFFF26)))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.set_lyrics_open(false, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/chevron-down.svg")
                                    .size(px(14.0))
                                    .text_color(color(TEXT_ON_BRAND)),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(TEXT_ON_BRAND))
                                    .child("Back"),
                            )
                            .into_any_element()
                    } else {
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .id("top-brand")
                                    .h(px(34.0))
                                    .px(px(8.0))
                                    .rounded(px(10.0))
                                    .hover(|s| s.bg(color(BG_ALABASTER)))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::Home, cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/loom.svg")
                                            .size(px(22.0))
                                            .text_color(color(BRAND_PRIMARY)),
                                    )
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(15.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Loom"),
                                    ),
                            )
                            .child(div().w(px(1.0)).h(px(16.0)).bg(color(BORDER_SUBTLE)))
                            .child(
                                div()
                                    .id("nav-back")
                                    .size(px(28.0))
                                    .rounded(px(8.0))
                                    .when(can_back, |d| {
                                        d.hover(|s| s.bg(color(BG_SUBTLE))).cursor_pointer()
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.go_back(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/chevron-left.svg")
                                            .size(px(14.0))
                                            .text_color(if can_back {
                                                color(TEXT_PRIMARY)
                                            } else {
                                                color(0xD0D0DA)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("nav-fwd")
                                    .size(px(28.0))
                                    .rounded(px(8.0))
                                    .when(can_fwd, |d| {
                                        d.hover(|s| s.bg(color(BG_SUBTLE))).cursor_pointer()
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.go_forward(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/chevron-right.svg")
                                            .size(px(14.0))
                                            .text_color(if can_fwd {
                                                color(TEXT_PRIMARY)
                                            } else {
                                                color(0xD0D0DA)
                                            }),
                                    ),
                            )
                            .into_any_element()
                    }),
            )
            // Drag Spacer 1
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // Center Segmented Nav (clean open drag space during Lyrics Theater)
            .when(!dark, |d| {
                d.child(
                    div()
                        .relative()
                        .h(px(36.0))
                        .p(px(3.0))
                        .rounded(px(12.0))
                        .bg(color(BG_SUBTLE))
                        .flex()
                        .flex_row()
                        .items_center()
                        .when_some(pill_index, |nav, idx| {
                            let target_x = (idx as f32) * 94.0;
                            nav.child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .left(px(3.0))
                                    .w(px(94.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
                                    .bg(color(BG_WHITE))
                                    .shadow(vec![make_shadow(0x111114, 0.08, 1.5, 5.0)])
                                    .with_spring(
                                        "top-nav-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 32.0, 1.0))
                                            .to(target_x),
                                        |el, x| el.left(px(3.0 + x)),
                                    ),
                            )
                        })
                        .children(nav_items.into_iter().enumerate().map(
                            |(idx, (target_page, label, active_icon, idle_icon))| {
                                let is_active = pill_index == Some(idx);
                                div()
                                    .id(ElementId::Name(format!("nav-{label}").into()))
                                    .relative()
                                    .w(px(94.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_center()
                                    .gap(px(6.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        this.navigate(target_page.clone(), cx);
                                    }))
                                    .child(
                                        svg()
                                            .path(if is_active { active_icon } else { idle_icon })
                                            .size(px(14.0))
                                            .text_color(if is_active {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_MUTED)
                                            }),
                                    )
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(12.5))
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
                            },
                        )),
                )
            })
            // Drag Spacer 2
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag),
            )
            // Right: Account/Settings Pill (in light mode) + Always-Present Window Controls (─ ▢ ×)
            .child(
                div()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(8.0))
                    .when(!dark, |d| {
                        d.child(
                            div()
                                .id("top-profile-btn")
                                .h(px(34.0))
                                .pl(px(4.0))
                                .pr(px(10.0))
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
                                .hover(|s| {
                                    s.bg(color(BG_SUBTLE)).border_color(color(BORDER_DEFAULT))
                                })
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(7.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::Settings, cx);
                                }))
                                .child(self.render_user_avatar(24.0))
                                .child(
                                    div()
                                        .max_w(px(108.0))
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .text_size(px(12.5))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child(display_name),
                                )
                                .child(
                                    svg()
                                        .path("icons/settings.svg")
                                        .size(px(13.5))
                                        .text_color(if on_settings {
                                            color(BRAND_PRIMARY)
                                        } else {
                                            color(TEXT_MUTED)
                                        }),
                                ),
                        )
                        .child(div().w(px(1.0)).h(px(16.0)).bg(color(BORDER_SUBTLE)))
                    })
                    .child(self.window_chrome.clone()),
            )
    }

    // ─── Crisp Single-Line Track Row (Zero Multi-Line Wrapping!) ────────────────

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
            .h(px(56.0))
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
            // Index or Playing Icon
            .child(
                div()
                    .w(px(24.0))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(if is_current && self.is_playing {
                        svg()
                            .path("icons/play.svg")
                            .size(px(11.0))
                            .text_color(color(BRAND_PRIMARY))
                            .into_any_element()
                    } else {
                        div()
                            .text_size(px(12.0))
                            .font_weight(gpui::FontWeight::MEDIUM)
                            .text_color(if is_current {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_MUTED)
                            })
                            .child(format!("{}", idx + 1))
                            .into_any_element()
                    }),
            )
            // Square 1:1 Cover
            .child(self.render_cover(cover_url.as_deref(), 40.0, 8.0))
            // Title + Artist (Strictly Single Line Ellipsis)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(if is_current {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_PRIMARY)
                            })
                            .child(title),
                    )
                    .child(
                        div()
                            .w_full()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(12.0))
                            .text_color(color(TEXT_SECONDARY))
                            .child(artist),
                    ),
            )
            // Album Column (Strictly Single Line Ellipsis — NEVER wraps to 3 lines!)
            .when(!album.is_empty(), |d| {
                d.child(
                    div()
                        .w(px(190.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(12.0))
                        .text_color(color(TEXT_MUTED))
                        .child(album),
                )
            })
            // Like Button
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-like-{idx}").into()))
                    .size(px(30.0))
                    .flex_shrink_0()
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
                    .child(
                        svg()
                            .path(if is_liked {
                                "icons/heart.svg"
                            } else {
                                "icons/heart-outline.svg"
                            })
                            .size(px(14.5))
                            .text_color(if is_liked {
                                color(BRAND_PRIMARY)
                            } else {
                                color(TEXT_MUTED)
                            }),
                    ),
            )
            // Add or Remove Button
            .child(if let Some(item_id) = removable_item_id {
                div()
                    .id(ElementId::Name(format!("{id_prefix}-rem-{idx}").into()))
                    .size(px(30.0))
                    .flex_shrink_0()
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
                            .size(px(14.0))
                            .text_color(color(TEXT_MUTED)),
                    )
                    .into_any_element()
            } else {
                div()
                    .id(ElementId::Name(format!("{id_prefix}-add-{idx}").into()))
                    .size(px(30.0))
                    .flex_shrink_0()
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
            // Duration
            .child(
                div()
                    .w(px(44.0))
                    .flex_shrink_0()
                    .flex()
                    .justify_end()
                    .text_size(px(12.0))
                    .text_color(color(TEXT_MUTED))
                    .child(dur),
            )
    }

    // ─── Page 1: Home ───────────────────────────────────────────────────────────

    fn render_home_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
            .gap(px(32.0))
            // Header
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            .child(
                                div()
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("HOME"),
                            )
                            .child(
                                div()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(28.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(format!("Welcome back, {name}")),
                            ),
                    )
                    .child(
                        div()
                            .flex_shrink_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                self.render_primary_btn(
                                    "home-quick-play",
                                    "Quick Play",
                                    Some("icons/play.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    if let Some(first) = this
                                        .recent_tracks
                                        .first()
                                        .or_else(|| this.liked_tracks.first())
                                        .or_else(|| this.recommendations.first())
                                        .cloned()
                                    {
                                        let q = if !this.recommendations.is_empty() {
                                            this.recommendations.clone()
                                        } else {
                                            this.recent_tracks.clone()
                                        };
                                        this.play_track(first, Some(q), cx);
                                    } else {
                                        this.navigate(Page::Search, cx);
                                    }
                                })),
                            )
                            .child(
                                self.render_secondary_btn(
                                    "home-import-btn",
                                    "Import Playlist",
                                    Some("icons/import.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::Import, cx);
                                })),
                            ),
                    ),
            )
            // Quick Library Strip (True 1:1 Square Covers + Truncated Titles)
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
                                    .child("Jump Back In"),
                            )
                            .child(
                                div()
                                    .id("home-open-lib")
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(BRAND_PRIMARY))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::Library, cx);
                                    }))
                                    .child("All Library →"),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(12.0))
                            // Liked Songs Tile
                            .child(
                                div()
                                    .id("home-tile-liked")
                                    .w(px(244.0))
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
                                        this.navigate(Page::LikedSongs, cx);
                                    }))
                                    .child(self.render_liked_art(46.0, 10.0, 18.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Liked Songs"),
                                            )
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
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
                            // User Playlists Tiles (up to 3)
                            .children(self.playlists.iter().take(3).enumerate().map(|(i, pl)| {
                                let pid = pl.id.clone();
                                let pname = pl.name.clone();
                                let cov = pl.cover_url.clone();
                                let vis = if pl.is_public { "Public" } else { "Private" };
                                div()
                                    .id(ElementId::Name(format!("home-pl-{i}").into()))
                                    .w(px(244.0))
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
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(pname),
                                            )
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .text_size(px(11.5))
                                                    .text_color(color(TEXT_MUTED))
                                                    .child(format!("Playlist • {vis}")),
                                            ),
                                    )
                            })),
                    ),
            )
            // Picked For You (5-Card Square Album Grid)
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
                                .child("Picked For You"),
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
                                            .w(px(188.0))
                                            .p(px(10.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_ALABASTER))
                                            .border_1()
                                            .border_color(color(BORDER_SUBTLE))
                                            .hover(|s| {
                                                s.bg(color(BG_WHITE))
                                                    .border_color(color(BORDER_DEFAULT))
                                                    .shadow(vec![make_shadow(
                                                        0x111114, 0.08, 6.0, 18.0,
                                                    )])
                                            })
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_track(t_play.clone(), Some(q.clone()), cx);
                                            }))
                                            .child(self.render_cover(cov.as_deref(), 166.0, 12.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(title),
                                                    )
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(artist),
                                                    ),
                                            )
                                    },
                                )),
                        ),
                )
            })
            // Deduplicated Recently Played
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
                                    .child("Play a track to start building your recent history."),
                            )
                            .child(
                                self.render_secondary_btn(
                                    "home-empty-search",
                                    "Explore Search",
                                    Some("icons/search.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::Search, cx);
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

    // ─── Page 2: Search (Pixel-Aligned Input + Button!) ─────────────────────────

    fn render_search_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                                .max_w(px(260.0))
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
                                        .flex_shrink_0()
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("+ adds to:"),
                                )
                                .child(
                                    div()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(BRAND_PRIMARY))
                                        .child(pname),
                                ),
                        )
                    }),
            )
            // Pixel-Aligned Search Input + Search Button (both exactly 44px high!)
            .child(
                div()
                    .w_full()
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
                        self.render_primary_btn(
                            "search-submit",
                            if self.search_loading {
                                "Searching..."
                            } else {
                                "Search"
                            },
                            Some("icons/search.svg"),
                        )
                        .h(px(44.0))
                        .px(px(22.0))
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
                    .py(px(56.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(10.0))
                    .child(
                        svg()
                            .path("icons/search.svg")
                            .size(px(30.0))
                            .text_color(color(0xD2D2DC)),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .text_color(color(TEXT_MUTED))
                            .child(if self.last_query.is_empty() {
                                "Search millions of tracks — press Enter to search.".to_string()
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

    // ─── Page 3: Library Gallery (All 1:1 Square Artwork!) ──────────────────────

    fn render_library_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                    .child(
                        div()
                            .text_size(px(26.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child("Library"),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                self.render_secondary_btn(
                                    "lib-import-btn",
                                    "Import Playlist",
                                    Some("icons/import.svg"),
                                )
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::Import, cx);
                                })),
                            )
                            .child(
                                self.render_primary_btn(
                                    "lib-new-pl-btn",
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
                    ),
            )
            // Inline New Playlist Bar (Pixel-Aligned!)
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
                            self.render_primary_btn(
                                "lib-create-pl-submit",
                                if self.creating_playlist {
                                    "Creating..."
                                } else {
                                    "Create"
                                },
                                None,
                            )
                            .h(px(44.0))
                            .px(px(20.0))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.create_playlist(cx);
                            })),
                        ),
                )
            })
            // Square Gallery Grid
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(22.0))
                    // Liked Songs 1:1 Square Tile
                    .child(
                        div()
                            .id("lib-card-liked")
                            .w(px(176.0))
                            .flex()
                            .flex_col()
                            .gap(px(10.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.navigate(Page::LikedSongs, cx);
                            }))
                            .child(
                                div()
                                    .rounded(px(18.0))
                                    .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 6.0, 20.0)])
                                    .child(self.render_liked_art(176.0, 18.0, 56.0)),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child("Liked Songs"),
                                    )
                                    .child(
                                        div()
                                            .whitespace_nowrap()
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
                    // User Playlists 1:1 Square Tiles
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
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(14.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(pname),
                                    )
                                    .child(
                                        div()
                                            .whitespace_nowrap()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(format!("Playlist • {vis}")),
                                    ),
                            )
                    })),
            )
    }

    // ─── Page 4: Liked Songs Dedicated Page ─────────────────────────────────────

    fn render_liked_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let queue = self.liked_tracks.clone();
        div()
            .w_full()
            .max_w(px(1100.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(24.0))
                    .child(
                        div()
                            .rounded(px(20.0))
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.26, 8.0, 24.0)])
                            .child(self.render_liked_art(148.0, 20.0, 52.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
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
                                    self.render_primary_btn(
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
                    .child("Tap the heart on any track to save it to Liked Songs.")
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

    // ─── Page 5: Real Dedicated Playlist Page ───────────────────────────────────

    fn render_playlist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        if self.playlist_loading {
            return div()
                .w_full()
                .py(px(80.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Loading playlist...")
                .into_any_element();
        }
        let Some(pl) = &self.active_playlist else {
            return div()
                .w_full()
                .py(px(80.0))
                .flex()
                .justify_center()
                .text_size(px(14.0))
                .text_color(color(TEXT_MUTED))
                .child("Playlist not found.")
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
            .w_full()
            .max_w(px(1100.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(24.0))
                    .child(
                        div()
                            .rounded(px(20.0))
                            .shadow(vec![make_shadow(0x111114, 0.14, 8.0, 24.0)])
                            .child(self.render_cover(cover_url, 148.0, 20.0)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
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
                                            .px(px(9.0))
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
                                            .child(if pl.is_public { "Public" } else { "Private" }),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(28.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(pl.name.clone()),
                            )
                            .when_some(pl.description.clone().filter(|s| !s.is_empty()), |d, desc| {
                                d.child(
                                    div()
                                        .w_full()
                                        .whitespace_nowrap()
                                        .overflow_hidden()
                                        .text_ellipsis()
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
                                        self.render_primary_btn(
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
                                        self.render_secondary_btn(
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
                        self.render_secondary_btn(
                            "pl-empty-search",
                            "Add Tracks",
                            Some("icons/search.svg"),
                        )
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.navigate(Page::Search, cx);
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

    // ─── Page 6: Import Playlist Dedicated Page ─────────────────────────────────

    fn render_import_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .w_full()
            .max_w(px(680.0))
            .mx_auto()
            .px(px(32.0))
            .py(px(32.0))
            .flex()
            .flex_col()
            .gap(px(20.0))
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
                            .child("Paste a public link from Spotify, Deezer, YouTube, SoundCloud, or Apple Music."),
                    ),
            )
            .child(
                div()
                    .p(px(22.0))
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
                        div().pt(px(4.0)).child(
                            self.render_primary_btn(
                                "import-start-btn",
                                if self.import_loading {
                                    "Starting import..."
                                } else {
                                    "Import Playlist"
                                },
                                Some("icons/import.svg"),
                            )
                            .h(px(42.0))
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.start_import_playlist(cx);
                            })),
                        ),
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
                                        .child(format!("{} ({})", job.platform, job.status)),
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

    // ─── Page 7: Wrapped ────────────────────────────────────────────────────────

    fn render_wrapped_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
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
                                    .text_size(px(11.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("INSIGHTS"),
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
                                        d.shadow(vec![make_shadow(0x111114, 0.06, 1.0, 4.0)])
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
                                            .whitespace_nowrap()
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
                let max_artist_plays = w.top_artists.first().map(|a| a.plays.max(1)).unwrap_or(1);

                div()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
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
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(20.0))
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
                                            .child("Play tracks to populate your top artists.")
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
                                                                    .whitespace_nowrap()
                                                                    .overflow_hidden()
                                                                    .text_ellipsis()
                                                                    .text_size(px(13.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child(a.name.clone()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex_shrink_0()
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
                                                                .flex_shrink_0()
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
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(t.title.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_shrink_0()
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

    // ─── Page 8: Real Tabbed Settings Studio ────────────────────────────────────

    fn render_settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let email = self
            .user
            .email
            .clone()
            .unwrap_or_else(|| "No email linked".to_string());
        let qualities = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
        let sections: [(SettingsSection, &str, &str); 4] = [
            (SettingsSection::Account, "Account", "icons/user.svg"),
            (SettingsSection::Playback, "Playback", "icons/sliders.svg"),
            (
                SettingsSection::Integrations,
                "Integrations",
                "icons/youtube.svg",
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
            // Left Sidebar
            .child(
                div()
                    .w(px(224.0))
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
                            .child(svg().path(icon).size(px(14.0)).text_color(if active {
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
                                self.render_secondary_btn(
                                    "settings-sidebar-signout",
                                    "Sign out",
                                    Some("icons/sign-out.svg"),
                                )
                                .w_full()
                                .on_click(cx.listener(|_this, _ev, _win, cx| {
                                    cx.emit(HomeViewEvent::SignOut);
                                })),
                            ),
                    ),
            )
            // Right Section Panel (Renders ONLY the active section!)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(20.0))
                    .child(match self.settings_section {
                        SettingsSection::Account => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Account"),
                            )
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
                                            .child(self.render_user_avatar(60.0))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(2.0))
                                                    .child(
                                                        div()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(17.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(
                                                                self.user
                                                                    .display_name
                                                                    .clone()
                                                                    .unwrap_or_else(|| {
                                                                        self.user.username.clone()
                                                                    }),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.5))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(format!(
                                                                "@{} • {}",
                                                                self.user.username, email
                                                            )),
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
                                                        color(0xD2D2DC)
                                                    })
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_end()
                                                    .when(!self.settings_is_public, |d| {
                                                        d.justify_start()
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.settings_is_public =
                                                            !this.settings_is_public;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .size(px(20.0))
                                                            .rounded_full()
                                                            .bg(color(BG_WHITE))
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.14, 1.0, 3.0,
                                                            )]),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div().pt(px(4.0)).flex().justify_end().child(
                                            self.render_primary_btn(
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
                            .child(
                                div()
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
                                            .child("Sign-in Providers"),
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
                                                    .p(px(10.0))
                                                    .rounded(px(10.0))
                                                    .bg(color(BG_WHITE))
                                                    .border_1()
                                                    .border_color(color(BORDER_SUBTLE))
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
                                                                    .unwrap_or_else(|| {
                                                                        "Linked".into()
                                                                    }),
                                                            ),
                                                    )
                                            }))
                                            .into_any_element()
                                    }),
                            )
                            .into_any_element(),

                        SettingsSection::Playback => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Playback"),
                            )
                            .child(
                                div()
                                    .p(px(22.0))
                                    .rounded(px(18.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.0))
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
                                                            .text_size(px(14.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Audio Quality"),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child("Preferred audio bitrate when streaming tracks."),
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
                                                    .children(qualities.into_iter().map(
                                                        |(val, label)| {
                                                            let active =
                                                                self.settings_audio_quality == val;
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("qual-{val}").into(),
                                                                ))
                                                                .h(px(30.0))
                                                                .px(px(14.0))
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
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.settings_audio_quality =
                                                                            val.to_string();
                                                                        cx.notify();
                                                                    },
                                                                ))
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
                                                        },
                                                    )),
                                            ),
                                    )
                                    .child(
                                        div().flex().justify_end().child(
                                            self.render_primary_btn(
                                                "settings-save-pb",
                                                if self.settings_saving {
                                                    "Saving..."
                                                } else {
                                                    "Save Quality"
                                                },
                                                Some("icons/check.svg"),
                                            )
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.save_settings(cx);
                                            })),
                                        ),
                                    ),
                            )
                            .into_any_element(),

                        SettingsSection::Integrations => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Integrations"),
                            )
                            .child(
                                div()
                                    .p(px(22.0))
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
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(16.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(12.0))
                                                    .child(
                                                        div()
                                                            .size(px(40.0))
                                                            .rounded(px(11.0))
                                                            .bg(color(0xFEE2E2))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .child(
                                                                svg()
                                                                    .path("icons/youtube.svg")
                                                                    .size(px(20.0))
                                                                    .text_color(color(0xDC2626)),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(2.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(14.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("YouTube Music"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(if self.yt_connected {
                                                                        "Connected — authenticated TVHTML5 + VisionOS"
                                                                    } else {
                                                                        "Optional — full playback works without login; connect for extra reliability"
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                            .child(if self.yt_connected {
                                                self.render_secondary_btn(
                                                    "yt-disconnect-btn",
                                                    "Disconnect",
                                                    None,
                                                )
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.disconnect_youtube(cx);
                                                }))
                                                .into_any_element()
                                            } else {
                                                self.render_primary_btn(
                                                    "yt-connect-btn",
                                                    if self.yt_auth_loading {
                                                        "Starting..."
                                                    } else {
                                                        "Connect"
                                                    },
                                                    None,
                                                )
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
                                                .p(px(14.0))
                                                .rounded(px(12.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(color(BRAND_PEACH))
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
                                                                .text_color(color(TEXT_SECONDARY))
                                                                .child(format!(
                                                                    "Enter this code at {}:",
                                                                    ch.verification_url
                                                                )),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(22.0))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .text_color(color(BRAND_PRIMARY))
                                                                .child(ch.user_code.clone()),
                                                        ),
                                                )
                                                .child(
                                                    self.render_secondary_btn(
                                                        "yt-reopen-browser",
                                                        "Open Browser",
                                                        None,
                                                    )
                                                    .on_click(cx.listener(
                                                        move |_this, _ev, _win, _cx| {
                                                            let _ = api::open_system_browser(
                                                                &url_open,
                                                            );
                                                        },
                                                    )),
                                                ),
                                        )
                                    }),
                            )
                            .into_any_element(),

                        SettingsSection::Devices => div()
                            .flex()
                            .flex_col()
                            .gap(px(20.0))
                            .child(
                                div()
                                    .text_size(px(22.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Devices"),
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
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .p(px(12.0))
                                            .rounded(px(12.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(BORDER_SUBTLE))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(10.0))
                                                    .child(
                                                        svg()
                                                            .path("icons/devices.svg")
                                                            .size(px(18.0))
                                                            .text_color(color(BRAND_PRIMARY)),
                                                    )
                                                    .child(
                                                        div()
                                                            .text_size(px(13.5))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Windows • Loom Desktop"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(SUCCESS))
                                                    .child("This device"),
                                            ),
                                    )
                                    .children(self.connect_devices.iter().map(|dev| {
                                        div()
                                            .p(px(12.0))
                                            .rounded(px(12.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(BORDER_SUBTLE))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(dev.device_name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(12.0))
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
                                    })),
                            )
                            .into_any_element(),
                    }),
            )
    }

    // ─── Dynamic Ambient Live Lyrics View (GPU-Blurred Cover + Spring Line Scroll!) ─

    fn render_lyrics_theater(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(track) = self.current_track.clone() else {
            return div()
                .size_full()
                .bg(color(0x141418))
                .flex()
                .flex_col()
                .child(self.render_top_bar(true, cx))
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(15.0))
                        .text_color(color_alpha(0xFFFFFF99))
                        .child("Play a track to view live lyrics."),
                )
                .into_any_element();
        };

        let is_liked = self.liked_ids.contains(&track.id);
        let track_like = track.clone();
        let display_pos_f64 = self.display_pos_ms;
        let dur_ms = track.duration_ms.max(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let vol_ratio = if self.muted { 0.0 } else { self.volume };
        let ambient_scene = track
            .cover_url
            .as_deref()
            .and_then(|u| self.ambient_cache.get(u))
            .cloned();
        let base_rgb = ambient_scene
            .as_ref()
            .map(|s| s.base_rgb)
            .unwrap_or(0x16141A);
        let t = self.anim_time_s;
        let anim_rev = self.lyrics_anim_rev;

        let m = self.lyrics_metrics();
        let vw = self.viewport_w.max(980.0);
        let vh = self.viewport_h.max(660.0);
        let orb_base = vw.max(vh * 1.45);

        // 5 continuous 120fps fluid orbital clouds sized proportionally to the full viewport
        // True center-aligned across the entire screen so fullscreen 1080p/1440p/4K glows edge-to-edge!
        let orb_motion: [(f32, f32, f32, f32); 5] = [
            (
                0.24 + 0.24 * (t * 0.46).sin(),
                0.26 + 0.28 * (t * 0.37).cos(),
                orb_base * (0.78 + 0.08 * (t * 0.52).sin()),
                0.92,
            ),
            (
                0.76 + 0.22 * (t * 0.41 + 1.9).cos(),
                0.30 + 0.28 * (t * 0.49 + 0.8).sin(),
                orb_base * (0.82 + 0.09 * (t * 0.45).cos()),
                0.88,
            ),
            (
                0.32 + 0.28 * (t * 0.35 + 3.5).sin(),
                0.76 + 0.22 * (t * 0.44 + 2.2).cos(),
                orb_base * (0.76 + 0.08 * (t * 0.50 + 1.3).sin()),
                0.86,
            ),
            (
                0.74 + 0.24 * (t * 0.51 + 4.8).cos(),
                0.74 + 0.24 * (t * 0.39 + 3.7).sin(),
                orb_base * (0.80 + 0.09 * (t * 0.47 + 2.5).cos()),
                0.84,
            ),
            (
                0.50 + 0.28 * (t * 0.55 + 2.4).cos(),
                0.50 + 0.26 * (t * 0.42 + 1.1).sin(),
                orb_base * (0.72 + 0.07 * (t * 0.36).sin()),
                0.76,
            ),
        ];

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(color(base_rgb))
            // Layer 1: Living 120fps Fluid Album-Art Aurora Mesh (scales cleanly to 1080p/1440p/4K!)
            .when_some(ambient_scene, |d, scene| {
                d.children(scene.orbs.into_iter().enumerate().map(|(i, orb_img)| {
                    let (rx, ry, sz, op) = orb_motion[i % orb_motion.len()];
                    div()
                        .absolute()
                        .left(gpui::relative(rx))
                        .top(gpui::relative(ry))
                        .ml(px(-sz * 0.5))
                        .mt(px(-sz * 0.5))
                        .size(px(sz))
                        .overflow_hidden()
                        .opacity(op)
                        // Oversize inner img by 16px per side inside overflow_hidden so atlas UV border pixels
                        // (u=0 / u=1) are clipped completely off-quad (zero GPU texture-atlas seam lines!)
                        .child(
                            div()
                                .absolute()
                                .left(px(-16.0))
                                .top(px(-16.0))
                                .size(px(sz + 32.0))
                                .child(img(orb_img).size_full().object_fit(ObjectFit::Cover)),
                        )
                }))
            })
            // Layer 2: Subtle vertical depth veil so white lyrics stay razor-legible without dulling motion
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(linear_gradient(
                        180.0,
                        linear_color_stop(color_alpha(0x05040812), 0.0),
                        linear_color_stop(color_alpha(0x05040834), 1.0),
                    )),
            )
            // Layer 3: Foreground Chrome + Responsive Centered Split Stage
            .child(
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .flex_col()
                    // Same Persistent Top Bar with Crisp Dark Window Controls (─ ▢ ×)!
                    .child(self.render_top_bar(true, cx))
                    // Centered Responsive Split Content Stage (fills fullscreen gracefully!)
                    .child(
                        div()
                            .flex_1()
                            .min_h_0()
                            .w_full()
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(m.stage_max_w))
                                    .h_full()
                                    .px(px(m.stage_px))
                                    .pb(px(32.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(m.stage_gap))
                                    // Left Deck: Responsive Crisp Cover + Title/Artist + Seek + Controls + Volume
                                    .child(
                                        div()
                                            .w(px(m.cover_size))
                                            .flex_shrink_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(m.deck_gap))
                                            .child(
                                                div()
                                                    .rounded(px(m.cover_radius))
                                                    .shadow(vec![make_shadow(
                                                        0x000000, 0.48, 18.0, 52.0,
                                                    )])
                                                    .child(self.render_cover(
                                                        track.cover_url.as_deref(),
                                                        m.cover_size,
                                                        m.cover_radius,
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
                                                                    .w_full()
                                                                    .whitespace_nowrap()
                                                                    .overflow_hidden()
                                                                    .text_ellipsis()
                                                                    .text_size(px(m.deck_title_sz))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child(track.title.clone()),
                                                            )
                                                            .child(
                                                                div()
                                                                    .w_full()
                                                                    .whitespace_nowrap()
                                                                    .overflow_hidden()
                                                                    .text_ellipsis()
                                                                    .text_size(px(
                                                                        m.deck_artist_sz,
                                                                    ))
                                                                    .text_color(color_alpha(
                                                                        0xFFFFFF99,
                                                                    ))
                                                                    .child(track.artist_line()),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .id("lyrics-like-btn")
                                                            .size(px(m.ctrl_btn_sz))
                                                            .flex_shrink_0()
                                                            .rounded(px(11.0))
                                                            .bg(color_alpha(0xFFFFFF14))
                                                            .hover(|s| {
                                                                s.bg(color_alpha(0xFFFFFF26))
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.toggle_like(
                                                                        track_like.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path(if is_liked {
                                                                        "icons/heart.svg"
                                                                    } else {
                                                                        "icons/heart-outline.svg"
                                                                    })
                                                                    .size(px(m.ctrl_icon_sz * 0.9))
                                                                    .text_color(if is_liked {
                                                                        color(BRAND_PRIMARY)
                                                                    } else {
                                                                        color_alpha(0xFFFFFFCC)
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                    // Seek Bar
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .on_children_prepainted({
                                                        let entity = cx.entity().clone();
                                                        move |bounds_list, _win, cx| {
                                                            if let Some(b) =
                                                                bounds_list.first().copied()
                                                            {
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
                                                                    |this,
                                                                     ev: &MouseDownEvent,
                                                                     _win,
                                                                     cx| {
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
                                                                    .bg(color_alpha(0xFFFFFF26))
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .w(gpui::relative(
                                                                                progress,
                                                                            ))
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                TEXT_ON_BRAND,
                                                                            )),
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
                                    // Controls Row
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .justify_center()
                                            .gap(px(14.0))
                                            .child(
                                                div()
                                                    .id("lyr-shuf")
                                                    .size(px(32.0))
                                                    .rounded(px(9.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.shuffle = !this.shuffle;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path("icons/shuffle.svg")
                                                            .size(px(15.0))
                                                            .text_color(if self.shuffle {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color_alpha(0xFFFFFF88)
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-prev")
                                                    .size(px(m.ctrl_btn_sz))
                                                    .rounded(px(11.0))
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
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(color(TEXT_ON_BRAND)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-play")
                                                    .size(px(m.play_btn_sz))
                                                    .rounded(px(m.play_btn_sz * 0.33))
                                                    .bg(color(TEXT_ON_BRAND))
                                                    .hover(|s| s.opacity(0.92))
                                                    .shadow(vec![make_shadow(
                                                        0x000000, 0.30, 6.0, 18.0,
                                                    )])
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.toggle_play_pause(cx);
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path(if self.is_playing {
                                                                "icons/pause.svg"
                                                            } else {
                                                                "icons/play.svg"
                                                            })
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(color(0x111114)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-next")
                                                    .size(px(m.ctrl_btn_sz))
                                                    .rounded(px(11.0))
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
                                                            .size(px(m.ctrl_icon_sz))
                                                            .text_color(color(TEXT_ON_BRAND)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id("lyr-rep")
                                                    .size(px(32.0))
                                                    .rounded(px(9.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.repeat = !this.repeat;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        svg()
                                                            .path("icons/repeat.svg")
                                                            .size(px(15.0))
                                                            .text_color(if self.repeat {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color_alpha(0xFFFFFF88)
                                                            }),
                                                    ),
                                            ),
                                    )
                                    // Volume Row
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(12.0))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .id("lyr-mute")
                                                    .size(px(28.0))
                                                    .rounded(px(7.0))
                                                    .hover(|s| s.bg(color_alpha(0xFFFFFF16)))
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
                                                            .text_color(color_alpha(0xFFFFFFAA)),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .on_children_prepainted({
                                                        let entity = cx.entity().clone();
                                                        move |bounds_list, _win, cx| {
                                                            if let Some(b) =
                                                                bounds_list.first().copied()
                                                            {
                                                                entity.update(cx, |this, _| {
                                                                    this.volume_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("lyr-vol-track")
                                                            .h(px(16.0))
                                                            .w_full()
                                                            .flex()
                                                            .items_center()
                                                            .cursor_pointer()
                                                            .on_mouse_down(
                                                                MouseButton::Left,
                                                                cx.listener(
                                                                    |this,
                                                                     ev: &MouseDownEvent,
                                                                     _win,
                                                                     cx| {
                                                                        this.dragging_volume = true;
                                                                        this.volume_from_mouse_x(
                                                                            ev.position.x,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .relative()
                                                                    .h(px(4.0))
                                                                    .w_full()
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF26))
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .w(gpui::relative(
                                                                                vol_ratio,
                                                                            ))
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                TEXT_ON_BRAND,
                                                                            )),
                                                                    ),
                                                            ),
                                                    ),
                                            ),
                                    ),
                            )
                            // Right: Spring-Scrolling Smooth 60fps Progressive Lyrics!
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .h_full()
                                    .overflow_hidden()
                                    .child(if self.lyrics_loading {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .text_size(px(17.0))
                                            .text_color(color_alpha(0xFFFFFF88))
                                            .child("Loading synced lyrics...")
                                            .into_any_element()
                                    } else if let Some(lyrics) = &self.current_lyrics {
                                        let effective_ms_f =
                                            (display_pos_f64 + lyrics.offset_ms as f64).max(0.0);
                                        let effective_ms = effective_ms_f as u64;
                                        if !lyrics.synced_lines.is_empty() {
                                            let active_idx = lyrics
                                                .synced_lines
                                                .iter()
                                                .rposition(|l| effective_ms >= l.start_ms)
                                                .unwrap_or(0);

                                            let line_heights =
                                                Self::estimate_line_heights(lyrics, m);
                                            let scroll_y = self.lyrics_scroll_y;
                                            let scroll_vel = self.lyrics_scroll_vel;
                                            let wave_pos = self.lyrics_wave_pos;
                                            let anim_t = self.anim_time_s;

                                            div()
                                                .absolute()
                                                .left_0()
                                                .right_0()
                                                .top(px(scroll_y))
                                                .flex()
                                                .flex_col()
                                                .children(lyrics.synced_lines.iter().enumerate().map(
                                                    |(line_idx, line)| {
                                                        let slot_h = line_heights[line_idx];
                                                        let dist = (line_idx as isize
                                                            - active_idx as isize)
                                                            .abs();
                                                        if dist > 8 {
                                                            return div()
                                                                .h(px(slot_h))
                                                                .flex_shrink_0()
                                                                .into_any_element();
                                                        }

                                                        let is_active = line_idx == active_idx;
                                                        let jump_ms = line.start_ms;
                                                        let focus = self
                                                            .lyrics_line_focus
                                                            .get(&line_idx)
                                                            .copied()
                                                            .unwrap_or(if is_active {
                                                                1.0
                                                            } else {
                                                                0.0
                                                            });

                                                        // Smooth distance falloff + focus bloom (matches active unsung base for zero flicker!)
                                                        let base_alpha = match dist {
                                                            0 => 0.36,
                                                            1 => 0.36,
                                                            2 => 0.24,
                                                            3 => 0.14,
                                                            _ => 0.07,
                                                        };
                                                        let line_alpha =
                                                            (base_alpha + (1.0 - base_alpha) * focus)
                                                                .clamp(0.06, 1.0);
                                                        // Paint-only staggered Apple Music cascade wave (relative top never shifts siblings!)
                                                        // Negative scroll_vel (rising stack) makes lower lines (rel_idx > 0) lag downward gently
                                                        let rel_idx = ((line_idx as f32)
                                                            - (active_idx as f32))
                                                            .clamp(-3.0, 5.0);
                                                        let cascade_y = (-scroll_vel * 0.015 * rel_idx)
                                                            .clamp(-16.0, 22.0);
                                                        // Constant viewport-scaled font size & identical word-wrap layout across all lines = ZERO re-wrap jump!
                                                        let font_sz = m.font_sz;
                                                        let line_lh = m.line_lh;
                                                        let word_gap = m.word_gap;
                                                        let dot_sz = m.dot_sz;

                                                        // Silky 120fps Floating Sine-Wave Instrumental Dots!
                                                        if line.is_instrumental {
                                                            return div()
                                                                .id(ElementId::Name(
                                                                    format!("lyr-ln-{line_idx}")
                                                                        .into(),
                                                                ))
                                                                .relative()
                                                                .top(px(cascade_y))
                                                                .h(px(slot_h))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .flex_row()
                                                                .items_center()
                                                                .gap(px(dot_sz * 1.1))
                                                                .opacity(line_alpha)
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.position_ms = jump_ms;
                                                                        this.display_pos_ms =
                                                                            jump_ms as f64;
                                                                        this.lyrics_wave_line = None;
                                                                        this.audio.seek(jump_ms);
                                                                        this.last_tick =
                                                                            Instant::now();
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .children((0..3).map(|dot| {
                                                                    let phase = anim_t * 3.8
                                                                        - (dot as f32) * 0.95;
                                                                    let wave = (phase.sin() * 0.5
                                                                        + 0.5)
                                                                        .clamp(0.0, 1.0);
                                                                    let y_off = if focus > 0.05 {
                                                                        -6.0 * wave * focus
                                                                    } else {
                                                                        0.0
                                                                    };
                                                                    let alpha = ((0.32
                                                                        + 0.68 * wave * focus
                                                                        + 0.18 * (1.0 - focus))
                                                                        .clamp(0.15, 1.0)
                                                                        * 255.0)
                                                                        .round()
                                                                        as u32;
                                                                    div()
                                                                        .relative()
                                                                        .top(px(y_off))
                                                                        .size(px(dot_sz))
                                                                        .rounded_full()
                                                                        .bg(color_alpha(
                                                                            0xFFFFFF00 | alpha,
                                                                        ))
                                                                }))
                                                                .into_any_element();
                                                        }

                                                        // Shared word tokens so active and inactive lines wrap at the EXACT same pixel!
                                                        let words_vec: Vec<String> = if !line.words.is_empty() {
                                                            line.words
                                                                .iter()
                                                                .map(|w| w.text.clone())
                                                                .collect()
                                                        } else {
                                                            line.text
                                                                .split_whitespace()
                                                                .map(|s| s.to_string())
                                                                .collect()
                                                        };

                                                        // Liquid 120fps Smoothed Feathered Wave across the Active Line!
                                                        if is_active && !words_vec.is_empty() {
                                                            let mut char_cursor = 0usize;
                                                            let word_els: Vec<_> = words_vec
                                                                .iter()
                                                                .enumerate()
                                                                .map(|(wi, word_text)| {
                                                                    if wi > 0 {
                                                                        char_cursor += 1;
                                                                    }
                                                                    let chars: Vec<char> =
                                                                        word_text.chars().collect();
                                                                    let start_ci = char_cursor;
                                                                    char_cursor += chars.len();

                                                                    div().flex().flex_row().children(
                                                                        chars
                                                                            .into_iter()
                                                                            .enumerate()
                                                                            .map(|(i, ch)| {
                                                                                let gci = (start_ci
                                                                                    + i)
                                                                                    as f32;
                                                                                let dist_c =
                                                                                    wave_pos - gci;
                                                                                // Wide 6.8-char Hermite feather (pure silky gradient, zero jitter!)
                                                                                let raw = ((dist_c
                                                                                    + 3.4)
                                                                                    / 6.8)
                                                                                    .clamp(0.0, 1.0);
                                                                                let smooth = raw
                                                                                    * raw
                                                                                    * (3.0
                                                                                        - 2.0
                                                                                            * raw);
                                                                                let alpha = ((0.36
                                                                                    + 0.64
                                                                                        * smooth)
                                                                                    * 255.0)
                                                                                    .round()
                                                                                    as u32;
                                                                                div()
                                                                                    .text_size(px(
                                                                                        font_sz,
                                                                                    ))
                                                                                    .line_height(
                                                                                        px(line_lh),
                                                                                    )
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(
                                                                                        color_alpha(
                                                                                            0xFFFFFF00
                                                                                                | alpha,
                                                                                        ),
                                                                                    )
                                                                                    .child(
                                                                                        ch.to_string(
                                                                                        ),
                                                                                    )
                                                                            }),
                                                                    )
                                                                })
                                                                .collect();

                                                            return div()
                                                                .id(ElementId::Name(
                                                                    format!("lyr-ln-{line_idx}")
                                                                        .into(),
                                                                ))
                                                                .relative()
                                                                .top(px(cascade_y))
                                                                .min_h(px(slot_h))
                                                                .py(px(10.0))
                                                                .flex_shrink_0()
                                                                .flex()
                                                                .flex_row()
                                                                .flex_wrap()
                                                                .items_center()
                                                                .gap_x(px(word_gap))
                                                                .gap_y(px(2.0))
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.position_ms = jump_ms;
                                                                        this.display_pos_ms =
                                                                            jump_ms as f64;
                                                                        this.lyrics_wave_line = None;
                                                                        this.audio.seek(jump_ms);
                                                                        this.last_tick =
                                                                            Instant::now();
                                                                        cx.notify();
                                                                    },
                                                                ))
                                                                .children(word_els)
                                                                .into_any_element();
                                                        }

                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("lyr-ln-{line_idx}").into(),
                                                            ))
                                                            .relative()
                                                            .top(px(cascade_y))
                                                            .min_h(px(slot_h))
                                                            .py(px(10.0))
                                                            .flex_shrink_0()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .items_center()
                                                            .gap_x(px(word_gap))
                                                            .gap_y(px(2.0))
                                                            .opacity(line_alpha)
                                                            .hover(|s| s.opacity(0.84))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.position_ms = jump_ms;
                                                                    this.display_pos_ms =
                                                                        jump_ms as f64;
                                                                    this.lyrics_wave_line = None;
                                                                    this.audio.seek(jump_ms);
                                                                    this.last_tick = Instant::now();
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .children(words_vec.into_iter().map(
                                                                |w| {
                                                                    div()
                                                                        .text_size(px(font_sz))
                                                                        .line_height(px(line_lh))
                                                                        .font_weight(
                                                                            gpui::FontWeight::BOLD,
                                                                        )
                                                                        .text_color(color(0xFFFFFF))
                                                                        .child(w)
                                                                },
                                                            ))
                                                            .into_any_element()
                                                    },
                                                ))
                                                .into_any_element()
                                        } else if let Some(plain) = &lyrics.plain_text {
                                            div()
                                                .id("lyrics-plain-scroll")
                                                .size_full()
                                                .overflow_y_scroll()
                                                .py(px(24.0))
                                                .text_size(px(19.0))
                                                .line_height(px(32.0))
                                                .text_color(color_alpha(0xFFFFFFCC))
                                                .child(plain.clone())
                                                .into_any_element()
                                        } else {
                                            div()
                                                .size_full()
                                                .flex()
                                                .items_center()
                                                .text_size(px(17.0))
                                                .text_color(color_alpha(0xFFFFFF88))
                                                .child("No lyrics available for this track.")
                                                .into_any_element()
                                        }
                                    } else {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .text_size(px(17.0))
                                            .text_color(color_alpha(0xFFFFFF88))
                                            .child(self.lyrics_error.clone().unwrap_or_else(|| {
                                                "Lyrics unavailable for this track.".into()
                                            }))
                                            .into_any_element()
                                    }),
                                    ),
                            ),
                    ),
            )
            // Smooth entrance fade/lift when opening Lyrics
            .with_animation(
                ElementId::Name(format!("lyrics-enter-{anim_rev}").into()),
                Animation::new(Duration::from_millis(240)),
                |el, delta| {
                    let ease = 1.0 - (1.0 - delta).powi(3);
                    el.opacity(ease)
                },
            )
            .into_any_element()
    }

    // ─── Bottom Pure-White Studio Player Dock ───────────────────────────────────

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
            .h(px(82.0))
            .w_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .border_t_1()
            .border_color(color(BORDER_SUBTLE))
            .px(px(20.0))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            // Left: Square Cover (Click -> Lyrics) + Truncated Meta + Heart
            .child(
                div()
                    .w(px(300.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .id("player-cover-btn")
                            .rounded(px(10.0))
                            .cursor_pointer()
                            .shadow(vec![make_shadow(0x111114, 0.10, 2.0, 8.0)])
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                if this.current_track.is_some() {
                                    this.set_lyrics_open(true, cx);
                                }
                            }))
                            .child(self.render_cover(
                                track.as_ref().and_then(|t| t.cover_url.as_deref()),
                                48.0,
                                10.0,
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
                                    .w_full()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(13.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(
                                        track
                                            .as_ref()
                                            .map(|t| t.title.clone())
                                            .unwrap_or_else(|| "Nothing playing".into()),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .whitespace_nowrap()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .text_size(px(12.0))
                                    .text_color(color(TEXT_MUTED))
                                    .child(
                                        track
                                            .as_ref()
                                            .map(|t| t.artist_line())
                                            .unwrap_or_else(|| "Pick a track to listen".into()),
                                    ),
                            ),
                    )
                    .when_some(track.clone(), |d, t_like| {
                        d.child(
                            div()
                                .id("player-like")
                                .size(px(32.0))
                                .flex_shrink_0()
                                .rounded(px(9.0))
                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                .flex()
                                .items_center()
                                .justify_center()
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.toggle_like(t_like.clone(), cx);
                                }))
                                .child(
                                    svg()
                                        .path(if is_liked {
                                            "icons/heart.svg"
                                        } else {
                                            "icons/heart-outline.svg"
                                        })
                                        .size(px(15.5))
                                        .text_color(if is_liked {
                                            color(BRAND_PRIMARY)
                                        } else {
                                            color(TEXT_MUTED)
                                        }),
                                ),
                        )
                    }),
            )
            // Center: Controls + Interactive Seek Bar
            .child(
                div()
                    .flex_1()
                    .max_w(px(500.0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.0))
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
                                    .child(svg().path("icons/shuffle.svg").size(px(14.5)).text_color(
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
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_play_pause(cx);
                                    }))
                                    .child(if self.audio_loading {
                                        div()
                                            .text_size(px(12.0))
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
                                    .child(svg().path("icons/repeat.svg").size(px(14.5)).text_color(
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
                                                    .h(px(4.5))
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
                                                            .ml(px(-5.5))
                                                            .size(px(11.5))
                                                            .rounded_full()
                                                            .bg(color(BG_WHITE))
                                                            .border_2()
                                                            .border_color(color(BRAND_PRIMARY))
                                                            .shadow(vec![make_shadow(
                                                                BRAND_PRIMARY,
                                                                0.28,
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
                                    .child(if track.as_ref().map(|t| t.duration_ms > 0).unwrap_or(false) {
                                        api::format_ms(dur_ms)
                                    } else {
                                        "—".to_string()
                                    }),
                            ),
                    ),
            )
            // Right: Lyrics Toggle + Volume Slider
            .child(
                div()
                    .w(px(300.0))
                    .flex_shrink_0()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_end()
                    .gap(px(10.0))
                    .child(
                        div()
                            .id("player-lyrics-toggle")
                            .h(px(32.0))
                            .px(px(11.0))
                            .rounded(px(10.0))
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
                                if this.current_track.is_some() {
                                    this.set_lyrics_open(true, cx);
                                }
                            }))
                            .child(
                                svg()
                                    .path("icons/lyrics.svg")
                                    .size(px(14.0))
                                    .text_color(color(TEXT_SECONDARY)),
                            )
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(color(TEXT_SECONDARY))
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
                                    .size(px(15.5))
                                    .text_color(color(TEXT_SECONDARY)),
                            ),
                    )
                    .child(
                        div()
                            .w(px(92.0))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        if vw > 100.0 && vh > 100.0 {
            self.viewport_w = vw;
            self.viewport_h = vh;
        }
        let page_rev = self.page_anim_rev;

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
            // Either Dynamic Ambient Lyrics Theater OR Pure-White Studio App Shell
            .child(if self.lyrics_open {
                self.render_lyrics_theater(cx).into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .flex_col()
                    .bg(color(BG_WHITE))
                    .child(self.render_top_bar(false, cx))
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
                                            .child(match self.page {
                                                Page::Home => {
                                                    self.render_home_page(cx).into_any_element()
                                                }
                                                Page::Search => {
                                                    self.render_search_page(cx).into_any_element()
                                                }
                                                Page::Library => {
                                                    self.render_library_page(cx).into_any_element()
                                                }
                                                Page::LikedSongs => self
                                                    .render_liked_songs_page(cx)
                                                    .into_any_element(),
                                                Page::Playlist(_) => {
                                                    self.render_playlist_page(cx).into_any_element()
                                                }
                                                Page::Import => {
                                                    self.render_import_page(cx).into_any_element()
                                                }
                                                Page::Wrapped => {
                                                    self.render_wrapped_page(cx).into_any_element()
                                                }
                                                Page::Settings => {
                                                    self.render_settings_page(cx).into_any_element()
                                                }
                                            })
                                            // Smooth GPU page transition animation on every navigation!
                                            .with_animation(
                                                ElementId::Name(
                                                    format!("page-enter-{page_rev}").into(),
                                                ),
                                                Animation::new(Duration::from_millis(210)),
                                                |el, delta| {
                                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                                    el.opacity(ease)
                                                        .pt(px((1.0 - ease) * 10.0))
                                                },
                                            ),
                                    ),
                            ),
                    )
                    .child(self.render_player_bar(cx))
                    .into_any_element()
            })
            // Floating Toast notification
            .when_some(self.toast.clone(), |d, (msg, is_err)| {
                d.child(
                    div()
                        .absolute()
                        .bottom(px(94.0))
                        .right(px(24.0))
                        .px(px(16.0))
                        .py(px(10.0))
                        .rounded(px(12.0))
                        .bg(if is_err {
                            color(DANGER)
                        } else {
                            color(TEXT_PRIMARY)
                        })
                        .shadow(vec![make_shadow(0x111114, 0.22, 6.0, 18.0)])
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
