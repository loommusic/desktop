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
use crate::media_controls::{SystemMediaAction, SystemMediaBridge};
use crate::theme::{
    BG_ALABASTER, BG_HOVER, BG_SUBTLE, BG_WHITE, BORDER_DEFAULT, BORDER_SUBTLE, BRAND_HOVER,
    BRAND_PEACH, BRAND_PRIMARY, BRAND_TINT, DANGER, FONT_DISPLAY, FONT_UI, SUCCESS, TEXT_MUTED,
    TEXT_ON_BRAND, TEXT_PRIMARY, TEXT_SECONDARY, color, color_alpha, make_inset_shadow,
    make_shadow,
};
use crate::views::visual_lyrics::{self, VisualLyricsMode};
use crate::youtube::{
    self, DeviceAuthChallenge, YtmArtistDetail, YtmCollectionDetail, YtmSearchBundle,
};

#[derive(Clone)]
struct AmbientScene {
    base_rgb: u32,
    accent_rgbs: Vec<u32>,
    orbs: Vec<Arc<Image>>,
}

#[derive(Debug, Clone)]
pub enum HomeViewEvent {
    SignOut,
    InitialDataLoaded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Page {
    Home,
    Search,
    Library,
    LikedSongs,
    Playlist(String),
    Artist(String),
    Album(String),
    ExternalPlaylist(String),
    Import,
    Wrapped,
    Settings,
}

impl Page {
    fn top_nav_index(&self) -> Option<usize> {
        match self {
            Page::Home => Some(0),
            Page::Search | Page::Artist(_) | Page::Album(_) | Page::ExternalPlaylist(_) => Some(1),
            Page::Library | Page::LikedSongs | Page::Playlist(_) | Page::Import => Some(2),
            Page::Wrapped => Some(3),
            Page::Settings => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SearchTab {
    All,
    Songs,
    Artists,
    Albums,
    Playlists,
}

impl SearchTab {
    fn index(self) -> usize {
        match self {
            SearchTab::All => 0,
            SearchTab::Songs => 1,
            SearchTab::Artists => 2,
            SearchTab::Albums => 3,
            SearchTab::Playlists => 4,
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

impl SettingsSection {
    fn index(self) -> usize {
        match self {
            SettingsSection::Account => 0,
            SettingsSection::Playback => 1,
            SettingsSection::Integrations => 2,
            SettingsSection::Devices => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryFilter {
    All,
    Playlists,
    Liked,
    Recent,
}

impl LibraryFilter {
    fn index(self) -> usize {
        match self {
            LibraryFilter::All => 0,
            LibraryFilter::Playlists => 1,
            LibraryFilter::Liked => 2,
            LibraryFilter::Recent => 3,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayView {
    Menu,
    AudioFx,
    Equalizer,
    VisualLyrics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EqCategory {
    Enhance,
    Genres,
    Devices,
}

impl EqCategory {
    fn index(self) -> usize {
        match self {
            EqCategory::Enhance => 0,
            EqCategory::Genres => 1,
            EqCategory::Devices => 2,
        }
    }
}

#[derive(Clone)]
struct TrackContextMenu {
    track: ApiTrack,
    x: f32,
    y: f32,
    removable_item_id: Option<String>,
    show_playlists: bool,
    rev: u64,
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

    // Search & Rich Discovery (Songs, Artists, Albums, External Playlists)
    search_input: Entity<TextInput>,
    search_results: Vec<ApiTrack>,
    search_bundle: YtmSearchBundle,
    search_tab: SearchTab,
    search_tab_rev: u64,
    search_loading: bool,
    search_error: Option<String>,
    last_query: String,
    active_genre: Option<String>,
    recent_searches: Vec<String>,
    active_artist: Option<YtmArtistDetail>,
    artist_loading: bool,
    active_collection: Option<YtmCollectionDetail>,
    collection_loading: bool,

    // Library & Playlists
    playlists: Vec<ApiPlaylist>,
    playlist_covers: HashMap<String, Vec<String>>,
    playlist_counts: HashMap<String, usize>,
    library_filter: LibraryFilter,
    library_anim_rev: u64,
    library_grid_mode: bool,
    active_playlist: Option<ApiPlaylist>,
    active_playlist_items: Vec<ApiPlaylistItem>,
    playlist_loading: bool,
    show_new_playlist: bool,
    new_playlist_input: Entity<TextInput>,
    creating_playlist: bool,
    #[allow(dead_code)]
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
    avatar_uploading: bool,
    oauth_accounts: Vec<ApiOAuthAccount>,
    connect_devices: Vec<ApiConnectDevice>,

    // Native Audio Player, Windows SMTC Media Keys & 120fps Lyrics
    audio: AudioEngine,
    media_bridge: Option<SystemMediaBridge>,
    audio_loading: bool,
    play_request_id: u64,
    video_id_cache: HashMap<String, String>,
    yt_connected: bool,
    yt_auth_challenge: Option<DeviceAuthChallenge>,
    yt_auth_loading: bool,
    yt_skip_prompt_open: bool,
    yt_skip_prompt_dismissed: bool,
    yt_skip_prompt_rev: u64,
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
    lyrics_manual_offset: f32,
    lyrics_last_scroll: Option<Instant>,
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

    // Queue drawer, Right-Click Context Menu, Settings/Player Hover & Animation State
    // Audio FX & Windows-style Tools Tray Popover
    tray_open: bool,
    tray_anim_rev: u64,
    tray_view: TrayView,
    tray_view_rev: u64,
    fx_speed: f32,
    fx_pitch_st: f32,
    fx_link_speed_pitch: bool,
    fx_keep_across_tracks: bool,
    fx_reverb: bool,
    fx_speed_bounds: Option<Bounds<Pixels>>,
    fx_pitch_bounds: Option<Bounds<Pixels>>,
    dragging_speed: bool,
    dragging_pitch: bool,
    // 10-Band Studio Equalizer
    eq_enabled: bool,
    eq_bands: [f32; 10],
    eq_preset_name: &'static str,
    eq_category: EqCategory,
    eq_band_bounds: [Option<Bounds<Pixels>>; 10],
    dragging_eq_band: Option<usize>,
    // Visual Lyrics Studio (Completely separate from Classic Lyrics!)
    visual_open: bool,
    visual_lyrics_mode: VisualLyricsMode,
    pending_visual_mode: Option<VisualLyricsMode>,
    visual_mode_rev: u64,
    queue_open: bool,
    queue_anim_rev: u64,
    context_menu: Option<TrackContextMenu>,
    context_menu_rev: u64,
    settings_anim_rev: u64,
    seek_hover: bool,
    vol_hover: bool,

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
            search_bundle: YtmSearchBundle::default(),
            search_tab: SearchTab::All,
            search_tab_rev: 1,
            search_loading: false,
            search_error: None,
            last_query: String::new(),
            active_genre: None,
            recent_searches: Vec::new(),
            active_artist: None,
            artist_loading: false,
            active_collection: None,
            collection_loading: false,
            playlists: Vec::new(),
            playlist_covers: HashMap::new(),
            playlist_counts: HashMap::new(),
            library_filter: LibraryFilter::All,
            library_anim_rev: 1,
            library_grid_mode: true,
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
            avatar_uploading: false,
            oauth_accounts: Vec::new(),
            connect_devices: Vec::new(),
            audio: AudioEngine::new(),
            media_bridge: None,
            audio_loading: false,
            play_request_id: 0,
            video_id_cache: HashMap::new(),
            yt_connected: youtube::is_youtube_connected(),
            yt_auth_challenge: None,
            yt_auth_loading: false,
            yt_skip_prompt_open: false,
            yt_skip_prompt_dismissed: false,
            yt_skip_prompt_rev: 0,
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
            lyrics_manual_offset: 0.0,
            lyrics_last_scroll: None,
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
            tray_open: false,
            tray_anim_rev: 0,
            tray_view: TrayView::Menu,
            tray_view_rev: 0,
            fx_speed: 1.0,
            fx_pitch_st: 0.0,
            fx_link_speed_pitch: true,
            fx_keep_across_tracks: true,
            fx_reverb: false,
            fx_speed_bounds: None,
            fx_pitch_bounds: None,
            dragging_speed: false,
            dragging_pitch: false,
            eq_enabled: false,
            eq_bands: [0.0; 10],
            eq_preset_name: "Flat",
            eq_category: EqCategory::Enhance,
            eq_band_bounds: [None; 10],
            dragging_eq_band: None,
            visual_open: false,
            visual_lyrics_mode: VisualLyricsMode::Tunnel,
            pending_visual_mode: None,
            visual_mode_rev: 0,
            queue_open: false,
            queue_anim_rev: 0,
            context_menu: None,
            context_menu_rev: 0,
            settings_anim_rev: 1,
            seek_hover: false,
            vol_hover: false,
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

    fn has_syllable_lyrics(&self) -> bool {
        visual_lyrics::has_syllable_lyrics(self.current_lyrics.as_ref())
    }

    fn sync_window_chrome_for_lyrics(&self, cx: &mut Context<Self>) {
        let dark_chrome =
            self.lyrics_open || (self.visual_open && !self.visual_lyrics_mode.is_light_canvas());
        self.window_chrome
            .update(cx, |wc, cx| wc.set_dark(dark_chrome, cx));
    }

    fn set_lyrics_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.visual_open = false;
            self.pending_visual_mode = None;
        }
        if self.lyrics_open != open {
            self.lyrics_open = open;
            self.lyrics_anim_rev = self.lyrics_anim_rev.wrapping_add(1);
            self.sync_window_chrome_for_lyrics(cx);
            cx.notify();
        }
    }

    fn set_visual_open(&mut self, open: bool, cx: &mut Context<Self>) {
        if open {
            self.lyrics_open = false;
            self.tray_open = false;
        } else {
            self.pending_visual_mode = None;
        }
        if self.visual_open != open {
            self.visual_open = open;
            self.visual_mode_rev = self.visual_mode_rev.wrapping_add(1);
            self.sync_window_chrome_for_lyrics(cx);
            cx.notify();
        }
    }

    fn open_visual_lyrics_mode(&mut self, mode: VisualLyricsMode, cx: &mut Context<Self>) {
        let Some(track) = self.current_track.clone() else {
            self.show_toast("Select a track first", true, cx);
            return;
        };
        if self.current_lyrics.is_none() {
            // Track was selected/restored but lyrics haven't been loaded yet (e.g. before pressing Play)!
            self.pending_visual_mode = Some(mode);
            self.tray_open = false;
            if !self.lyrics_loading {
                self.fetch_lyrics_for(&track, cx);
            }
            self.show_toast("Loading syllable lyrics...", false, cx);
            cx.notify();
            return;
        }
        if !self.has_syllable_lyrics() {
            self.show_toast(
                "Syllable-synced lyrics required for Visual Lyrics",
                true,
                cx,
            );
            return;
        }
        self.visual_lyrics_mode = mode;
        self.visual_mode_rev = self.visual_mode_rev.wrapping_add(1);
        self.lyrics_open = false;
        self.tray_open = false;
        self.visual_open = true;
        self.sync_window_chrome_for_lyrics(cx);
        cx.notify();
    }

    fn navigate(&mut self, target: Page, cx: &mut Context<Self>) {
        self.set_lyrics_open(false, cx);
        self.set_visual_open(false, cx);
        if self.page == target {
            return;
        }
        self.nav_history.truncate(self.nav_pos + 1);
        self.nav_history.push(target.clone());
        self.nav_pos = self.nav_history.len() - 1;
        self.apply_page(target, cx);
    }

    fn go_back(&mut self, cx: &mut Context<Self>) {
        if self.visual_open {
            self.set_visual_open(false, cx);
            return;
        }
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
            Page::Artist(id) => {
                self.fetch_artist_detail(id, cx);
            }
            Page::Album(id) | Page::ExternalPlaylist(id) => {
                self.fetch_collection_detail(id, cx);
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
                                accent_rgbs: amb_data.accent_rgbs,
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

            // Preload first 4 unique cover URLs + track counts for every playlist (Spotify-style 2×2 mosaics!)
            let mut pl_covers_map: HashMap<String, Vec<String>> = HashMap::new();
            let mut pl_counts_map: HashMap<String, usize> = HashMap::new();
            for pl in playlists.iter().take(12) {
                if let Ok((_, items)) = api::fetch_playlist_detail(&token, &pl.id) {
                    pl_counts_map.insert(pl.id.clone(), items.len());
                    let mut uniq: Vec<String> = Vec::new();
                    for item in &items {
                        if let Some(u) = &item.track.cover_url {
                            if !u.is_empty() && !uniq.contains(u) {
                                uniq.push(u.clone());
                                if uniq.len() >= 4 {
                                    break;
                                }
                            }
                        }
                    }
                    pl_covers_map.insert(pl.id.clone(), uniq);
                }
            }

            // Genuine ML recommendations via YouTube Music Radio (RDAMVM) seeded from the user's
            // ACTUAL most recent or liked track — ZERO hardcoded fake artist queries!
            let mut radio_vids: Vec<(String, String)> = Vec::new();
            if recs.len() < 12 {
                let seed_track = history.first().cloned().or_else(|| {
                    likes.first().map(|l| ApiTrack {
                        id: l.target_id.clone(),
                        title: l
                            .metadata
                            .get("title")
                            .and_then(|v| v.as_str())
                            .unwrap_or("")
                            .to_string(),
                        artists: l
                            .metadata
                            .get("artists")
                            .and_then(|v| v.as_array())
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default(),
                        album: None,
                        duration_ms: 0,
                        cover_url: None,
                    })
                });
                if let Some(seed) = seed_track.filter(|t| !t.title.is_empty()) {
                    if let Ok(seed_vid) = youtube::find_youtube_video_id(&seed) {
                        if let Ok(radio_items) = youtube::fetch_radio_tracks(&seed_vid, 18) {
                            for (vid, t) in radio_items {
                                if !recs.iter().any(|r| r.id == t.id) {
                                    radio_vids.push((t.id.clone(), vid));
                                    recs.push(t);
                                }
                            }
                        }
                    }
                }
            }

            let accounts = api::fetch_oauth_accounts(&token).unwrap_or_default();
            let devices = api::fetch_connect_devices(&token).unwrap_or_default();
            (
                playlists,
                pl_covers_map,
                pl_counts_map,
                likes,
                history,
                recs,
                radio_vids,
                accounts,
                devices,
            )
        });

        cx.spawn(async move |this, cx| {
            let (
                playlists,
                pl_covers_map,
                pl_counts_map,
                likes,
                history,
                recs,
                radio_vids,
                accounts,
                devices,
            ) = task.await;
            let _ = this.update(cx, |view, cx| {
                for (tid, vid) in radio_vids {
                    view.video_id_cache.insert(tid, vid);
                }
                let mut all_pl_urls: Vec<String> =
                    playlists.iter().filter_map(|p| p.cover_url.clone()).collect();
                for urls in pl_covers_map.values() {
                    all_pl_urls.extend(urls.iter().cloned());
                }
                view.playlists = playlists;
                view.playlist_covers = pl_covers_map;
                view.playlist_counts = pl_counts_map;
                for u in all_pl_urls {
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
                        let first_for_lyrics = first.clone();
                        view.current_track = Some(first);
                        view.fetch_lyrics_for(&first_for_lyrics, cx);
                        view.queue = if !view.recent_tracks.is_empty() {
                            view.recent_tracks.clone()
                        } else if !view.recommendations.is_empty() {
                            view.recommendations.clone()
                        } else {
                            view.liked_tracks.clone()
                        };
                    }
                }
                cx.emit(HomeViewEvent::InitialDataLoaded);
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
        let total_h: f32 = heights.iter().sum();
        let y_before: f32 = heights[..active_idx].iter().sum();

        // Smoothly decay manual wheel offset back to live sync after 4s of inactivity
        if let Some(last_s) = self.lyrics_last_scroll {
            if last_s.elapsed() > Duration::from_secs(4) {
                let decay = 1.0 - (-dt_s * 6.0).exp();
                self.lyrics_manual_offset *= 1.0 - decay;
                if self.lyrics_manual_offset.abs() < 0.5 {
                    self.lyrics_manual_offset = 0.0;
                    self.lyrics_last_scroll = None;
                }
            }
        }

        let min_scroll_y = (m.anchor_y - total_h).min(m.anchor_y);
        let max_scroll_y = m.anchor_y + 40.0;
        let target_y = (m.anchor_y - y_before + self.lyrics_manual_offset)
            .clamp(min_scroll_y, max_scroll_y);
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
            self.lyrics_scroll_y =
                (self.lyrics_scroll_y + self.lyrics_scroll_vel * dt_s).clamp(min_scroll_y - 40.0, max_scroll_y + 40.0);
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
                .read_with(cx, |view, _| {
                    if view.lyrics_open || view.visual_open {
                        8
                    } else {
                        16
                    }
                })
                .unwrap_or(16);
            cx.background_executor()
                .timer(Duration::from_millis(interval_ms))
                .await;
            let keep_going = this.update(cx, |view, cx| {
                let now = Instant::now();
                let dt_s = now.duration_since(view.last_tick).as_secs_f32().clamp(0.001, 0.05);
                let dt_ms = (dt_s as f64) * 1000.0;
                view.last_tick = now;

                if view.lyrics_open || view.visual_open {
                    view.anim_time_s += dt_s;
                }

                // Poll Windows SMTC hardware media keys (Play / Pause / Next / Prev / Stop)
                let media_actions = view
                    .media_bridge
                    .as_ref()
                    .map(|b| b.poll_actions())
                    .unwrap_or_default();
                for act in media_actions {
                    match act {
                        SystemMediaAction::Play => {
                            if !view.is_playing {
                                view.toggle_play_pause(cx);
                            }
                        }
                        SystemMediaAction::Pause => {
                            if view.is_playing {
                                view.toggle_play_pause(cx);
                            }
                        }
                        SystemMediaAction::Toggle => view.toggle_play_pause(cx),
                        SystemMediaAction::Next => view.play_next(cx),
                        SystemMediaAction::Previous => view.play_prev(cx),
                        SystemMediaAction::Stop => {
                            if view.is_playing {
                                view.toggle_play_pause(cx);
                            }
                            view.position_ms = 0;
                            view.display_pos_ms = 0.0;
                            view.audio.seek(0);
                            cx.notify();
                        }
                    }
                }

                if view.audio.take_finished() {
                    let expected_dur = view
                        .current_track
                        .as_ref()
                        .map(|t| t.duration_ms)
                        .unwrap_or(0);
                    let stopped_early = expected_dur > 25_000
                        && view.position_ms > 2_000
                        && view.position_ms + 12_000 < expected_dur;
                    if stopped_early {
                        // Evict cached videoId so replaying this track resolves a fresh full stream!
                        if let Some(cur) = &view.current_track {
                            view.video_id_cache.remove(&cur.id);
                        }
                        if !view.yt_connected && !view.yt_skip_prompt_dismissed {
                            view.yt_skip_prompt_open = true;
                            view.yt_skip_prompt_rev = view.yt_skip_prompt_rev.wrapping_add(1);
                        }
                    }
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

                let mut needs_redraw = view.lyrics_open || view.visual_open;
                if view.is_playing && !view.seeking && view.audio.has_track() {
                    view.display_pos_ms += dt_ms * (view.fx_speed as f64);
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
        self.run_search_query(query, cx);
    }

    fn run_search_query(&mut self, query: String, cx: &mut Context<Self>) {
        let q = query.trim().to_string();
        if q.is_empty() {
            return;
        }
        self.search_input.update(cx, |inp, cx| inp.set_value(q.clone(), cx));
        self.recent_searches.retain(|s| !s.eq_ignore_ascii_case(&q));
        self.recent_searches.insert(0, q.clone());
        self.recent_searches.truncate(8);

        self.search_loading = true;
        self.search_error = None;
        self.active_genre = None;
        self.last_query = q.clone();
        cx.notify();

        let token = self.token.clone();
        let q_ent = q.clone();
        let task = cx.background_executor().spawn(async move {
            let t_rich = std::thread::spawn(move || youtube::search_rich_entities(&q_ent));
            let songs = api::search_tracks(&token, &q);
            let bundle = t_rich.join().unwrap_or_default();
            (songs, bundle)
        });

        cx.spawn(async move |this, cx| {
            let (songs_res, bundle) = task.await;
            let _ = this.update(cx, |view, cx| {
                view.search_loading = false;
                for a in &bundle.artists {
                    if let Some(u) = &a.avatar_url {
                        view.ensure_image_loaded(u, false, cx);
                    }
                }
                for al in &bundle.albums {
                    if let Some(u) = &al.cover_url {
                        view.ensure_image_loaded(u, false, cx);
                    }
                }
                for pl in &bundle.playlists {
                    if let Some(u) = &pl.cover_url {
                        view.ensure_image_loaded(u, false, cx);
                    }
                }
                view.search_bundle = bundle;
                match songs_res {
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

    fn open_artist(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::Artist(browse_id), cx);
    }

    fn open_artist_by_name(&mut self, name: String, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.navigate(Page::Artist(format!("name:{trimmed}")), cx);
    }

    fn open_album(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::Album(browse_id), cx);
    }

    fn open_external_playlist(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::ExternalPlaylist(browse_id), cx);
    }

    fn fetch_artist_detail(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.artist_loading = true;
        self.active_artist = None;
        cx.notify();

        let task = cx.background_executor().spawn(async move {
            if let Some(name) = browse_id.strip_prefix("name:") {
                youtube::fetch_artist_by_name(name)
            } else {
                youtube::fetch_artist_detail(&browse_id)
            }
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.artist_loading = false;
                match res {
                    Ok(detail) => {
                        if let Some(u) = &detail.banner_url {
                            view.ensure_image_loaded(u, false, cx);
                        }
                        let song_tracks: Vec<ApiTrack> =
                            detail.top_songs.iter().map(|(_, t)| t.clone()).collect();
                        for (vid, t) in &detail.top_songs {
                            view.video_id_cache.insert(t.id.clone(), vid.clone());
                        }
                        view.preload_track_covers(&song_tracks, cx);
                        for al in detail.albums.iter().chain(detail.singles.iter()) {
                            if let Some(u) = &al.cover_url {
                                view.ensure_image_loaded(u, false, cx);
                            }
                        }
                        for pl in &detail.playlists {
                            if let Some(u) = &pl.cover_url {
                                view.ensure_image_loaded(u, false, cx);
                            }
                        }
                        for ra in &detail.related_artists {
                            if let Some(u) = &ra.avatar_url {
                                view.ensure_image_loaded(u, false, cx);
                            }
                        }
                        view.active_artist = Some(detail);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn fetch_collection_detail(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.collection_loading = true;
        self.active_collection = None;
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { youtube::fetch_collection_detail(&browse_id) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.collection_loading = false;
                match res {
                    Ok(detail) => {
                        if let Some(u) = &detail.cover_url {
                            view.ensure_image_loaded(u, false, cx);
                        }
                        let tracks: Vec<ApiTrack> =
                            detail.tracks.iter().map(|(_, t)| t.clone()).collect();
                        for (vid, t) in &detail.tracks {
                            view.video_id_cache.insert(t.id.clone(), vid.clone());
                        }
                        view.preload_track_covers(&tracks, cx);
                        view.active_collection = Some(detail);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn browse_genre(&mut self, genre: String, cx: &mut Context<Self>) {
        self.search_loading = true;
        self.search_error = None;
        self.active_genre = Some(genre.clone());
        self.search_bundle = YtmSearchBundle::default();
        self.search_tab = SearchTab::All;
        self.last_query.clear();
        cx.notify();

        let g_req = genre.clone();
        let task = cx
            .background_executor()
            .spawn(async move { youtube::fetch_genre_tracks(&g_req, 24) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.search_loading = false;
                match result {
                    Ok(items) => {
                        let tracks: Vec<ApiTrack> = items.iter().map(|(_, t)| t.clone()).collect();
                        for (vid, t) in items {
                            view.video_id_cache.insert(t.id.clone(), vid);
                        }
                        view.preload_track_covers(&tracks, cx);
                        view.search_results = tracks;
                    }
                    Err(e) => {
                        view.search_error = Some(e);
                        view.search_results.clear();
                    }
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
        let pid = playlist_id.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_playlist_detail(&token, &pid) });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.playlist_loading = false;
                match result {
                    Ok((pl, items)) => {
                        if let Some(url) = &pl.cover_url {
                            view.ensure_image_loaded(url, false, cx);
                        }
                        let tracks: Vec<ApiTrack> =
                            items.iter().map(|i| i.track.clone()).collect();
                        view.preload_track_covers(&tracks, cx);
                        let mut uniq: Vec<String> = Vec::new();
                        for t in &tracks {
                            if let Some(u) = &t.cover_url {
                                if !u.is_empty() && !uniq.contains(u) {
                                    uniq.push(u.clone());
                                    if uniq.len() >= 4 {
                                        break;
                                    }
                                }
                            }
                        }
                        view.playlist_covers.insert(pl.id.clone(), uniq);
                        view.playlist_counts.insert(pl.id.clone(), items.len());
                        view.active_playlist = Some(pl);
                        view.active_playlist_items = items;
                    }
                    Err(e) => {
                        view.show_toast(e, true, cx);
                    }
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

    fn open_track_menu(
        &mut self,
        track: ApiTrack,
        pos: gpui::Point<Pixels>,
        removable_item_id: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let px_x: f32 = pos.x.into();
        let px_y: f32 = pos.y.into();
        let menu_w = 248.0f32;
        let menu_h = 330.0f32;
        let clamped_x = px_x.clamp(12.0, (self.viewport_w - menu_w - 14.0).max(12.0));
        let clamped_y = px_y.clamp(56.0, (self.viewport_h - menu_h - 14.0).max(56.0));
        self.context_menu_rev = self.context_menu_rev.wrapping_add(1);
        self.context_menu = Some(TrackContextMenu {
            track,
            x: clamped_x,
            y: clamped_y,
            removable_item_id,
            show_playlists: false,
            rev: self.context_menu_rev,
        });
        cx.notify();
    }

    fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        if self.queue_open {
            self.queue_anim_rev = self.queue_anim_rev.wrapping_add(1);
        }
        cx.notify();
    }

    fn queue_play_next(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let title = track.title.clone();
        if let Some(cur) = &self.current_track {
            if let Some(pos) = self.queue.iter().position(|t| t.id == cur.id) {
                self.queue.insert(pos + 1, track);
            } else {
                self.queue.insert(0, track);
            }
        } else {
            self.queue.insert(0, track);
        }
        self.show_toast(format!("Playing next: {title}"), false, cx);
        cx.notify();
    }

    fn queue_add_end(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let title = track.title.clone();
        self.queue.push(track);
        self.show_toast(format!("Added \"{title}\" to queue"), false, cx);
        cx.notify();
    }

    fn remove_from_queue(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.queue.len() {
            self.queue.remove(idx);
            cx.notify();
        }
    }

    fn clear_upcoming_queue(&mut self, cx: &mut Context<Self>) {
        if let Some(cur) = self.current_track.clone() {
            self.queue = vec![cur];
        } else {
            self.queue.clear();
        }
        self.show_toast("Cleared upcoming queue", false, cx);
        cx.notify();
    }

    /// Plays a searched track immediately and silently fills Up Next with real YouTube Music
    /// ML similar-style tracks instead of raw search results (e.g. searching "Space Song"
    /// queues dreamy indie/shoegaze tracks in the same vibe, never 15 remixes of "Space Song").
    fn play_track_with_similar_queue(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let cached_vid = self
            .video_id_cache
            .get(&track.id)
            .cloned()
            .or_else(|| track.id.strip_prefix("yt:").map(String::from));
        self.play_track(track.clone(), Some(vec![track.clone()]), cx);
        let req_id = self.play_request_id;

        let seed_title_norm = track.title.to_lowercase().trim().to_string();
        let seed_artist_norm = track
            .artists
            .first()
            .map(|a| a.to_lowercase().trim().to_string())
            .unwrap_or_default();
        let track_for_seed = track;

        let task = cx.background_executor().spawn(async move {
            let seed_vid = match cached_vid {
                Some(v) => v,
                None => youtube::find_youtube_video_id(&track_for_seed)?,
            };
            youtube::fetch_radio_tracks(&seed_vid, 18)
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                // Ignore if user already started another track
                if view.play_request_id != req_id {
                    return;
                }
                if let Ok(items) = res {
                    let tracks: Vec<ApiTrack> = items.iter().map(|(_, t)| t.clone()).collect();
                    view.preload_track_covers(&tracks, cx);
                    for (vid, t) in items {
                        view.video_id_cache.insert(t.id.clone(), vid);
                        let t_title = t.title.to_lowercase().trim().to_string();
                        let t_artist = t
                            .artists
                            .first()
                            .map(|a| a.to_lowercase().trim().to_string())
                            .unwrap_or_default();
                        let is_same_as_seed =
                            t_title == seed_title_norm && t_artist == seed_artist_norm;
                        let already_queued = view.queue.iter().any(|q| {
                            q.id == t.id
                                || (q.title.eq_ignore_ascii_case(&t.title)
                                    && q.artists.first() == t.artists.first())
                        });
                        if !is_same_as_seed && !already_queued {
                            view.queue.push(t);
                        }
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn start_track_radio(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let seed_title = track.title.clone();
        let cached_vid = self
            .video_id_cache
            .get(&track.id)
            .cloned()
            .or_else(|| track.id.strip_prefix("yt:").map(String::from));
        self.play_track(track.clone(), Some(vec![track.clone()]), cx);
        self.show_toast(format!("Starting radio from \"{seed_title}\"..."), false, cx);

        let track_for_seed = track.clone();
        let task = cx.background_executor().spawn(async move {
            let seed_vid = match cached_vid {
                Some(v) => v,
                None => youtube::find_youtube_video_id(&track_for_seed)?,
            };
            youtube::fetch_radio_tracks(&seed_vid, 20)
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(items) => {
                    let tracks: Vec<ApiTrack> = items.iter().map(|(_, t)| t.clone()).collect();
                    view.preload_track_covers(&tracks, cx);
                    let mut added = 0usize;
                    for (vid, t) in items {
                        view.video_id_cache.insert(t.id.clone(), vid);
                        if !view.queue.iter().any(|q| q.id == t.id) {
                            view.queue.push(t);
                            added += 1;
                        }
                    }
                    if added > 0 {
                        view.show_toast(format!("Radio ready • {added} recommended tracks"), false, cx);
                    }
                    cx.notify();
                }
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    fn play_shuffled(&mut self, tracks: Vec<ApiTrack>, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        self.shuffle = true;
        let salt = self.last_tick.elapsed().subsec_nanos() as usize;
        let start_idx = salt % tracks.len();
        let first = tracks[start_idx].clone();
        self.play_track(first, Some(tracks), cx);
    }

    fn sync_system_media(&mut self) {
        if let Some(bridge) = &mut self.media_bridge {
            if let Some(cur) = &self.current_track {
                let artist = cur.artist_line();
                bridge.set_metadata(
                    &cur.title,
                    &artist,
                    cur.album.as_deref(),
                    cur.cover_url.as_deref(),
                    cur.duration_ms,
                );
            }
            bridge.set_playback(self.is_playing);
        }
    }

    fn add_track_to_specific_playlist(
        &mut self,
        playlist_id: String,
        playlist_name: String,
        track: ApiTrack,
        cx: &mut Context<Self>,
    ) {
        let token = self.token.clone();
        let tid = track.id.clone();
        let pid = playlist_id.clone();
        let pname = playlist_name.clone();
        let track_cover = track.cover_url.clone();

        let task = cx
            .background_executor()
            .spawn(async move { api::add_track_to_playlist(&token, &pid, &tid) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => {
                    *view.playlist_counts.entry(playlist_id.clone()).or_insert(0) += 1;
                    if let Some(u) = track_cover {
                        if !u.is_empty() {
                            let covers = view.playlist_covers.entry(playlist_id.clone()).or_default();
                            if covers.len() < 4 && !covers.contains(&u) {
                                covers.push(u.clone());
                                view.ensure_image_loaded(&u, false, cx);
                            }
                        }
                    }
                    if view.active_playlist.as_ref().map(|p| p.id.as_str())
                        == Some(playlist_id.as_str())
                    {
                        view.fetch_playlist_contents(playlist_id, cx);
                    }
                    view.show_toast(format!("Added to \"{pname}\""), false, cx);
                }
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    #[allow(dead_code)]
    fn add_track_to_target_playlist(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        if self.playlists.is_empty() {
            self.show_toast("Create a playlist in Library first", true, cx);
            return;
        }
        let idx = self.add_target_playlist_idx % self.playlists.len();
        let target = self.playlists[idx].clone();
        self.add_track_to_specific_playlist(target.id, target.name, track, cx);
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

    fn pick_and_upload_avatar(&mut self, cx: &mut Context<Self>) {
        if self.avatar_uploading {
            return;
        }
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose profile picture (JPG, PNG, WebP)".into()),
        });
        let token = self.token.clone();

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |view, cx| {
                view.avatar_uploading = true;
                cx.notify();
            });

            let upload_res = cx
                .background_executor()
                .spawn(async move {
                    let bytes = std::fs::read(&path)
                        .map_err(|e| format!("Could not read image file: {e}"))?;
                    api::upload_avatar(&token, &bytes)
                })
                .await;

            let _ = this.update(cx, |view, cx| {
                view.avatar_uploading = false;
                match upload_res {
                    Ok(new_url) => {
                        view.image_cache.remove(&new_url);
                        view.image_inflight.remove(&new_url);
                        view.user.avatar_url = Some(new_url);
                        view.ensure_user_avatar_loaded(cx);
                        view.show_toast("Profile picture updated", false, cx);
                    }
                    Err(e) => view.show_toast(e, true, cx),
                }
                cx.notify();
            });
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
        if !self.fx_keep_across_tracks && self.has_active_fx() {
            self.fx_speed = 1.0;
            self.fx_pitch_st = 0.0;
            self.fx_reverb = false;
            self.sync_audio_fx();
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
        let cached_vid = self
            .video_id_cache
            .get(&track_id)
            .cloned()
            .or_else(|| track_id.strip_prefix("yt:").map(String::from));
        let quality = self.settings_audio_quality.clone();
        let volume = if self.muted { 0.0 } else { self.volume };

        self.audio.stop();
        self.current_track = Some(track.clone());
        self.audio_loading = true;
        self.is_playing = false;
        self.position_ms = 0;
        self.display_pos_ms = 0.0;
        self.lyrics_scroll_init = false;
        self.lyrics_manual_offset = 0.0;
        self.lyrics_last_scroll = None;
        self.lyrics_line_focus.clear();
        self.lyrics_wave_line = None;
        self.lyrics_wave_pos = -3.0;
        self.last_tick = Instant::now();
        self.current_lyrics = None;
        self.lyrics_error = None;
        self.sync_system_media();
        self.fetch_lyrics_for(&track, cx);
        cx.notify();

        let track_for_yt = track.clone();
        let token_for_fallback = self.token.clone();
        let tid_for_fallback = track_id.clone();
        let task = cx.background_executor().spawn(async move {
            match youtube::resolve_track_audio_with_fallback(&track_for_yt, cached_vid, &quality) {
                Ok((vid, resolved, bytes)) => {
                    Ok::<_, String>((vid, resolved.duration_ms, resolved.is_partial_preview, bytes))
                }
                Err(yt_err) => {
                    if !tid_for_fallback.starts_with("yt:") {
                        if let Ok(srv) = api::resolve_track_stream(
                            &token_for_fallback,
                            &tid_for_fallback,
                            &quality,
                        ) {
                            if let Ok(srv_bytes) =
                                youtube::download_direct_url(&srv.url, srv.headers.as_ref())
                            {
                                return Ok::<_, String>((String::new(), 0, false, srv_bytes));
                            }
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
                    Ok((vid, stream_dur_ms, is_partial, bytes)) => {
                        if is_partial {
                            if !view.yt_connected && !view.yt_skip_prompt_dismissed {
                                view.yt_skip_prompt_open = true;
                                view.yt_skip_prompt_rev = view.yt_skip_prompt_rev.wrapping_add(1);
                            } else {
                                view.show_toast(
                                    "Stream was throttled by YouTube (partial audio).",
                                    true,
                                    cx,
                                );
                            }
                        } else if !vid.is_empty() {
                            view.video_id_cache.insert(track_id.clone(), vid);
                        }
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
                        view.sync_system_media();

                        if !track_for_history.id.starts_with("yt:") {
                            cx.background_executor()
                                .spawn(async move {
                                    api::record_history(
                                        &token_for_history,
                                        &track_for_history,
                                        15_000,
                                    );
                                })
                                .detach();
                        }
                    }
                    Err(e) => {
                        view.is_playing = false;
                        view.sync_system_media();
                        if !view.yt_connected && !view.yt_skip_prompt_dismissed {
                            view.yt_skip_prompt_open = true;
                            view.yt_skip_prompt_rev = view.yt_skip_prompt_rev.wrapping_add(1);
                        }
                        view.show_toast(e, true, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Detects NetEase/QQ Music/metadata credit lines prepended to synced lyrics
    /// (e.g. "作词 : ...", "作曲 : ...", "制作人 : ...", "Producer: ...").
    fn is_lyrics_credit_line(text: &str) -> bool {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            return false;
        }
        // Check for colon (ASCII ':' or full-width '：') near the start of the line
        let colon_pos = trimmed.find(':').or_else(|| trimmed.find('：'));
        let Some(pos) = colon_pos else {
            return false;
        };
        let label = trimmed[..pos].trim();
        let label_lower = label.to_lowercase();
        const CJK_LABELS: &[&str] = &[
            "作词", "作詞", "作曲", "编曲", "編曲", "制作人", "製作人", "监制", "監製",
            "混音", "母带", "母帶", "录音", "錄音", "和声", "和聲", "演唱", "歌手",
            "词", "詞", "曲", "词曲", "詞曲", "原唱", "出品", "发行", "發行",
            "统筹", "統籌", "企划", "企劃", "吉他", "贝斯", "貝斯", "鼓", "键盘", "鍵盤",
            "弦乐", "弦樂", "配唱", "人声", "人聲", "词/曲", "作词/作曲",
        ];
        if CJK_LABELS.iter().any(|&k| label == k) {
            return true;
        }
        const EN_LABELS: &[&str] = &[
            "op", "sp", "lyricist", "lyrics", "lyrics by", "composer", "composed by",
            "producer", "produced by", "written by", "writer", "arranged by", "arranger",
            "mixed by", "mixing", "mastered by", "mastering", "vocals by", "songwriter",
            "executive producer", "recording", "recorded by",
        ];
        EN_LABELS.iter().any(|&k| label_lower == k)
    }

    fn fetch_lyrics_for(&mut self, track: &ApiTrack, cx: &mut Context<Self>) {
        self.lyrics_loading = true;
        self.lyrics_error = None;
        let token = self.token.clone();
        let tid = track.id.clone();
        let fallback_query = format!("{} {}", track.title, track.artist_line());
        let task = cx.background_executor().spawn(async move {
            let resolved_tid = if tid.starts_with("yt:") {
                api::search_tracks(&token, &fallback_query)
                    .ok()
                    .and_then(|v| v.into_iter().next())
                    .map(|t| t.id)
                    .ok_or_else(|| "Lyrics unavailable for this radio track.".to_string())?
            } else {
                tid.clone()
            };
            api::fetch_lyrics(&token, &resolved_tid).map(|l| (tid, l))
        });

        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |view, cx| {
                view.lyrics_loading = false;
                match result {
                    Ok((tid, mut lyrics)) => {
                        if view.current_track.as_ref().map(|t| t.id.as_str()) == Some(tid.as_str())
                        {
                            // Strip NetEase / QQ Music / metadata credit lines ("作词 : ...", "作曲 : ...", "制作人 : ...")
                            lyrics
                                .synced_lines
                                .retain(|l| l.is_instrumental || !Self::is_lyrics_credit_line(&l.text));
                            if let Some(plain) = &lyrics.plain_text {
                                let cleaned: String = plain
                                    .lines()
                                    .filter(|line| !Self::is_lyrics_credit_line(line))
                                    .collect::<Vec<_>>()
                                    .join("\n");
                                lyrics.plain_text = if cleaned.trim().is_empty() {
                                    None
                                } else {
                                    Some(cleaned)
                                };
                            }

                            // Detect unsynced / bogus-zero-timestamp synced_lines (e.g. every line has startMs == 0):
                            // Without this check, `rposition(effective_ms >= start_ms)` snaps to the VERY LAST line at 00:01!
                            let non_zero_count =
                                lyrics.synced_lines.iter().filter(|l| l.start_ms > 0).count();
                            let has_real_sync = lyrics.sync_type != "none"
                                && lyrics.synced_lines.len() >= 2
                                && non_zero_count * 2 >= lyrics.synced_lines.len();

                            if !has_real_sync {
                                if lyrics
                                    .plain_text
                                    .as_deref()
                                    .map(|s| s.trim().is_empty())
                                    .unwrap_or(true)
                                    && !lyrics.synced_lines.is_empty()
                                {
                                    let joined = lyrics
                                        .synced_lines
                                        .iter()
                                        .filter(|l| !l.is_instrumental && !l.text.trim().is_empty())
                                        .map(|l| l.text.as_str())
                                        .collect::<Vec<_>>()
                                        .join("\n");
                                    if !joined.is_empty() {
                                        lyrics.plain_text = Some(joined);
                                    }
                                }
                                lyrics.synced_lines.clear();
                            } else {
                                // Ensure strictly sorted ascending timestamps and strip duplicate 0ms lines
                                lyrics.synced_lines.sort_by_key(|l| l.start_ms);
                                let mut seen_zero = false;
                                lyrics.synced_lines.retain(|l| {
                                    if l.start_ms == 0 {
                                        if seen_zero {
                                            return false;
                                        }
                                        seen_zero = true;
                                    }
                                    true
                                });
                            }

                            view.current_lyrics = Some(lyrics);
                            view.lyrics_scroll_init = false;
                            view.lyrics_manual_offset = 0.0;
                            view.lyrics_last_scroll = None;
                            view.lyrics_line_focus.clear();
                            view.lyrics_wave_line = None;
                            view.lyrics_wave_pos = -3.4;
                            if let Some(pending) = view.pending_visual_mode.take() {
                                if view.has_syllable_lyrics() {
                                    view.visual_lyrics_mode = pending;
                                    view.visual_mode_rev = view.visual_mode_rev.wrapping_add(1);
                                    view.lyrics_open = false;
                                    view.visual_open = true;
                                } else {
                                    view.show_toast(
                                        "Syllable-synced lyrics required for Visual Lyrics",
                                        true,
                                        cx,
                                    );
                                }
                            } else if view.visual_open && !view.has_syllable_lyrics() {
                                // Track changed to one without syllable sync -> close Visual Stage cleanly
                                view.visual_open = false;
                            }
                            view.sync_window_chrome_for_lyrics(cx);
                        }
                    }
                    Err(e) => {
                        if view.pending_visual_mode.take().is_some() {
                            view.show_toast("Lyrics unavailable for this track", true, cx);
                        }
                        view.lyrics_error = Some(e);
                    }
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
                self.sync_system_media();
                cx.notify();
            } else {
                self.audio.play();
                self.is_playing = true;
                self.last_tick = Instant::now();
                self.sync_system_media();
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

    // ─── Audio FX (Speed, Pitch, Vinyl Link, Stereo Reverb) & Tools Tray ────────

    fn has_active_fx(&self) -> bool {
        (self.fx_speed - 1.0).abs() > 0.005
            || self.fx_pitch_st.abs() > 0.05
            || self.fx_reverb
            || self.eq_enabled
            || self.visual_open
    }

    fn has_active_speed_fx(&self) -> bool {
        (self.fx_speed - 1.0).abs() > 0.005 || self.fx_pitch_st.abs() > 0.05 || self.fx_reverb
    }

    fn sync_eq(&self) {
        self.audio.set_eq(self.eq_enabled, self.eq_bands);
    }

    fn apply_eq_preset(&mut self, name: &'static str, bands: [f32; 10], cx: &mut Context<Self>) {
        self.eq_preset_name = name;
        self.eq_bands = bands;
        self.eq_enabled = name != "Flat" || bands.iter().any(|b| b.abs() > 0.05);
        self.sync_eq();
        cx.notify();
    }

    fn set_eq_band(&mut self, idx: usize, db: f32, cx: &mut Context<Self>) {
        if idx >= 10 {
            return;
        }
        let snapped = (db.clamp(-12.0, 12.0) * 2.0).round() / 2.0;
        self.eq_bands[idx] = snapped;
        self.eq_enabled = true;
        self.eq_preset_name = "Custom";
        self.sync_eq();
        cx.notify();
    }

    fn eq_band_from_mouse_y(&mut self, idx: usize, mouse_y: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.eq_band_bounds[idx] else {
            return;
        };
        let y: f32 = mouse_y.into();
        let top: f32 = bounds.origin.y.into();
        let height: f32 = bounds.size.height.into();
        if height <= 1.0 {
            return;
        }
        let ratio = (1.0 - (y - top) / height).clamp(0.0, 1.0);
        let db = -12.0 + ratio * 24.0;
        self.set_eq_band(idx, db, cx);
    }

    fn reset_eq(&mut self, cx: &mut Context<Self>) {
        self.eq_bands = [0.0; 10];
        self.eq_preset_name = "Flat";
        self.eq_enabled = false;
        self.sync_eq();
        cx.notify();
    }

    fn sync_audio_fx(&self) {
        self.audio.set_fx(
            self.fx_speed,
            self.fx_pitch_st,
            self.fx_link_speed_pitch,
            self.fx_reverb,
        );
    }

    fn set_fx_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        let clamped = (speed.clamp(0.50, 2.00) * 100.0).round() / 100.0;
        self.fx_speed = clamped;
        if self.fx_link_speed_pitch {
            let st = (12.0 * clamped.log2()).clamp(-12.0, 12.0);
            self.fx_pitch_st = (st * 10.0).round() / 10.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    fn set_fx_pitch(&mut self, st: f32, cx: &mut Context<Self>) {
        let clamped = (st.clamp(-12.0, 12.0) * 10.0).round() / 10.0;
        self.fx_pitch_st = clamped;
        if self.fx_link_speed_pitch {
            let spd = 2.0f32.powf(clamped / 12.0).clamp(0.50, 2.00);
            self.fx_speed = (spd * 100.0).round() / 100.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    fn toggle_fx_link(&mut self, cx: &mut Context<Self>) {
        self.fx_link_speed_pitch = !self.fx_link_speed_pitch;
        if self.fx_link_speed_pitch {
            let st = (12.0 * self.fx_speed.log2()).clamp(-12.0, 12.0);
            self.fx_pitch_st = (st * 10.0).round() / 10.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    fn reset_fx(&mut self, cx: &mut Context<Self>) {
        self.fx_speed = 1.0;
        self.fx_pitch_st = 0.0;
        self.fx_reverb = false;
        self.sync_audio_fx();
        cx.notify();
    }

    fn toggle_tray(&mut self, cx: &mut Context<Self>) {
        self.tray_open = !self.tray_open;
        if self.tray_open {
            self.tray_view = TrayView::Menu;
            self.tray_anim_rev = self.tray_anim_rev.wrapping_add(1);
            self.tray_view_rev = self.tray_view_rev.wrapping_add(1);
        }
        cx.notify();
    }

    fn set_tray_view(&mut self, view: TrayView, cx: &mut Context<Self>) {
        if self.tray_view != view {
            self.tray_view = view;
            self.tray_view_rev = self.tray_view_rev.wrapping_add(1);
            cx.notify();
        }
    }

    fn apply_fx_vibe(&mut self, speed: f32, reverb: bool, cx: &mut Context<Self>) {
        self.fx_link_speed_pitch = true;
        self.fx_reverb = reverb;
        self.set_fx_speed(speed, cx);
    }

    fn speed_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.fx_speed_bounds else {
            return;
        };
        let x: f32 = mouse_x.into();
        let left: f32 = bounds.origin.x.into();
        let width: f32 = bounds.size.width.into();
        if width <= 1.0 {
            return;
        }
        let ratio = ((x - left) / width).clamp(0.0, 1.0);
        let speed = 0.50 + ratio * 1.00;
        self.set_fx_speed(speed, cx);
    }

    fn pitch_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.fx_pitch_bounds else {
            return;
        };
        let x: f32 = mouse_x.into();
        let left: f32 = bounds.origin.x.into();
        let width: f32 = bounds.size.width.into();
        if width <= 1.0 {
            return;
        }
        let ratio = ((x - left) / width).clamp(0.0, 1.0);
        let st = -12.0 + ratio * 24.0;
        self.set_fx_pitch(st, cx);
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
                // Luxury analog-grain fallback cover (no generic flat orange gradient!)
                img("images/playlist-empty.jpg")
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px))
                    .into_any_element()
            })
    }

    /// Spotify-style 2×2 4-cover mosaic for playlists with ≥4 tracks, single cover for 1–3 tracks,
    /// and our custom fine film-grain artwork (`images/playlist-empty.jpg`) for empty playlists!
    fn render_playlist_art(
        &self,
        pl: &ApiPlaylist,
        size_px: f32,
        radius_px: f32,
    ) -> gpui::Div {
        if let Some(url) = pl.cover_url.as_deref() {
            if let Some(cached) = self.image_cache.get(url).cloned() {
                return div()
                    .size(px(size_px))
                    .flex_shrink_0()
                    .rounded(px(radius_px))
                    .overflow_hidden()
                    .child(
                        img(cached)
                            .size(px(size_px))
                            .object_fit(ObjectFit::Cover)
                            .rounded(px(radius_px)),
                    );
            }
        }

        let tile_urls = self
            .playlist_covers
            .get(&pl.id)
            .cloned()
            .unwrap_or_default();

        if tile_urls.len() >= 4 {
            let half = size_px * 0.5;
            let cell = |idx: usize| {
                let u = &tile_urls[idx];
                let base = if let Some(im) = self.image_cache.get(u).cloned() {
                    img(im).size(px(half)).object_fit(ObjectFit::Cover)
                } else {
                    img("images/playlist-empty.jpg")
                        .size(px(half))
                        .object_fit(ObjectFit::Cover)
                };
                match idx {
                    0 => base.rounded_tl(px(radius_px)),
                    1 => base.rounded_tr(px(radius_px)),
                    2 => base.rounded_bl(px(radius_px)),
                    _ => base.rounded_br(px(radius_px)),
                }
                .into_any_element()
            };
            return div()
                .size(px(size_px))
                .flex_shrink_0()
                .rounded(px(radius_px))
                .overflow_hidden()
                .flex()
                .flex_col()
                .child(
                    div()
                        .w_full()
                        .h(px(half))
                        .flex()
                        .flex_row()
                        .child(cell(0))
                        .child(cell(1)),
                )
                .child(
                    div()
                        .w_full()
                        .h(px(half))
                        .flex()
                        .flex_row()
                        .child(cell(2))
                        .child(cell(3)),
                );
        }

        if let Some(first_url) = tile_urls.first() {
            return self.render_cover(Some(first_url.as_str()), size_px, radius_px);
        }

        // Empty playlist -> luxury analog grain vinyl sleeve cover!
        div()
            .size(px(size_px))
            .flex_shrink_0()
            .rounded(px(radius_px))
            .overflow_hidden()
            .child(
                img("images/playlist-empty.jpg")
                    .size(px(size_px))
                    .object_fit(ObjectFit::Cover)
                    .rounded(px(radius_px)),
            )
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

    // ─── Crisp Uncluttered Track Row (Right-Click + Subtle ••• Context Menu!) ───

    fn render_artist_links(
        &self,
        id_prefix: String,
        artists: &[String],
        text_size: f32,
        text_color: gpui::Rgba,
        hover_color: gpui::Rgba,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        if artists.is_empty() {
            return div()
                .w_full()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_ellipsis()
                .text_size(px(text_size))
                .text_color(text_color)
                .child("Unknown Artist")
                .into_any_element();
        }
        let mut row = div()
            .w_full()
            .overflow_hidden()
            .flex()
            .flex_row()
            .items_center()
            .whitespace_nowrap();
        for (i, artist_name) in artists.iter().enumerate() {
            if i > 0 {
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(text_size))
                        .text_color(text_color)
                        .child(", "),
                );
            }
            let nav_name = artist_name.clone();
            row = row.child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-al-{i}").into()))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(text_size))
                    .text_color(text_color)
                    .hover(move |s| s.text_color(hover_color).underline())
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                        cx.stop_propagation();
                        this.open_artist_by_name(nav_name.clone(), cx);
                    }))
                    .child(artist_name.clone()),
            );
        }
        row.into_any_element()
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
        let artists_vec = track.artists.clone();
        let album = track.album.clone().unwrap_or_default();
        let dur = if track.duration_ms > 0 {
            track.formatted_duration()
        } else {
            "—".to_string()
        };
        let cover_url = track.cover_url.clone();

        let track_play = track.clone();
        let track_rclick = track.clone();
        let rem_rclick = removable_item_id.clone();
        let track_more = track;
        let rem_more = removable_item_id;
        let wide = self.viewport_w >= 1120.0;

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
            .gap(px(14.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    this.open_track_menu(
                        track_rclick.clone(),
                        ev.position,
                        rem_rclick.clone(),
                        cx,
                    );
                }),
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.close_context_menu(cx);
                if queue.is_empty() {
                    this.play_track_with_similar_queue(track_play.clone(), cx);
                } else {
                    this.play_track(track_play.clone(), Some(queue.clone()), cx);
                }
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
            .child(self.render_cover(cover_url.as_deref(), 42.0, 9.0))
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
                    .child(self.render_artist_links(
                        format!("{id_prefix}-r-{idx}"),
                        &artists_vec,
                        12.0,
                        color(TEXT_SECONDARY),
                        color(BRAND_PRIMARY),
                        cx,
                    )),
            )
            // Album Column (wide viewports)
            .when(wide && !album.is_empty(), |d| {
                d.child(
                    div()
                        .w(px(220.0))
                        .flex_shrink_0()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_size(px(12.0))
                        .text_color(color(TEXT_MUTED))
                        .child(album),
                )
            })
            // Subtle Liked indicator only if liked (zero permanent icon clutter!)
            .when(is_liked, |d| {
                d.child(
                    svg()
                        .path("icons/heart.svg")
                        .size(px(13.0))
                        .text_color(color(BRAND_PRIMARY)),
                )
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
            // Subtle ••• button (opens same Right-Click Context Menu)
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-more-{idx}").into()))
                    .size(px(30.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                            cx.stop_propagation();
                            this.open_track_menu(
                                track_more.clone(),
                                ev.position,
                                rem_more.clone(),
                                cx,
                            );
                        }),
                    )
                    .child(
                        svg()
                            .path("icons/dots-three.svg")
                            .size(px(15.0))
                            .text_color(color(TEXT_MUTED)),
                    ),
            )
    }

    /// Compact grid track cell for multi-column Home Quick Picks (clean, right-clickable!)
    fn render_compact_track_cell(
        &self,
        id_prefix: &'static str,
        idx: usize,
        track: ApiTrack,
        queue: Vec<ApiTrack>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let is_current = self
            .current_track
            .as_ref()
            .map(|c| c.id == track.id)
            .unwrap_or(false);
        let title = track.title.clone();
        let artists_vec = track.artists.clone();
        let dur = if track.duration_ms > 0 {
            track.formatted_duration()
        } else {
            String::new()
        };
        let cover_url = track.cover_url.clone();
        let track_play = track.clone();
        let track_rc = track.clone();
        let track_more = track;

        div()
            .id(ElementId::Name(format!("{id_prefix}-{idx}").into()))
            .h(px(62.0))
            .w_full()
            .px(px(10.0))
            .rounded(px(13.0))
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
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                    cx.stop_propagation();
                    this.open_track_menu(track_rc.clone(), ev.position, None, cx);
                }),
            )
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.close_context_menu(cx);
                if queue.is_empty() {
                    this.play_track_with_similar_queue(track_play.clone(), cx);
                } else {
                    this.play_track(track_play.clone(), Some(queue.clone()), cx);
                }
            }))
            .child(self.render_cover(cover_url.as_deref(), 46.0, 10.0))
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
                    .child(self.render_artist_links(
                        format!("{id_prefix}-c-{idx}"),
                        &artists_vec,
                        12.0,
                        color(TEXT_SECONDARY),
                        color(BRAND_PRIMARY),
                        cx,
                    )),
            )
            .when(!dur.is_empty(), |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .text_size(px(11.5))
                        .text_color(color(TEXT_MUTED))
                        .child(dur),
                )
            })
            .child(
                div()
                    .id(ElementId::Name(format!("{id_prefix}-more-{idx}").into()))
                    .size(px(28.0))
                    .flex_shrink_0()
                    .rounded(px(8.0))
                    .hover(|s| s.bg(color(BG_HOVER)))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _win, cx| {
                            cx.stop_propagation();
                            this.open_track_menu(track_more.clone(), ev.position, None, cx);
                        }),
                    )
                    .child(
                        svg()
                            .path("icons/dots-three.svg")
                            .size(px(14.5))
                            .text_color(color(TEXT_MUTED)),
                    ),
            )
    }

    /// Helper: fluid usable content width accounting for Queue drawer
    fn content_width(&self) -> f32 {
        (self.viewport_w - if self.queue_open { 344.0 } else { 0.0 }).max(700.0)
    }

    /// Helper: fluid horizontal padding (never leaves giant empty white side gutters in fullscreen!)
    fn page_pad_x(&self) -> f32 {
        (self.content_width() * 0.032).clamp(24.0, 48.0)
    }

    /// Helper: compute exact square card size to fill full width cleanly across N columns
    fn responsive_card_size(&self, min_card: f32, max_card: f32, gap: f32) -> (usize, f32) {
        let usable = (self.content_width() - self.page_pad_x() * 2.0).max(400.0);
        let cols = ((usable + gap) / (min_card + gap)).floor().max(3.0) as usize;
        let card_w = ((usable - gap * (cols.saturating_sub(1) as f32)) / (cols as f32))
            .clamp(min_card, max_card);
        (cols, card_w.floor())
    }

    /// Editorial two-tone Bricolage Grotesque section heading
    fn render_section_heading(&self, lead: &str, accent: &str) -> gpui::Div {
        div()
            .flex()
            .flex_row()
            .items_baseline()
            .gap(px(6.0))
            .child(
                div()
                    .font_family(FONT_DISPLAY)
                    .text_size(px(22.0))
                    .font_weight(gpui::FontWeight::BOLD)
                    .text_color(color(TEXT_PRIMARY))
                    .child(lead.to_string()),
            )
            .when(!accent.is_empty(), |d| {
                d.child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(22.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(BRAND_PRIMARY))
                        .child(accent.to_string()),
                )
            })
    }

    // ─── Page 1: Full-Width Editorial Home Studio ───────────────────────────────

    fn render_home_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let name = self
            .user
            .display_name
            .clone()
            .unwrap_or_else(|| self.user.username.clone());
        let pad_x = self.page_pad_x();
        let content_w = self.content_width();
        let (card_cols, card_w) = self.responsive_card_size(176.0, 224.0, 18.0);
        let grid_cols = if content_w >= 1340.0 { 3usize } else { 2usize };

        // Combine smart recommendations + recent tracks for dense Quick Picks
        let mut quick_picks: Vec<ApiTrack> = Vec::new();
        for t in &self.recommendations {
            if !quick_picks.iter().any(|x| x.id == t.id) {
                quick_picks.push(t.clone());
            }
        }
        for t in &self.recent_tracks {
            if !quick_picks.iter().any(|x| x.id == t.id) {
                quick_picks.push(t.clone());
            }
        }
        let picks_count = grid_cols * 3;
        let picks_slice: Vec<ApiTrack> = quick_picks.iter().take(picks_count).cloned().collect();
        let picks_queue = quick_picks.clone();
        let recs_queue = self.recommendations.clone();
        let recent_queue = self.recent_tracks.clone();

        let top_artist = self
            .recent_tracks
            .first()
            .or_else(|| self.recommendations.first())
            .and_then(|t| t.artists.first())
            .cloned()
            .unwrap_or_else(|| "your favorite artists".to_string());
        let hero_covers: Vec<Option<String>> = self
            .recent_tracks
            .iter()
            .chain(self.recommendations.iter())
            .take(3)
            .map(|t| t.cover_url.clone())
            .collect();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(34.0))
            // 1. Editorial Frosted Grain Hero Banner (Full-Width, Fluid, Alive)
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_h(px(196.0))
                    .rounded(px(24.0))
                    .overflow_hidden()
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .shadow(vec![make_shadow(0x111114, 0.05, 8.0, 26.0)])
                    // Soft textured grain editorial background (with matching 24px radius)
                    .child(
                        img("images/playlist-empty.jpg")
                            .absolute()
                            .inset_0()
                            .size_full()
                            .rounded(px(24.0))
                            .object_fit(ObjectFit::Cover),
                    )
                    // Clean white studio veil so dark display typography pops sharply
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(24.0))
                            .bg(linear_gradient(
                                105.0,
                                linear_color_stop(color_alpha(0xFFFFFFF0), 0.0),
                                linear_color_stop(color_alpha(0xFFF6F0CC), 1.0),
                            )),
                    )
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .px(px(32.0))
                            .py(px(28.0))
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .gap(px(24.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(6.0))
                                            .child(
                                                svg()
                                                    .path("icons/sparkles.svg")
                                                    .size(px(13.0))
                                                    .text_color(color(BRAND_PRIMARY)),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(11.5))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(color(BRAND_PRIMARY))
                                                    .child("PERSONAL MIX"),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .items_baseline()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(34.0))
                                                    .line_height(px(38.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child("Welcome back,"),
                                            )
                                            .child(
                                                div()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(34.0))
                                                    .line_height(px(38.0))
                                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                                    .text_color(color(BRAND_PRIMARY))
                                                    .child(name),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_SECONDARY))
                                            .child(format!(
                                                "Tuned around {top_artist} and your recent sessions."
                                            )),
                                    )
                                    .child(
                                        div()
                                            .pt(px(6.0))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .child(
                                                self.render_primary_btn(
                                                    "home-quick-play",
                                                    "Play Mix",
                                                    Some("icons/play.svg"),
                                                )
                                                .h(px(40.0))
                                                .px(px(20.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    if let Some(first) = this
                                                        .recommendations
                                                        .first()
                                                        .or_else(|| this.recent_tracks.first())
                                                        .or_else(|| this.liked_tracks.first())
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
                                                    "home-radio-btn",
                                                    "Start Radio",
                                                    Some("icons/radio.svg"),
                                                )
                                                .h(px(40.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    if let Some(seed) = this
                                                        .recent_tracks
                                                        .first()
                                                        .or_else(|| this.recommendations.first())
                                                        .cloned()
                                                    {
                                                        this.start_track_radio(seed, cx);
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
                                                .h(px(40.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.navigate(Page::Import, cx);
                                                })),
                                            ),
                                    ),
                            )
                            // Right: Overlapping Tactile Vinyl Cover Fan (when covers available)
                            .when(!hero_covers.is_empty(), |d| {
                                d.child(
                                    div()
                                        .flex_shrink_0()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .children(hero_covers.into_iter().enumerate().map(
                                            |(idx, cov)| {
                                                let sz = if idx == 0 { 118.0 } else { 96.0 };
                                                div()
                                                    .when(idx > 0, |e| e.ml(px(-26.0)))
                                                    .rounded(px(16.0))
                                                    .border_2()
                                                    .border_color(color(BG_WHITE))
                                                    .shadow(vec![make_shadow(
                                                        0x111114, 0.16, 8.0, 22.0,
                                                    )])
                                                    .child(self.render_cover(
                                                        cov.as_deref(),
                                                        sz,
                                                        14.0,
                                                    ))
                                            },
                                        )),
                                )
                            }),
                    ),
            )
            // 2. Multi-Column Quick Picks Grid (2 cols normal, 3 cols fullscreen — Right-Click Menu!)
            .when(!picks_slice.is_empty(), |d| {
                let per_col = (picks_slice.len() + grid_cols - 1) / grid_cols;
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(self.render_section_heading("Quick", "picks"))
                                .child(
                                    div()
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("Right-click any song for Queue & Playlists"),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .gap(px(14.0))
                                .children((0..grid_cols).map(|col| {
                                    let start = col * per_col;
                                    let end = (start + per_col).min(picks_slice.len());
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(4.0))
                                        .children((start..end).map(|i| {
                                            self.render_compact_track_cell(
                                                "home-pick",
                                                i,
                                                picks_slice[i].clone(),
                                                picks_queue.clone(),
                                                cx,
                                            )
                                        }))
                                })),
                        ),
                )
            })
            // 3. Jump Back In — Full-Width Square Cards (Liked Songs + Real 2×2 Mosaic Playlists)
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_between()
                            .child(self.render_section_heading("Jump", "back in"))
                            .child(
                                div()
                                    .id("home-open-lib")
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::Library, cx);
                                    }))
                                    .child("Open Library →"),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(px(18.0))
                            // Liked Songs Card
                            .child(
                                div()
                                    .id("home-tile-liked")
                                    .w(px(card_w))
                                    .flex()
                                    .flex_col()
                                    .gap(px(9.0))
                                    .cursor_pointer()
                                    .hover(|s| s.opacity(0.92))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.navigate(Page::LikedSongs, cx);
                                    }))
                                    .child(
                                        div()
                                            .rounded(px(16.0))
                                            .shadow(vec![make_shadow(
                                                BRAND_PRIMARY,
                                                0.20,
                                                6.0,
                                                18.0,
                                            )])
                                            .child(self.render_liked_art(
                                                card_w,
                                                16.0,
                                                card_w * 0.30,
                                            )),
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
                            // User Playlists with 2×2 4-Cover Mosaics!
                            .children(
                                self.playlists
                                    .iter()
                                    .take(card_cols.saturating_sub(1).max(3))
                                    .enumerate()
                                    .map(|(i, pl)| {
                                        let pid = pl.id.clone();
                                        let pname = pl.name.clone();
                                        let count = self.playlist_counts.get(&pl.id).copied();
                                        let sub = match count {
                                            Some(c) => format!(
                                                "{c} track{}",
                                                if c == 1 { "" } else { "s" }
                                            ),
                                            None => {
                                                if pl.is_public {
                                                    "Public playlist".to_string()
                                                } else {
                                                    "Private playlist".to_string()
                                                }
                                            }
                                        };
                                        div()
                                            .id(ElementId::Name(format!("home-pl-{i}").into()))
                                            .w(px(card_w))
                                            .flex()
                                            .flex_col()
                                            .gap(px(9.0))
                                            .cursor_pointer()
                                            .hover(|s| s.opacity(0.92))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.open_playlist(pid.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .rounded(px(16.0))
                                                    .shadow(vec![make_shadow(
                                                        0x111114, 0.08, 5.0, 16.0,
                                                    )])
                                                    .child(self.render_playlist_art(
                                                        pl, card_w, 16.0,
                                                    )),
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
                                                            .font_weight(
                                                                gpui::FontWeight::SEMIBOLD,
                                                            )
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(pname),
                                                    )
                                                    .child(
                                                        div()
                                                            .whitespace_nowrap()
                                                            .text_size(px(12.0))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(sub),
                                                    ),
                                            )
                                    }),
                            ),
                    ),
            )
            // 4. Recently Played — Responsive Visual Album Shelf
            .when(!self.recent_tracks.is_empty(), |d| {
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(self.render_section_heading("Recently", "played"))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(18.0))
                                .children(
                                    self.recent_tracks
                                        .iter()
                                        .take(card_cols)
                                        .enumerate()
                                        .map(|(i, track)| {
                                            let t_play = track.clone();
                                            let t_rc = track.clone();
                                            let q = recent_queue.clone();
                                            let title = track.title.clone();
                                            let artist = track.artist_line();
                                            let cov = track.cover_url.clone();
                                            div()
                                                .id(ElementId::Name(
                                                    format!("home-rec-card-{i}").into(),
                                                ))
                                                .w(px(card_w))
                                                .flex()
                                                .flex_col()
                                                .gap(px(9.0))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.92))
                                                .on_mouse_down(
                                                    MouseButton::Right,
                                                    cx.listener(
                                                        move |this,
                                                              ev: &MouseDownEvent,
                                                              _win,
                                                              cx| {
                                                            cx.stop_propagation();
                                                            this.open_track_menu(
                                                                t_rc.clone(),
                                                                ev.position,
                                                                None,
                                                                cx,
                                                            );
                                                        },
                                                    ),
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.play_track(
                                                            t_play.clone(),
                                                            Some(q.clone()),
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .rounded(px(16.0))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 5.0, 16.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            card_w,
                                                            16.0,
                                                        )),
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
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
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
                                        }),
                                ),
                        ),
                )
            })
            // 5. Picked For You — Full-Width Discovery Row
            .when(self.recommendations.len() > 3, |d| {
                d.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(px(14.0))
                        .child(self.render_section_heading("Picked", "for you"))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(18.0))
                                .children(
                                    self.recommendations
                                        .iter()
                                        .take(card_cols)
                                        .enumerate()
                                        .map(|(i, track)| {
                                            let t_play = track.clone();
                                            let t_rc = track.clone();
                                            let q = recs_queue.clone();
                                            let title = track.title.clone();
                                            let artist = track.artist_line();
                                            let cov = track.cover_url.clone();
                                            div()
                                                .id(ElementId::Name(
                                                    format!("home-sug-{i}").into(),
                                                ))
                                                .w(px(card_w))
                                                .flex()
                                                .flex_col()
                                                .gap(px(9.0))
                                                .cursor_pointer()
                                                .hover(|s| s.opacity(0.92))
                                                .on_mouse_down(
                                                    MouseButton::Right,
                                                    cx.listener(
                                                        move |this,
                                                              ev: &MouseDownEvent,
                                                              _win,
                                                              cx| {
                                                            cx.stop_propagation();
                                                            this.open_track_menu(
                                                                t_rc.clone(),
                                                                ev.position,
                                                                None,
                                                                cx,
                                                            );
                                                        },
                                                    ),
                                                )
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.play_track(
                                                            t_play.clone(),
                                                            Some(q.clone()),
                                                            cx,
                                                        );
                                                    },
                                                ))
                                                .child(
                                                    div()
                                                        .rounded(px(16.0))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 5.0, 16.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            card_w,
                                                            16.0,
                                                        )),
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
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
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
                                        }),
                                ),
                        ),
                )
            })
    }

    // ─── Multi-Entity Discovery Card Helpers (Artists, Albums, Playlists) ───────

    fn render_artist_card(
        &self,
        prefix: &str,
        idx: usize,
        artist: &crate::youtube::YtmArtistSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = artist.browse_id.clone();
        let name = artist.name.clone();
        let sub = if artist.subtitle.is_empty() {
            "Artist".to_string()
        } else {
            artist.subtitle.clone()
        };
        let avatar_size = (card_w - 32.0).max(96.0);

        div()
            .id(ElementId::Name(format!("{prefix}-art-{idx}").into()))
            .w(px(card_w))
            .p(px(14.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .items_center()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_artist(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded_full()
                    .shadow(vec![make_shadow(0x111114, 0.12, 6.0, 18.0)])
                    .child(self.render_cover(
                        artist.avatar_url.as_deref(),
                        avatar_size,
                        avatar_size / 2.0,
                    )),
            )
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.0))
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(13.5))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(color(TEXT_PRIMARY))
                            .child(name),
                    )
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .whitespace_nowrap()
                            .overflow_hidden()
                            .text_ellipsis()
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    fn render_album_card(
        &self,
        prefix: &str,
        idx: usize,
        album: &crate::youtube::YtmAlbumSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = album.browse_id.clone();
        let title = album.title.clone();
        let sub = if album.subtitle.is_empty() {
            "Album".to_string()
        } else {
            album.subtitle.clone()
        };
        let img_size = (card_w - 24.0).max(110.0);

        div()
            .id(ElementId::Name(format!("{prefix}-alb-{idx}").into()))
            .w(px(card_w))
            .p(px(12.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_album(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded(px(14.0))
                    .shadow(vec![make_shadow(0x111114, 0.10, 5.0, 14.0)])
                    .child(self.render_cover(album.cover_url.as_deref(), img_size, 14.0)),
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
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    fn render_ext_playlist_card(
        &self,
        prefix: &str,
        idx: usize,
        pl: &crate::youtube::YtmPlaylistSummary,
        card_w: f32,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let bid = pl.browse_id.clone();
        let title = pl.title.clone();
        let sub = if pl.subtitle.is_empty() {
            "Playlist".to_string()
        } else {
            pl.subtitle.clone()
        };
        let img_size = (card_w - 24.0).max(110.0);

        div()
            .id(ElementId::Name(format!("{prefix}-xpl-{idx}").into()))
            .w(px(card_w))
            .p(px(12.0))
            .rounded(px(18.0))
            .bg(color(BG_ALABASTER))
            .border_1()
            .border_color(color(BORDER_SUBTLE))
            .hover(|s| {
                s.bg(color(BG_SUBTLE))
                    .border_color(color(BORDER_DEFAULT))
            })
            .flex()
            .flex_col()
            .gap(px(10.0))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _ev, _win, cx| {
                this.open_external_playlist(bid.clone(), cx);
            }))
            .child(
                div()
                    .rounded(px(14.0))
                    .shadow(vec![make_shadow(0x111114, 0.10, 5.0, 14.0)])
                    .child(self.render_cover(pl.cover_url.as_deref(), img_size, 14.0)),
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
                            .text_size(px(11.5))
                            .text_color(color(TEXT_MUTED))
                            .child(sub),
                    ),
            )
            .into_any_element()
    }

    // ─── Page 2: Clean International Multi-Entity Search Studio ─────────────────

    fn render_search_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(164.0, 208.0, 16.0);
        let results_queue = self.search_results.clone();
        let has_any_results = !self.search_results.is_empty()
            || !self.search_bundle.artists.is_empty()
            || !self.search_bundle.albums.is_empty()
            || !self.search_bundle.playlists.is_empty();

        // Extract real artists the user actually listens to for quick 1-click catalog exploration
        let mut user_artists: Vec<String> = Vec::new();
        for t in self.recent_tracks.iter().chain(self.liked_tracks.iter()) {
            for a in &t.artists {
                if !a.is_empty() && !user_artists.iter().any(|x| x.eq_ignore_ascii_case(a)) {
                    user_artists.push(a.clone());
                    if user_artists.len() >= 8 {
                        break;
                    }
                }
            }
            if user_artists.len() >= 8 {
                break;
            }
        }

        let genres: [&str; 10] = [
            "Hip-Hop",
            "Pop",
            "Electronic",
            "R&B",
            "Indie",
            "Rock",
            "Jazz",
            "Classical",
            "Chill",
            "Focus",
        ];

        let search_tabs: [(SearchTab, &str); 5] = [
            (SearchTab::All, "All"),
            (SearchTab::Songs, "Songs"),
            (SearchTab::Artists, "Artists"),
            (SearchTab::Albums, "Albums"),
            (SearchTab::Playlists, "Playlists"),
        ];
        let tab_idx = self.search_tab.index();
        let tab_rev = self.search_tab_rev;

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            // Header + Elevated Full-Width Search Bar
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .child(self.render_section_heading("Explore &", "Search"))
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
                    // Recent Search Chips
                    .when(!self.recent_searches.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .items_center()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .text_size(px(11.5))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_MUTED))
                                        .child("Recent:"),
                                )
                                .children(self.recent_searches.iter().enumerate().map(|(i, q)| {
                                    let q_run = q.clone();
                                    div()
                                        .id(ElementId::Name(format!("rec-q-{i}").into()))
                                        .h(px(28.0))
                                        .px(px(12.0))
                                        .rounded_full()
                                        .bg(color(BG_ALABASTER))
                                        .border_1()
                                        .border_color(color(BORDER_SUBTLE))
                                        .hover(|s| {
                                            s.bg(color(BRAND_TINT))
                                                .border_color(color(BRAND_PEACH))
                                        })
                                        .flex()
                                        .items_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                                            this.run_search_query(q_run.clone(), cx);
                                        }))
                                        .child(
                                            div()
                                                .text_size(px(12.0))
                                                .font_weight(gpui::FontWeight::MEDIUM)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(q.clone()),
                                        )
                                }))
                                .child(
                                    div()
                                        .id("rec-q-clear")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(7.0))
                                        .hover(|s| s.bg(color(BG_SUBTLE)))
                                        .text_size(px(11.5))
                                        .text_color(color(TEXT_MUTED))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.recent_searches.clear();
                                            cx.notify();
                                        }))
                                        .child("Clear"),
                                ),
                        )
                    }),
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
            .child(if !has_any_results {
                // Clean, international empty search state (real user artists + pure genre pills)
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    .when(!self.last_query.is_empty() && !self.search_loading, |d| {
                        d.child(
                            div()
                                .p(px(18.0))
                                .rounded(px(14.0))
                                .bg(color(BG_ALABASTER))
                                .text_size(px(13.5))
                                .text_color(color(TEXT_MUTED))
                                .child(format!("No results found for \"{}\".", self.last_query)),
                        )
                    })
                    .when(!user_artists.is_empty(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .font_family(FONT_DISPLAY)
                                        .text_size(px(18.0))
                                        .font_weight(gpui::FontWeight::BOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("Your Artists"),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap(px(10.0))
                                        .children(user_artists.into_iter().enumerate().map(
                                            |(i, artist)| {
                                                let q = artist.clone();
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("srch-art-{i}").into(),
                                                    ))
                                                    .h(px(38.0))
                                                    .px(px(16.0))
                                                    .rounded_full()
                                                    .bg(color(BG_ALABASTER))
                                                    .border_1()
                                                    .border_color(color(BORDER_SUBTLE))
                                                    .hover(|s| {
                                                        s.bg(color(BRAND_TINT))
                                                            .border_color(color(BRAND_PEACH))
                                                    })
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.run_search_query(q.clone(), cx);
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .text_size(px(13.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(artist),
                                                    )
                                            },
                                        )),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(18.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Genres"),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .gap(px(10.0))
                                    .children(genres.into_iter().enumerate().map(|(i, genre)| {
                                        let q = genre.to_string();
                                        div()
                                            .id(ElementId::Name(format!("genre-pill-{i}").into()))
                                            .h(px(36.0))
                                            .px(px(16.0))
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .hover(|s| s.bg(color(BG_HOVER)))
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.browse_genre(q.clone(), cx);
                                            }))
                                            .child(
                                                div()
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::MEDIUM)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(genre),
                                            )
                                    })),
                            ),
                    )
                    .into_any_element()
            } else {
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(24.0))
                    // Genre Header Banner when browsing a curated musical genre
                    .when_some(self.active_genre.clone(), |d, genre| {
                        let g_queue = results_queue.clone();
                        d.child(
                            div()
                                .w_full()
                                .px(px(18.0))
                                .py(px(14.0))
                                .rounded(px(16.0))
                                .bg(color(BRAND_TINT))
                                .border_1()
                                .border_color(color(BRAND_PEACH))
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
                                                .path("icons/sparkles.svg")
                                                .size(px(16.0))
                                                .text_color(color(BRAND_PRIMARY)),
                                        )
                                        .child(
                                            div()
                                                .font_family(FONT_DISPLAY)
                                                .text_size(px(18.0))
                                                .font_weight(gpui::FontWeight::BOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(format!("Curated {genre}")),
                                        ),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(8.0))
                                        .child(
                                            self.render_secondary_btn(
                                                "genre-shuffle-btn",
                                                "Shuffle",
                                                Some("icons/shuffle.svg"),
                                            )
                                            .h(px(34.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_shuffled(g_queue.clone(), cx);
                                            })),
                                        )
                                        .child(
                                            self.render_secondary_btn(
                                                "genre-clear-btn",
                                                "Back",
                                                None,
                                            )
                                            .h(px(34.0))
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                this.active_genre = None;
                                                this.search_results.clear();
                                                this.search_bundle = YtmSearchBundle::default();
                                                cx.notify();
                                            })),
                                        ),
                                ),
                        )
                    })
                    // Spring-Sliding Multi-Entity Search Tab Bar (All / Songs / Artists / Albums / Playlists)
                    .when(self.active_genre.is_none(), |d| {
                        d.child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .relative()
                                        .h(px(36.0))
                                        .p(px(3.0))
                                        .rounded(px(12.0))
                                        .bg(color(BG_SUBTLE))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .child(
                                            div()
                                                .absolute()
                                                .top(px(3.0))
                                                .left(px(3.0))
                                                .w(px(88.0))
                                                .h(px(30.0))
                                                .rounded(px(9.0))
                                                .bg(color(BG_WHITE))
                                                .shadow(vec![make_shadow(
                                                    0x111114, 0.08, 1.5, 5.0,
                                                )])
                                                .with_spring(
                                                    "search-tab-pill",
                                                    SpringAnimation::new(SpringConfig::new(
                                                        420.0, 30.0, 1.0,
                                                    ))
                                                    .to((tab_idx as f32) * 88.0),
                                                    |el, x| el.left(px(3.0 + x)),
                                                ),
                                        )
                                        .children(search_tabs.into_iter().map(|(tab, label)| {
                                            let active = self.search_tab == tab;
                                            div()
                                                .id(ElementId::Name(
                                                    format!("srch-tab-{label}").into(),
                                                ))
                                                .relative()
                                                .w(px(88.0))
                                                .h(px(30.0))
                                                .rounded(px(9.0))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .cursor_pointer()
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        if this.search_tab != tab {
                                                            this.search_tab = tab;
                                                            this.search_tab_rev = this
                                                                .search_tab_rev
                                                                .wrapping_add(1);
                                                            cx.notify();
                                                        }
                                                    },
                                                ))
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
                    })
                    // Active Search Tab Body (animated on tab switch)
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(28.0))
                            .child(match self.search_tab {
                                SearchTab::All => {
                                    let top_opt = self.search_results.first().cloned();
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(28.0))
                                        // 1. Split Top Result Hero + Top Songs
                                        .when_some(top_opt, |d, top| {
                                            let top_play = top.clone();
                                            let top_radio = top.clone();
                                            let top_rc = top.clone();
                                            let top_q = results_queue.clone();
                                            let top_cov = top.cover_url.clone();
                                            d.child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .gap(px(22.0))
                                                    .child(
                                                        div()
                                                            .w(px(340.0))
                                                            .flex_shrink_0()
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(12.0))
                                                            .child(
                                                                div()
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Top Result"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("search-top-result-card")
                                                                    .flex_1()
                                                                    .p(px(22.0))
                                                                    .rounded(px(20.0))
                                                                    .bg(color(BG_ALABASTER))
                                                                    .border_1()
                                                                    .border_color(color(BORDER_SUBTLE))
                                                                    .hover(|s| {
                                                                        s.bg(color(BG_SUBTLE))
                                                                            .border_color(color(
                                                                                BORDER_DEFAULT,
                                                                            ))
                                                                    })
                                                                    .flex()
                                                                    .flex_col()
                                                                    .justify_between()
                                                                    .gap(px(14.0))
                                                                    .cursor_pointer()
                                                                    .on_mouse_down(
                                                                        MouseButton::Right,
                                                                        cx.listener(
                                                                            move |this,
                                                                                  ev: &MouseDownEvent,
                                                                                  _win,
                                                                                  cx| {
                                                                                cx.stop_propagation();
                                                                                this.open_track_menu(
                                                                                    top_rc.clone(),
                                                                                    ev.position,
                                                                                    None,
                                                                                    cx,
                                                                                );
                                                                            },
                                                                        ),
                                                                    )
                                                                    .on_click(cx.listener({
                                                                        let is_genre = self.active_genre.is_some();
                                                                        move |this, _ev, _win, cx| {
                                                                            if is_genre {
                                                                                this.play_track(
                                                                                    top_play.clone(),
                                                                                    Some(top_q.clone()),
                                                                                    cx,
                                                                                );
                                                                            } else {
                                                                                this.play_track_with_similar_queue(
                                                                                    top_play.clone(),
                                                                                    cx,
                                                                                );
                                                                            }
                                                                        }
                                                                    }))
                                                                    .child(
                                                                        div()
                                                                            .rounded(px(16.0))
                                                                            .shadow(vec![make_shadow(
                                                                                0x111114, 0.14, 8.0,
                                                                                22.0,
                                                                            )])
                                                                            .w(px(108.0))
                                                                            .child(self.render_cover(
                                                                                top_cov.as_deref(),
                                                                                108.0,
                                                                                16.0,
                                                                            )),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .w_full()
                                                                            .flex()
                                                                            .flex_col()
                                                                            .gap(px(4.0))
                                                                            .child(
                                                                                div()
                                                                                    .w_full()
                                                                                    .whitespace_nowrap()
                                                                                    .overflow_hidden()
                                                                                    .text_ellipsis()
                                                                                    .font_family(
                                                                                        FONT_DISPLAY,
                                                                                    )
                                                                                    .text_size(px(22.0))
                                                                                    .font_weight(
                                                                                        gpui::FontWeight::BOLD,
                                                                                    )
                                                                                    .text_color(color(
                                                                                        TEXT_PRIMARY,
                                                                                    ))
                                                                                    .child(
                                                                                        top.title.clone(),
                                                                                    ),
                                                                            )
                                                                            .child(
                                                                                self.render_artist_links(
                                                                                    "srch-top-res".into(),
                                                                                    &top.artists,
                                                                                    13.5,
                                                                                    color(TEXT_SECONDARY),
                                                                                    color(BRAND_PRIMARY),
                                                                                    cx,
                                                                                ),
                                                                            ),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .flex()
                                                                            .flex_row()
                                                                            .items_center()
                                                                            .gap(px(8.0))
                                                                            .child(
                                                                                self.render_primary_btn(
                                                                                    "search-top-play",
                                                                                    "Play",
                                                                                    Some("icons/play.svg"),
                                                                                )
                                                                                .h(px(36.0))
                                                                                .px(px(16.0))
                                                                                .on_click(cx.listener({
                                                                                    let t = top.clone();
                                                                                    let q = results_queue.clone();
                                                                                    let is_genre = self.active_genre.is_some();
                                                                                    move |this, _ev, _win, cx| {
                                                                                        cx.stop_propagation();
                                                                                        if is_genre {
                                                                                            this.play_track(
                                                                                                t.clone(),
                                                                                                Some(q.clone()),
                                                                                                cx,
                                                                                            );
                                                                                        } else {
                                                                                            this.play_track_with_similar_queue(
                                                                                                t.clone(),
                                                                                                cx,
                                                                                            );
                                                                                        }
                                                                                    }
                                                                                })),
                                                                            )
                                                                            .child(
                                                                                self.render_secondary_btn(
                                                                                    "search-top-radio",
                                                                                    "Radio",
                                                                                    Some("icons/radio.svg"),
                                                                                )
                                                                                .h(px(36.0))
                                                                                .px(px(14.0))
                                                                                .on_click(cx.listener(
                                                                                    move |this, _ev, _win, cx| {
                                                                                        cx.stop_propagation();
                                                                                        this.start_track_radio(
                                                                                            top_radio.clone(),
                                                                                            cx,
                                                                                        );
                                                                                    },
                                                                                )),
                                                                            ),
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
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
                                                                            .font_family(FONT_DISPLAY)
                                                                            .text_size(px(18.0))
                                                                            .font_weight(
                                                                                gpui::FontWeight::BOLD,
                                                                            )
                                                                            .text_color(color(
                                                                                TEXT_PRIMARY,
                                                                            ))
                                                                            .child("Songs"),
                                                                    )
                                                                    .when(
                                                                        self.search_results.len() > 4
                                                                            && self
                                                                                .active_genre
                                                                                .is_none(),
                                                                        |d| {
                                                                            d.child(
                                                                                div()
                                                                                    .id("srch-all-songs-more")
                                                                                    .text_size(px(12.5))
                                                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                                    .text_color(color(BRAND_PRIMARY))
                                                                                    .cursor_pointer()
                                                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                                        this.search_tab = SearchTab::Songs;
                                                                                        this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                                        cx.notify();
                                                                                    }))
                                                                                    .child("See all"),
                                                                            )
                                                                        },
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_col()
                                                                    .gap(px(2.0))
                                                                    .children(
                                                                        self.search_results
                                                                            .iter()
                                                                            .take(4)
                                                                            .enumerate()
                                                                            .map(|(i, t)| {
                                                                                self.render_compact_track_cell(
                                                                                    "search-top",
                                                                                    i,
                                                                                    t.clone(),
                                                                                    if self.active_genre.is_some() {
                                                                                        results_queue.clone()
                                                                                    } else {
                                                                                        Vec::new()
                                                                                    },
                                                                                    cx,
                                                                                )
                                                                            }),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 2. Artists Section
                                        .when(!self.search_bundle.artists.is_empty(), |d| {
                                            d.child(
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
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Artists"),
                                                            )
                                                            .when(self.search_bundle.artists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-art-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Artists;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .artists
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, a)| {
                                                                        self.render_artist_card(
                                                                            "srch-all",
                                                                            i,
                                                                            a,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 3. Albums Section
                                        .when(!self.search_bundle.albums.is_empty(), |d| {
                                            d.child(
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
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Albums"),
                                                            )
                                                            .when(self.search_bundle.albums.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-alb-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Albums;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .albums
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, al)| {
                                                                        self.render_album_card(
                                                                            "srch-all",
                                                                            i,
                                                                            al,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 4. Playlists Section
                                        .when(!self.search_bundle.playlists.is_empty(), |d| {
                                            d.child(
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
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(gpui::FontWeight::BOLD)
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Playlists"),
                                                            )
                                                            .when(self.search_bundle.playlists.len() > 6, |d| {
                                                                d.child(
                                                                    div()
                                                                        .id("srch-all-pl-more")
                                                                        .text_size(px(12.5))
                                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                                        .text_color(color(BRAND_PRIMARY))
                                                                        .cursor_pointer()
                                                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                                                            this.search_tab = SearchTab::Playlists;
                                                                            this.search_tab_rev = this.search_tab_rev.wrapping_add(1);
                                                                            cx.notify();
                                                                        }))
                                                                        .child("See all"),
                                                                )
                                                            }),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .flex_wrap()
                                                            .gap(px(16.0))
                                                            .children(
                                                                self.search_bundle
                                                                    .playlists
                                                                    .iter()
                                                                    .take(6)
                                                                    .enumerate()
                                                                    .map(|(i, pl)| {
                                                                        self.render_ext_playlist_card(
                                                                            "srch-all",
                                                                            i,
                                                                            pl,
                                                                            card_w,
                                                                            cx,
                                                                        )
                                                                    }),
                                                            ),
                                                    ),
                                            )
                                        })
                                        // 5. Additional Matching Tracks (especially in Genre mode)
                                        .when(self.search_results.len() > 4, |d| {
                                            d.child(
                                                div()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(18.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("More Songs"),
                                                    )
                                                    .child(
                                                        div().flex().flex_col().gap(px(2.0)).children(
                                                            self.search_results
                                                                .iter()
                                                                .skip(4)
                                                                .enumerate()
                                                                .map(|(i, t)| {
                                                                    self.render_track_row(
                                                                        "search",
                                                                        i + 4,
                                                                        t.clone(),
                                                                        if self.active_genre.is_some() {
                                                                            results_queue.clone()
                                                                        } else {
                                                                            Vec::new()
                                                                        },
                                                                        None,
                                                                        cx,
                                                                    )
                                                                }),
                                                        ),
                                                    ),
                                            )
                                        })
                                        .into_any_element()
                                }
                                SearchTab::Songs => {
                                    if self.search_results.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No songs found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.0))
                                            .children(self.search_results.iter().enumerate().map(
                                                |(i, t)| {
                                                    self.render_track_row(
                                                        "search-songs",
                                                        i,
                                                        t.clone(),
                                                        if self.active_genre.is_some() {
                                                            results_queue.clone()
                                                        } else {
                                                            Vec::new()
                                                        },
                                                        None,
                                                        cx,
                                                    )
                                                },
                                            ))
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Artists => {
                                    if self.search_bundle.artists.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No artists found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.artists.iter().enumerate().map(
                                                    |(i, a)| {
                                                        self.render_artist_card(
                                                            "srch-tab",
                                                            i,
                                                            a,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Albums => {
                                    if self.search_bundle.albums.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No albums found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.albums.iter().enumerate().map(
                                                    |(i, al)| {
                                                        self.render_album_card(
                                                            "srch-tab",
                                                            i,
                                                            al,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                                SearchTab::Playlists => {
                                    if self.search_bundle.playlists.is_empty() {
                                        div()
                                            .p(px(20.0))
                                            .rounded(px(14.0))
                                            .bg(color(BG_ALABASTER))
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("No playlists found for this query.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_row()
                                            .flex_wrap()
                                            .gap(px(16.0))
                                            .children(
                                                self.search_bundle.playlists.iter().enumerate().map(
                                                    |(i, pl)| {
                                                        self.render_ext_playlist_card(
                                                            "srch-tab",
                                                            i,
                                                            pl,
                                                            card_w,
                                                            cx,
                                                        )
                                                    },
                                                ),
                                            )
                                            .into_any_element()
                                    }
                                }
                            })
                            .with_animation(
                                ElementId::Name(format!("srch-tab-body-{tab_rev}").into()),
                                Animation::new(Duration::from_millis(190)),
                                |el, delta| {
                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                    el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                                },
                            ),
                    )
                    .into_any_element()
            })
    }

    // ─── Page 2b: Dedicated Artist Page (Banner, Followers, Top Songs, Discography) ──

    fn render_artist_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(164.0, 208.0, 16.0);

        if self.artist_loading {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Loading Artist..."),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_MUTED))
                        .child("Fetching discography, top songs, and stats"),
                )
                .into_any_element();
        }

        let Some(artist) = self.active_artist.clone() else {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child("Artist unavailable"),
                )
                .child(
                    self.render_secondary_btn("artist-err-back", "Go Back", None)
                        .h(px(36.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.go_back(cx);
                        })),
                )
                .into_any_element();
        };

        let banner_img = artist
            .banner_url
            .as_deref()
            .and_then(|u| self.image_cache.get(u))
            .cloned();
        let top_queue: Vec<ApiTrack> = artist.top_songs.iter().map(|(_, t)| t.clone()).collect();
        let first_song = top_queue.first().cloned();
        let play_q = top_queue.clone();
        let shuf_q = top_queue.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(30.0))
            // 1. Cinematic Artist Hero Banner
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(276.0))
                    .rounded(px(22.0))
                    .overflow_hidden()
                    .bg(color(0x18181B))
                    .shadow(vec![make_shadow(0x111114, 0.16, 10.0, 28.0)])
                    // Background Banner Art (with matching 22px radius so corners stay crisp!)
                    .when_some(banner_img, |d, img_data| {
                        d.child(
                            img(img_data)
                                .absolute()
                                .inset_0()
                                .size_full()
                                .rounded(px(22.0))
                                .object_fit(ObjectFit::Cover),
                        )
                    })
                    // Smooth Seamless Dark Gradient Scrim with matching 22px radius
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .rounded(px(22.0))
                            .bg(linear_gradient(
                                180.0,
                                linear_color_stop(color_alpha(0x0B0B0F2E), 0.0),
                                linear_color_stop(color_alpha(0x0B0B0FD8), 1.0),
                            )),
                    )
                    // Foreground Banner Content
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .p(px(28.0))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .px(px(10.0))
                                            .py(px(4.0))
                                            .rounded_full()
                                            .bg(color_alpha(0xFFFFFF22))
                                            .border_1()
                                            .border_color(color_alpha(0xFFFFFF30))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(TEXT_ON_BRAND))
                                            .child("ARTIST"),
                                    ),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_end()
                                    .justify_between()
                                    .gap(px(16.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(240.0))
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .whitespace_nowrap()
                                                    .overflow_hidden()
                                                    .text_ellipsis()
                                                    .font_family(FONT_DISPLAY)
                                                    .text_size(px(44.0))
                                                    .line_height(px(48.0))
                                                    .font_weight(gpui::FontWeight::BOLD)
                                                    .text_color(color(TEXT_ON_BRAND))
                                                    .child(artist.name.clone()),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .when_some(
                                                        artist.monthly_listeners.clone(),
                                                        |d, ml| {
                                                            d.child(
                                                                div()
                                                                    .px(px(12.0))
                                                                    .py(px(5.0))
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF22))
                                                                    .text_size(px(12.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::MEDIUM,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child(ml),
                                                            )
                                                        },
                                                    )
                                                    .when_some(
                                                        artist.subscribers.clone(),
                                                        |d, subs| {
                                                            let label = if subs
                                                                .to_lowercase()
                                                                .contains("subscriber")
                                                                || subs
                                                                    .to_lowercase()
                                                                    .contains("follower")
                                                            {
                                                                subs
                                                            } else {
                                                                format!("{subs} followers")
                                                            };
                                                            d.child(
                                                                div()
                                                                    .px(px(12.0))
                                                                    .py(px(5.0))
                                                                    .rounded_full()
                                                                    .bg(color_alpha(0xFFFFFF18))
                                                                    .text_size(px(12.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::MEDIUM,
                                                                    )
                                                                    .text_color(color_alpha(
                                                                        0xFFFFFFDC,
                                                                    ))
                                                                    .child(label),
                                                            )
                                                        },
                                                    ),
                                            ),
                                    )
                                    .when(!top_queue.is_empty(), |d| {
                                        let first_p = first_song.clone();
                                        let first_r = first_song.clone();
                                        d.child(
                                            div()
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .child(
                                                    self.render_primary_btn(
                                                        "artist-play-all",
                                                        "Play",
                                                        Some("icons/play.svg"),
                                                    )
                                                    .h(px(40.0))
                                                    .px(px(20.0))
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            if let Some(t) = first_p.clone() {
                                                                this.play_track(
                                                                    t,
                                                                    Some(play_q.clone()),
                                                                    cx,
                                                                );
                                                            }
                                                        },
                                                    )),
                                                )
                                                .child(
                                                    div()
                                                        .id("artist-shuffle-btn")
                                                        .h(px(40.0))
                                                        .px(px(16.0))
                                                        .rounded(px(12.0))
                                                        .bg(color_alpha(0xFFFFFF22))
                                                        .border_1()
                                                        .border_color(color_alpha(0xFFFFFF38))
                                                        .hover(|s| s.bg(color_alpha(0xFFFFFF34)))
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.play_shuffled(
                                                                    shuf_q.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            svg()
                                                                .path("icons/shuffle.svg")
                                                                .size(px(14.0))
                                                                .text_color(color(TEXT_ON_BRAND)),
                                                        )
                                                        .child(
                                                            div()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child("Shuffle"),
                                                        ),
                                                )
                                                .when_some(first_r, |d, seed| {
                                                    d.child(
                                                        div()
                                                            .id("artist-radio-btn")
                                                            .h(px(40.0))
                                                            .px(px(16.0))
                                                            .rounded(px(12.0))
                                                            .bg(color_alpha(0xFFFFFF22))
                                                            .border_1()
                                                            .border_color(color_alpha(0xFFFFFF38))
                                                            .hover(|s| {
                                                                s.bg(color_alpha(0xFFFFFF34))
                                                            })
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(8.0))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.start_track_radio(
                                                                        seed.clone(),
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path("icons/radio.svg")
                                                                    .size(px(14.0))
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    )),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(13.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        TEXT_ON_BRAND,
                                                                    ))
                                                                    .child("Radio"),
                                                            ),
                                                    )
                                                }),
                                        )
                                    }),
                            ),
                    ),
            )
            // 2. Top Songs
            .when(!top_queue.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Top Songs"),
                        )
                        .child(
                            div().flex().flex_col().gap(px(2.0)).children(
                                top_queue.iter().enumerate().map(|(i, t)| {
                                    self.render_track_row(
                                        "artist-top",
                                        i,
                                        t.clone(),
                                        top_queue.clone(),
                                        None,
                                        cx,
                                    )
                                }),
                            ),
                        ),
                )
            })
            // 3. Albums
            .when(!artist.albums.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Albums"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.albums.iter().enumerate().map(|(i, al)| {
                                    self.render_album_card("artist-alb", i, al, card_w, cx)
                                })),
                        ),
                )
            })
            // 4. Singles & EPs
            .when(!artist.singles.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Singles & EPs"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.singles.iter().enumerate().map(|(i, al)| {
                                    self.render_album_card("artist-sgl", i, al, card_w, cx)
                                })),
                        ),
                )
            })
            // 5. Featured Playlists
            .when(!artist.playlists.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Featured On"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.playlists.iter().enumerate().map(|(i, pl)| {
                                    self.render_ext_playlist_card("artist-pl", i, pl, card_w, cx)
                                })),
                        ),
                )
            })
            // 6. Fans Might Also Like (Related Artists)
            .when(!artist.related_artists.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("Fans Might Also Like"),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(px(16.0))
                                .children(artist.related_artists.iter().enumerate().map(
                                    |(i, ra)| {
                                        self.render_artist_card("artist-rel", i, ra, card_w, cx)
                                    },
                                )),
                        ),
                )
            })
            // 7. About / Bio
            .when_some(artist.description.clone(), |d, bio| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.0))
                        .child(
                            div()
                                .font_family(FONT_DISPLAY)
                                .text_size(px(20.0))
                                .font_weight(gpui::FontWeight::BOLD)
                                .text_color(color(TEXT_PRIMARY))
                                .child("About"),
                        )
                        .child(
                            div()
                                .w_full()
                                .p(px(20.0))
                                .rounded(px(18.0))
                                .bg(color(BG_ALABASTER))
                                .border_1()
                                .border_color(color(BORDER_SUBTLE))
                                .text_size(px(13.5))
                                .line_height(px(21.0))
                                .text_color(color(TEXT_SECONDARY))
                                .child(bio),
                        ),
                )
            })
            .into_any_element()
    }

    // ─── Page 2c: Dedicated Album & External Playlist Page ──────────────────────

    fn render_collection_page(&self, is_album: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let kind_label = if is_album { "ALBUM" } else { "PLAYLIST" };

        if self.collection_loading {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(10.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child(if is_album {
                            "Loading Album..."
                        } else {
                            "Loading Playlist..."
                        }),
                )
                .child(
                    div()
                        .text_size(px(13.0))
                        .text_color(color(TEXT_MUTED))
                        .child("Fetching full tracklist"),
                )
                .into_any_element();
        }

        let Some(col) = self.active_collection.clone() else {
            return div()
                .w_full()
                .px(px(pad_x))
                .py(px(64.0))
                .flex()
                .flex_col()
                .items_center()
                .gap(px(14.0))
                .child(
                    div()
                        .font_family(FONT_DISPLAY)
                        .text_size(px(18.0))
                        .font_weight(gpui::FontWeight::BOLD)
                        .text_color(color(TEXT_PRIMARY))
                        .child(if is_album {
                            "Album unavailable"
                        } else {
                            "Playlist unavailable"
                        }),
                )
                .child(
                    self.render_secondary_btn("col-err-back", "Go Back", None)
                        .h(px(36.0))
                        .on_click(cx.listener(|this, _ev, _win, cx| {
                            this.go_back(cx);
                        })),
                )
                .into_any_element();
        };

        let tracks: Vec<ApiTrack> = col.tracks.iter().map(|(_, t)| t.clone()).collect();
        let first_track = tracks.first().cloned();
        let play_q = tracks.clone();
        let shuf_q = tracks.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            // Header Card
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(20.0))
                            .shadow(vec![make_shadow(0x111114, 0.16, 10.0, 26.0)])
                            .child(self.render_cover(col.cover_url.as_deref(), 184.0, 20.0)),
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
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child(kind_label),
                            )
                            .child(
                                div()
                                    .w_full()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(34.0))
                                    .line_height(px(38.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child(col.title.clone()),
                            )
                            // Clickable Artist Pill + Metadata
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .flex_wrap()
                                    .items_center()
                                    .gap(px(10.0))
                                    .when_some(col.artist_name.clone(), |d, aname| {
                                        if let Some(abid) = col.artist_browse_id.clone() {
                                            d.child(
                                                div()
                                                    .id("col-artist-link")
                                                    .px(px(10.0))
                                                    .py(px(4.0))
                                                    .rounded_full()
                                                    .bg(color(BG_SUBTLE))
                                                    .hover(|s| s.bg(color(BRAND_TINT)))
                                                    .text_size(px(13.0))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.open_artist(abid.clone(), cx);
                                                        },
                                                    ))
                                                    .child(aname),
                                            )
                                        } else {
                                            d.child(
                                                div()
                                                    .text_size(px(13.5))
                                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                                    .text_color(color(TEXT_PRIMARY))
                                                    .child(aname),
                                            )
                                        }
                                    })
                                    .when(!col.subtitle.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(13.0))
                                                .text_color(color(TEXT_SECONDARY))
                                                .child(col.subtitle.clone()),
                                        )
                                    })
                                    .when_some(col.second_subtitle.clone(), |d, s2| {
                                        d.child(
                                            div()
                                                .text_size(px(12.5))
                                                .text_color(color(TEXT_MUTED))
                                                .child(format!("•  {s2}")),
                                        )
                                    }),
                            )
                            // Action Row
                            .when(!tracks.is_empty(), |d| {
                                let first_p = first_track.clone();
                                let first_r = first_track.clone();
                                d.child(
                                    div()
                                        .pt(px(8.0))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(10.0))
                                        .child(
                                            self.render_primary_btn(
                                                "col-play-all",
                                                "Play All",
                                                Some("icons/play.svg"),
                                            )
                                            .h(px(38.0))
                                            .px(px(18.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                if let Some(t) = first_p.clone() {
                                                    this.play_track(t, Some(play_q.clone()), cx);
                                                }
                                            })),
                                        )
                                        .child(
                                            self.render_secondary_btn(
                                                "col-shuffle-all",
                                                "Shuffle",
                                                Some("icons/shuffle.svg"),
                                            )
                                            .h(px(38.0))
                                            .px(px(16.0))
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_shuffled(shuf_q.clone(), cx);
                                            })),
                                        )
                                        .when_some(first_r, |d, seed| {
                                            d.child(
                                                self.render_secondary_btn(
                                                    "col-radio-btn",
                                                    "Radio",
                                                    Some("icons/radio.svg"),
                                                )
                                                .h(px(38.0))
                                                .px(px(16.0))
                                                .on_click(cx.listener(
                                                    move |this, _ev, _win, cx| {
                                                        this.start_track_radio(seed.clone(), cx);
                                                    },
                                                )),
                                            )
                                        }),
                                )
                            }),
                    ),
            )
            // Tracklist
            .child(if tracks.is_empty() {
                div()
                    .p(px(24.0))
                    .rounded(px(16.0))
                    .bg(color(BG_ALABASTER))
                    .text_size(px(13.5))
                    .text_color(color(TEXT_MUTED))
                    .child("No playable tracks found in this collection.")
                    .into_any_element()
            } else {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .children(tracks.iter().enumerate().map(|(i, t)| {
                        self.render_track_row("col-trk", i, t.clone(), tracks.clone(), None, cx)
                    }))
                    .into_any_element()
            })
            .into_any_element()
    }

    // ─── Page 3: Full-Width Library Gallery (2×2 Playlist Mosaics + Filters!) ───

    fn render_library_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let (_cols, card_w) = self.responsive_card_size(176.0, 224.0, 20.0);
        let filters: [(LibraryFilter, &str); 4] = [
            (LibraryFilter::All, "All"),
            (LibraryFilter::Playlists, "Playlists"),
            (LibraryFilter::Liked, "Liked Songs"),
            (LibraryFilter::Recent, "Recent"),
        ];
        let filter_idx = self.library_filter.index();
        let lib_rev = self.library_anim_rev;
        let show_liked = matches!(self.library_filter, LibraryFilter::All | LibraryFilter::Liked);
        let show_playlists = matches!(
            self.library_filter,
            LibraryFilter::All | LibraryFilter::Playlists
        );
        let show_recent = matches!(self.library_filter, LibraryFilter::Recent);
        let recent_q = self.recent_tracks.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(24.0))
            // Header + Spring-Sliding Filter Bar + Grid/List + Shuffle + Actions
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(14.0))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(18.0))
                            .child(self.render_section_heading("Your", "Library"))
                            .child(
                                div()
                                    .relative()
                                    .h(px(36.0))
                                    .p(px(3.0))
                                    .rounded(px(12.0))
                                    .bg(color(BG_SUBTLE))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .child(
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
                                                "lib-filter-pill",
                                                SpringAnimation::new(SpringConfig::new(
                                                    420.0, 30.0, 1.0,
                                                ))
                                                .to((filter_idx as f32) * 94.0),
                                                |el, x| el.left(px(3.0 + x)),
                                            ),
                                    )
                                    .children(filters.into_iter().map(|(f, label)| {
                                        let active = self.library_filter == f;
                                        div()
                                            .id(ElementId::Name(format!("lib-f-{label}").into()))
                                            .relative()
                                            .w(px(94.0))
                                            .h(px(30.0))
                                            .rounded(px(9.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                if this.library_filter != f {
                                                    this.library_filter = f;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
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
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            // Grid / List Toggle (Spring Animated!)
                            .child(
                                div()
                                    .relative()
                                    .h(px(36.0))
                                    .p(px(3.0))
                                    .rounded(px(11.0))
                                    .bg(color(BG_SUBTLE))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .child(
                                        div()
                                            .absolute()
                                            .top(px(3.0))
                                            .left(px(3.0))
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .bg(color(BG_WHITE))
                                            .shadow(vec![make_shadow(0x111114, 0.07, 1.0, 4.0)])
                                            .with_spring(
                                                "lib-view-pill",
                                                SpringAnimation::new(SpringConfig::new(
                                                    440.0, 30.0, 1.0,
                                                ))
                                                .to(if self.library_grid_mode {
                                                    0.0
                                                } else {
                                                    30.0
                                                }),
                                                |el, x| el.left(px(3.0 + x)),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("lib-mode-grid")
                                            .relative()
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                if !this.library_grid_mode {
                                                    this.library_grid_mode = true;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(svg().path("icons/grid.svg").size(px(14.0)).text_color(
                                                if self.library_grid_mode {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_MUTED)
                                                },
                                            )),
                                    )
                                    .child(
                                        div()
                                            .id("lib-mode-list")
                                            .relative()
                                            .size(px(30.0))
                                            .rounded(px(8.0))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                                if this.library_grid_mode {
                                                    this.library_grid_mode = false;
                                                    this.library_anim_rev =
                                                        this.library_anim_rev.wrapping_add(1);
                                                    cx.notify();
                                                }
                                            }))
                                            .child(svg().path("icons/list.svg").size(px(14.0)).text_color(
                                                if !self.library_grid_mode {
                                                    color(TEXT_PRIMARY)
                                                } else {
                                                    color(TEXT_MUTED)
                                                },
                                            )),
                                    ),
                            )
                            .when(!self.liked_tracks.is_empty(), |d| {
                                d.child(
                                    self.render_secondary_btn(
                                        "lib-shuffle-btn",
                                        "Shuffle",
                                        Some("icons/shuffle.svg"),
                                    )
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.play_shuffled(this.liked_tracks.clone(), cx);
                                    })),
                                )
                            })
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
            // Body: Smoothly Animated Transition between All / Playlists / Liked / Recent & Grid / List!
            .child(
                div()
                    .w_full()
                    .child(if show_recent {
                if self.recent_tracks.is_empty() {
                    div()
                        .p(px(28.0))
                        .rounded(px(16.0))
                        .bg(color(BG_ALABASTER))
                        .text_size(px(13.5))
                        .text_color(color(TEXT_MUTED))
                        .child("No recent listening history yet.")
                        .into_any_element()
                } else {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.0))
                        .children(self.recent_tracks.iter().enumerate().map(|(i, t)| {
                            self.render_track_row(
                                "lib-recent",
                                i,
                                t.clone(),
                                recent_q.clone(),
                                None,
                                cx,
                            )
                        }))
                        .into_any_element()
                }
            } else if self.library_grid_mode {
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(px(20.0))
                    // Liked Songs 1:1 Square Tile
                    .when(show_liked, |d| {
                        d.child(
                            div()
                                .id("lib-card-liked")
                                .w(px(card_w))
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::LikedSongs, cx);
                                }))
                                .child(
                                    div()
                                        .rounded(px(18.0))
                                        .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 6.0, 20.0)])
                                        .child(self.render_liked_art(
                                            card_w,
                                            18.0,
                                            card_w * 0.30,
                                        )),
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
                                                .text_size(px(14.5))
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
                    })
                    // User Playlists 1:1 Square Tiles with 2×2 Mosaics & Grain Fallback
                    .when(show_playlists, |d| {
                        d.children(self.playlists.iter().enumerate().map(|(i, pl)| {
                            let pid = pl.id.clone();
                            let pname = pl.name.clone();
                            let vis = if pl.is_public { "Public" } else { "Private" };
                            let sub = match self.playlist_counts.get(&pl.id).copied() {
                                Some(c) => format!(
                                    "{c} track{} • {vis}",
                                    if c == 1 { "" } else { "s" }
                                ),
                                None => format!("Playlist • {vis}"),
                            };
                            div()
                                .id(ElementId::Name(format!("lib-pl-{i}").into()))
                                .w(px(card_w))
                                .flex()
                                .flex_col()
                                .gap(px(10.0))
                                .cursor_pointer()
                                .hover(|s| s.opacity(0.92))
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.open_playlist(pid.clone(), cx);
                                }))
                                .child(
                                    div()
                                        .rounded(px(18.0))
                                        .shadow(vec![make_shadow(0x111114, 0.09, 5.0, 16.0)])
                                        .child(self.render_playlist_art(pl, card_w, 18.0)),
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
                                                .text_size(px(14.5))
                                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                                .text_color(color(TEXT_PRIMARY))
                                                .child(pname),
                                        )
                                        .child(
                                            div()
                                                .whitespace_nowrap()
                                                .text_size(px(12.0))
                                                .text_color(color(TEXT_MUTED))
                                                .child(sub),
                                        ),
                                )
                        }))
                    })
                    .into_any_element()
            } else {
                // Clean List View Mode
                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .when(show_liked, |d| {
                        d.child(
                            div()
                                .id("lib-list-liked")
                                .h(px(64.0))
                                .px(px(12.0))
                                .rounded(px(12.0))
                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                    this.navigate(Page::LikedSongs, cx);
                                }))
                                .child(self.render_liked_art(46.0, 10.0, 18.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .text_size(px(14.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_PRIMARY))
                                        .child("Liked Songs"),
                                )
                                .child(
                                    div()
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_MUTED))
                                        .child(format!("{} tracks", self.liked_tracks.len())),
                                ),
                        )
                    })
                    .when(show_playlists, |d| {
                        d.children(self.playlists.iter().enumerate().map(|(i, pl)| {
                            let pid = pl.id.clone();
                            let pname = pl.name.clone();
                            let count = self.playlist_counts.get(&pl.id).copied().unwrap_or(0);
                            div()
                                .id(ElementId::Name(format!("lib-list-pl-{i}").into()))
                                .h(px(64.0))
                                .px(px(12.0))
                                .rounded(px(12.0))
                                .hover(|s| s.bg(color(BG_ALABASTER)))
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(14.0))
                                .cursor_pointer()
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.open_playlist(pid.clone(), cx);
                                }))
                                .child(self.render_playlist_art(pl, 46.0, 10.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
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
                                        .text_size(px(12.5))
                                        .text_color(color(TEXT_MUTED))
                                        .child(format!(
                                            "{count} track{}",
                                            if count == 1 { "" } else { "s" }
                                        )),
                                )
                        }))
                    })
                    .into_any_element()
            })
                    .with_animation(
                        ElementId::Name(format!("lib-body-{lib_rev}").into()),
                        Animation::new(Duration::from_millis(190)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                        },
                    ),
            )
    }

    // ─── Page 4: Liked Songs Dedicated Page (Full-Width Responsive!) ────────────

    fn render_liked_songs_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let queue = self.liked_tracks.clone();
        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(22.0))
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.26, 8.0, 26.0)])
                            .child(self.render_liked_art(172.0, 22.0, 56.0)),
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
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(BRAND_PRIMARY))
                                    .child("COLLECTION"),
                            )
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(36.0))
                                    .line_height(px(40.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Liked Songs"),
                            )
                            .child(
                                div()
                                    .text_size(px(13.5))
                                    .text_color(color(TEXT_SECONDARY))
                                    .child(format!("{} saved tracks", self.liked_tracks.len())),
                            )
                            .child(
                                div()
                                    .pt(px(6.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        self.render_primary_btn(
                                            "liked-play-all",
                                            "Play All",
                                            Some("icons/play.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(20.0))
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            if let Some(first) = this.liked_tracks.first().cloned()
                                            {
                                                this.shuffle = false;
                                                this.play_track(
                                                    first,
                                                    Some(this.liked_tracks.clone()),
                                                    cx,
                                                );
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "liked-shuffle-all",
                                            "Shuffle",
                                            Some("icons/shuffle.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(16.0))
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.play_shuffled(this.liked_tracks.clone(), cx);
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
                    .child("Right-click any track or tap the heart in the player to save it here.")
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

    // ─── Page 5: Dedicated Playlist Page (2×2 Mosaic + Full-Width Responsive!) ──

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

        let pad_x = self.page_pad_x();
        let queue: Vec<ApiTrack> = self
            .active_playlist_items
            .iter()
            .map(|i| i.track.clone())
            .collect();
        let pid_del = pl.id.clone();

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_end()
                    .gap(px(26.0))
                    .child(
                        div()
                            .rounded(px(22.0))
                            .shadow(vec![make_shadow(0x111114, 0.14, 8.0, 26.0)])
                            .child(self.render_playlist_art(pl, 172.0, 22.0)),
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
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(
                                        div()
                                            .text_size(px(11.5))
                                            .font_weight(gpui::FontWeight::BOLD)
                                            .text_color(color(BRAND_PRIMARY))
                                            .child("PLAYLIST"),
                                    )
                                    .child(
                                        div()
                                            .id("pl-toggle-vis")
                                            .px(px(10.0))
                                            .py(px(2.0))
                                            .rounded_full()
                                            .bg(color(BG_SUBTLE))
                                            .hover(|s| s.bg(color(BG_HOVER)))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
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
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(34.0))
                                    .line_height(px(38.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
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
                                        .text_size(px(13.5))
                                        .text_color(color(TEXT_SECONDARY))
                                        .child(desc),
                                )
                            })
                            .child(
                                div()
                                    .text_size(px(13.0))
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
                                    .pt(px(6.0))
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
                                        .h(px(40.0))
                                        .px(px(20.0))
                                        .on_click(cx.listener({
                                            let q = queue.clone();
                                            move |this, _ev, _win, cx| {
                                                if let Some(first) = q.first().cloned() {
                                                    this.shuffle = false;
                                                    this.play_track(first, Some(q.clone()), cx);
                                                }
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "pl-shuffle-all",
                                            "Shuffle",
                                            Some("icons/shuffle.svg"),
                                        )
                                        .h(px(40.0))
                                        .px(px(16.0))
                                        .on_click(cx.listener({
                                            let q = queue.clone();
                                            move |this, _ev, _win, cx| {
                                                this.play_shuffled(q.clone(), cx);
                                            }
                                        })),
                                    )
                                    .child(
                                        self.render_secondary_btn(
                                            "pl-delete",
                                            "Delete",
                                            Some("icons/trash.svg"),
                                        )
                                        .h(px(40.0))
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
                            .child("This playlist is empty. Right-click any track to add it here."),
                    )
                    .child(
                        self.render_secondary_btn(
                            "pl-empty-search",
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

    // ─── Page 7: Editorial Magazine Wrapped Showcase (Zero SaaS KPI Boxes!) ─────

    fn render_wrapped_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let periods: [(&'static str, &'static str); 5] = [
            ("7d", "7 Days"),
            ("30d", "30 Days"),
            ("90d", "90 Days"),
            ("1y", "1 Year"),
            ("all", "All Time"),
        ];
        let active_p_idx = periods
            .iter()
            .position(|(c, _)| *c == self.wrapped_period)
            .unwrap_or(1);

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(26.0))
            .flex()
            .flex_col()
            .gap(px(26.0))
            // Header + Spring-Sliding Period Switcher
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    .child(self.render_section_heading("Your Loom", "Wrapped"))
                    .child(
                        div()
                            .relative()
                            .h(px(36.0))
                            .p(px(3.0))
                            .rounded(px(12.0))
                            .bg(color(BG_SUBTLE))
                            .flex()
                            .flex_row()
                            .items_center()
                            .child(
                                div()
                                    .absolute()
                                    .top(px(3.0))
                                    .left(px(3.0))
                                    .w(px(76.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
                                    .bg(color(BG_WHITE))
                                    .shadow(vec![make_shadow(0x111114, 0.08, 1.5, 5.0)])
                                    .with_spring(
                                        "wrapped-period-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0))
                                            .to((active_p_idx as f32) * 76.0),
                                        |el, x| el.left(px(3.0 + x)),
                                    ),
                            )
                            .children(periods.into_iter().map(|(code, label)| {
                                let active = self.wrapped_period == code;
                                div()
                                    .id(ElementId::Name(format!("wrap-{code}").into()))
                                    .relative()
                                    .w(px(76.0))
                                    .h(px(30.0))
                                    .rounded(px(9.0))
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
            .child(if self.wrapped_loading {
                div()
                    .py(px(80.0))
                    .flex()
                    .justify_center()
                    .text_size(px(14.5))
                    .text_color(color(TEXT_MUTED))
                    .child("Composing your listening story...")
                    .into_any_element()
            } else if let Some(w) = &self.wrapped_data {
                let peak_str = w
                    .peak_listening_hour
                    .map(|h| format!("{h:02}:00"))
                    .unwrap_or_else(|| "—".to_string());
                let max_artist_plays = w.top_artists.first().map(|a| a.plays.max(1)).unwrap_or(1);
                let total_artist_plays: u64 =
                    w.top_artists.iter().map(|a| a.plays).sum::<u64>().max(1);
                let top_artist_name = w
                    .top_artists
                    .first()
                    .map(|a| a.name.clone())
                    .unwrap_or_else(|| "Discovering".to_string());
                let top_track = w.top_tracks.first().cloned();
                let time_headline = if w.total_minutes >= 60 {
                    format!("{}h {}m", w.total_minutes / 60, w.total_minutes % 60)
                } else {
                    format!("{} min", w.total_minutes)
                };
                let period_label = periods[active_p_idx].1;

                div()
                    .w_full()
                    .flex()
                    .flex_col()
                    .gap(px(26.0))
                    // Editorial Magazine Spotlight Poster
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .min_h(px(236.0))
                            .rounded(px(22.0))
                            .overflow_hidden()
                            .shadow(vec![make_shadow(BRAND_PRIMARY, 0.22, 12.0, 34.0)])
                            // Lush textured warm gradient poster art (with matching 22px radius)
                            .child(
                                img("images/gradient.jpeg")
                                    .absolute()
                                    .inset_0()
                                    .size_full()
                                    .rounded(px(22.0))
                                    .object_fit(ObjectFit::Cover),
                            )
                            // Deep cinematic editorial scrim for razor-sharp white display typography
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .rounded(px(22.0))
                                    .bg(linear_gradient(
                                        125.0,
                                        linear_color_stop(color_alpha(0x16121ACC), 0.0),
                                        linear_color_stop(color_alpha(0x2A181299), 1.0),
                                    )),
                            )
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .p(px(34.0))
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(28.0))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .flex()
                                            .flex_col()
                                            .gap(px(12.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(8.0))
                                                    .child(
                                                        div()
                                                            .px(px(10.0))
                                                            .py(px(3.0))
                                                            .rounded_full()
                                                            .bg(color_alpha(0xFFFFFF22))
                                                            .text_size(px(11.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_ON_BRAND))
                                                            .child(format!(
                                                                "SOUND REPORT • {}",
                                                                period_label.to_uppercase()
                                                            )),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_baseline()
                                                    .gap(px(14.0))
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(54.0))
                                                            .line_height(px(58.0))
                                                            .font_weight(
                                                                gpui::FontWeight::EXTRA_BOLD,
                                                            )
                                                            .text_color(color(TEXT_ON_BRAND))
                                                            .child(time_headline),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(18.0))
                                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                                            .text_color(color_alpha(0xFFFFFFBB))
                                                            .child("of pure music"),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .text_size(px(15.0))
                                                    .text_color(color_alpha(0xFFFFFFDD))
                                                    .child(format!(
                                                        "Your #1 artist was {top_artist_name}."
                                                    )),
                                            )
                                            // Woven editorial glass badges (replaces sterile SaaS boxes!)
                                            .child(
                                                div()
                                                    .pt(px(6.0))
                                                    .flex()
                                                    .flex_row()
                                                    .flex_wrap()
                                                    .gap(px(10.0))
                                                    .children(
                                                        [
                                                            format!("{} plays", w.total_plays),
                                                            format!(
                                                                "{} active days",
                                                                w.active_days_count
                                                            ),
                                                            format!("Peak listening • {peak_str}"),
                                                        ]
                                                        .into_iter()
                                                        .map(|pill| {
                                                            div()
                                                                .px(px(14.0))
                                                                .py(px(7.0))
                                                                .rounded_full()
                                                                .bg(color_alpha(0xFFFFFF1C))
                                                                .border_1()
                                                                .border_color(color_alpha(
                                                                    0xFFFFFF2A,
                                                                ))
                                                                .text_size(px(12.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child(pill)
                                                        }),
                                                    ),
                                            ),
                                    )
                                    // Right: #1 Track Vinyl Spotlight
                                    .when_some(top_track, |d, tt| {
                                        let cov = tt.cover_url.clone();
                                        d.child(
                                            div()
                                                .flex_shrink_0()
                                                .p(px(14.0))
                                                .rounded(px(18.0))
                                                .bg(color_alpha(0x00000038))
                                                .border_1()
                                                .border_color(color_alpha(0xFFFFFF22))
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .gap(px(10.0))
                                                .child(
                                                    div()
                                                        .rounded(px(14.0))
                                                        .shadow(vec![make_shadow(
                                                            0x000000, 0.36, 10.0, 24.0,
                                                        )])
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            134.0,
                                                            14.0,
                                                        )),
                                                )
                                                .child(
                                                    div()
                                                        .w(px(140.0))
                                                        .flex()
                                                        .flex_col()
                                                        .items_center()
                                                        .gap(px(3.0))
                                                        .child(
                                                            div()
                                                                .text_center()
                                                                .text_size(px(10.5))
                                                                .font_weight(gpui::FontWeight::BOLD)
                                                                .text_color(color(BRAND_PEACH))
                                                                .child("#1 MOST PLAYED"),
                                                        )
                                                        .child(
                                                            div()
                                                                .w_full()
                                                                .text_center()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(13.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_ON_BRAND))
                                                                .child(tt.title.clone()),
                                                        ),
                                                ),
                                        )
                                    }),
                            ),
                    )
                    // 2-Column Editorial Breakdown: Top Artists + Top Tracks
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_row()
                            .gap(px(24.0))
                            // Left: Top Artists Podium & Visual Share Bars
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(24.0))
                                    .rounded(px(22.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(18.0))
                                    .child(self.render_section_heading("Top", "Artists"))
                                    .child(if w.top_artists.is_empty() {
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Play tracks to populate your top artists.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(15.0))
                                            .children(w.top_artists.iter().take(7).enumerate().map(
                                                |(i, a)| {
                                                    let ratio = (a.plays as f32
                                                        / max_artist_plays as f32)
                                                        .clamp(0.08, 1.0);
                                                    let share = ((a.plays as f32
                                                        / total_artist_plays as f32)
                                                        * 100.0)
                                                        .round()
                                                        as u32;
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(14.0))
                                                        .child(
                                                            div()
                                                                .w(px(28.0))
                                                                .flex_shrink_0()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(18.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::EXTRA_BOLD,
                                                                )
                                                                .text_color(if i == 0 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(0xC2C2CE)
                                                                })
                                                                .child(format!("{:02}", i + 1)),
                                                        )
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .flex()
                                                                .flex_col()
                                                                .gap(px(6.0))
                                                                .child(
                                                                    div()
                                                                        .flex()
                                                                        .flex_row()
                                                                        .justify_between()
                                                                        .items_baseline()
                                                                        .child(
                                                                            div()
                                                                                .whitespace_nowrap()
                                                                                .overflow_hidden()
                                                                                .text_ellipsis()
                                                                                .text_size(px(14.0))
                                                                                .font_weight(
                                                                                    gpui::FontWeight::SEMIBOLD,
                                                                                )
                                                                                .text_color(color(
                                                                                    TEXT_PRIMARY,
                                                                                ))
                                                                                .child(
                                                                                    a.name.clone(),
                                                                                ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .flex_shrink_0()
                                                                                .text_size(px(12.0))
                                                                                .text_color(color(
                                                                                    TEXT_MUTED,
                                                                                ))
                                                                                .child(format!(
                                                                                    "{} plays • {}%",
                                                                                    a.plays, share
                                                                                )),
                                                                        ),
                                                                )
                                                                .child(
                                                                    div()
                                                                        .h(px(7.0))
                                                                        .w_full()
                                                                        .rounded_full()
                                                                        .bg(color(0xE8E8F0))
                                                                        .overflow_hidden()
                                                                        .child(
                                                                            div()
                                                                                .h_full()
                                                                                .w(gpui::relative(
                                                                                    ratio,
                                                                                ))
                                                                                .rounded_full()
                                                                                .bg(if i == 0 {
                                                                                    linear_gradient(
                                                                                        90.0,
                                                                                        linear_color_stop(
                                                                                            color(BRAND_PRIMARY),
                                                                                            0.0,
                                                                                        ),
                                                                                        linear_color_stop(
                                                                                            color(0xF69B75),
                                                                                            1.0,
                                                                                        ),
                                                                                    )
                                                                                } else {
                                                                                    linear_gradient(
                                                                                        90.0,
                                                                                        linear_color_stop(
                                                                                            color(0x2B2B33),
                                                                                            0.0,
                                                                                        ),
                                                                                        linear_color_stop(
                                                                                            color(0x4A4A58),
                                                                                            1.0,
                                                                                        ),
                                                                                    )
                                                                                }),
                                                                        ),
                                                                ),
                                                        )
                                                },
                                            ))
                                            .into_any_element()
                                    }),
                            )
                            // Right: Top Tracks Ranked Showcase (Click to Search/Play!)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .p(px(24.0))
                                    .rounded(px(22.0))
                                    .bg(color(BG_ALABASTER))
                                    .border_1()
                                    .border_color(color(BORDER_SUBTLE))
                                    .flex()
                                    .flex_col()
                                    .gap(px(16.0))
                                    .child(self.render_section_heading("Top", "Tracks"))
                                    .child(if w.top_tracks.is_empty() {
                                        div()
                                            .text_size(px(13.5))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Your most played tracks will appear here.")
                                            .into_any_element()
                                    } else {
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.0))
                                            .children(w.top_tracks.iter().take(7).enumerate().map(
                                                |(i, t)| {
                                                    let t_title = t.title.clone();
                                                    let cov = t.cover_url.clone();
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("wrap-trk-{i}").into(),
                                                        ))
                                                        .h(px(58.0))
                                                        .px(px(10.0))
                                                        .rounded(px(13.0))
                                                        .hover(|s| s.bg(color(BG_WHITE)))
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(12.0))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.navigate(Page::Search, cx);
                                                                this.run_search_query(
                                                                    t_title.clone(),
                                                                    cx,
                                                                );
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .w(px(24.0))
                                                                .flex_shrink_0()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(16.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::EXTRA_BOLD,
                                                                )
                                                                .text_color(if i == 0 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(0xC2C2CE)
                                                                })
                                                                .child(format!("{:02}", i + 1)),
                                                        )
                                                        .child(self.render_cover(
                                                            cov.as_deref(),
                                                            44.0,
                                                            10.0,
                                                        ))
                                                        .child(
                                                            div()
                                                                .flex_1()
                                                                .min_w_0()
                                                                .whitespace_nowrap()
                                                                .overflow_hidden()
                                                                .text_ellipsis()
                                                                .text_size(px(13.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child(t.title.clone()),
                                                        )
                                                        .child(
                                                            div()
                                                                .px(px(10.0))
                                                                .py(px(4.0))
                                                                .rounded_full()
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(BORDER_SUBTLE))
                                                                .flex_shrink_0()
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(color(TEXT_SECONDARY))
                                                                .child(format!("{}×", t.plays)),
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

    // ─── Page 8: Fully Spring-Animated Settings Studio ──────────────────────────

    fn render_settings_page(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let pad_x = self.page_pad_x();
        let email = self
            .user
            .email
            .clone()
            .unwrap_or_else(|| "No email linked".to_string());
        let qualities = [("low", "Low"), ("medium", "Medium"), ("high", "High")];
        let qual_idx = qualities
            .iter()
            .position(|(v, _)| *v == self.settings_audio_quality.as_str())
            .unwrap_or(2);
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
        let sec_idx = self.settings_section.index();
        let set_rev = self.settings_anim_rev;

        div()
            .w_full()
            .px(px(pad_x))
            .py(px(28.0))
            .flex()
            .flex_row()
            .items_start()
            .gap(px(28.0))
            // Left Sidebar with Spring-Gliding Active Pill
            .child(
                div()
                    .w(px(236.0))
                    .flex_shrink_0()
                    .p(px(12.0))
                    .rounded(px(20.0))
                    .bg(color(BG_ALABASTER))
                    .border_1()
                    .border_color(color(BORDER_SUBTLE))
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(6.0))
                            .text_size(px(11.0))
                            .font_weight(gpui::FontWeight::BOLD)
                            .text_color(color(TEXT_MUTED))
                            .child("SETTINGS"),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .gap(px(4.0))
                            // Spring-animated sliding white card indicator
                            .child(
                                div()
                                    .absolute()
                                    .left_0()
                                    .right_0()
                                    .top(px(0.0))
                                    .h(px(38.0))
                                    .rounded(px(11.0))
                                    .bg(color(BG_WHITE))
                                    .shadow(vec![make_shadow(0x111114, 0.07, 2.0, 6.0)])
                                    .with_spring(
                                        "settings-sidebar-pill",
                                        SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0))
                                            .to((sec_idx as f32) * 42.0),
                                        |el, y| el.top(px(y)),
                                    ),
                            )
                            .children(sections.into_iter().map(|(sec, label, icon)| {
                                let active = self.settings_section == sec;
                                div()
                                    .id(ElementId::Name(format!("set-nav-{label}").into()))
                                    .relative()
                                    .h(px(38.0))
                                    .px(px(11.0))
                                    .rounded(px(11.0))
                                    .hover(|s| {
                                        if active {
                                            s
                                        } else {
                                            s.bg(color_alpha(0x11111408))
                                        }
                                    })
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .cursor_pointer()
                                    .on_click(cx.listener(move |this, _ev, _win, cx| {
                                        if this.settings_section != sec {
                                            this.settings_section = sec;
                                            this.settings_anim_rev =
                                                this.settings_anim_rev.wrapping_add(1);
                                            cx.notify();
                                        }
                                    }))
                                    .child(svg().path(icon).size(px(15.0)).text_color(if active {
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
                            })),
                    )
                    .child(
                        div()
                            .mt(px(10.0))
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
            // Right Section Panel with Smooth Entrance Animation on Every Tab Click!
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .max_w(px(860.0))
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
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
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
                                            .justify_between()
                                            .gap(px(16.0))
                                            .child(
                                                div()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .gap(px(16.0))
                                                    .child(
                                                        div()
                                                            .id("settings-avatar-pick")
                                                            .rounded_full()
                                                            .cursor_pointer()
                                                            .hover(|s| s.opacity(0.86))
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.pick_and_upload_avatar(cx);
                                                                },
                                                            ))
                                                            .child(self.render_user_avatar(60.0)),
                                                    )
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
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child(
                                                                        self.user
                                                                            .display_name
                                                                            .clone()
                                                                            .unwrap_or_else(|| {
                                                                                self.user
                                                                                    .username
                                                                                    .clone()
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
                                                self.render_secondary_btn(
                                                    "settings-change-avatar-btn",
                                                    if self.avatar_uploading {
                                                        "Uploading..."
                                                    } else {
                                                        "Change Photo"
                                                    },
                                                    Some("icons/user.svg"),
                                                )
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.pick_and_upload_avatar(cx);
                                                })),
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
                                                    .relative()
                                                    .w(px(46.0))
                                                    .h(px(26.0))
                                                    .rounded_full()
                                                    .bg(if self.settings_is_public {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(0xD2D2DC)
                                                    })
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                                        this.settings_is_public =
                                                            !this.settings_is_public;
                                                        cx.notify();
                                                    }))
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top(px(3.0))
                                                            .left(px(3.0))
                                                            .size(px(20.0))
                                                            .rounded_full()
                                                            .bg(color(BG_WHITE))
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.16, 1.5, 4.0,
                                                            )])
                                                            .with_spring(
                                                                "settings-public-knob",
                                                                SpringAnimation::new(
                                                                    SpringConfig::new(
                                                                        480.0, 28.0, 1.0,
                                                                    ),
                                                                )
                                                                .to(if self.settings_is_public {
                                                                    20.0
                                                                } else {
                                                                    0.0
                                                                }),
                                                                |el, x| el.left(px(3.0 + x)),
                                                            ),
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
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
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
                                                    .relative()
                                                    .h(px(36.0))
                                                    .p(px(3.0))
                                                    .rounded(px(11.0))
                                                    .bg(color(BG_SUBTLE))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .child(
                                                        div()
                                                            .absolute()
                                                            .top(px(3.0))
                                                            .left(px(3.0))
                                                            .w(px(74.0))
                                                            .h(px(30.0))
                                                            .rounded(px(8.0))
                                                            .bg(color(BG_WHITE))
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.08, 1.5, 4.0,
                                                            )])
                                                            .with_spring(
                                                                "settings-qual-pill",
                                                                SpringAnimation::new(
                                                                    SpringConfig::new(
                                                                        440.0, 30.0, 1.0,
                                                                    ),
                                                                )
                                                                .to((qual_idx as f32) * 74.0),
                                                                |el, x| el.left(px(3.0 + x)),
                                                            ),
                                                    )
                                                    .children(qualities.into_iter().map(
                                                        |(val, label)| {
                                                            let active =
                                                                self.settings_audio_quality == val;
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("qual-{val}").into(),
                                                                ))
                                                                .relative()
                                                                .w(px(74.0))
                                                                .h(px(30.0))
                                                                .rounded(px(8.0))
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
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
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
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(26.0))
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
                    })
                    .with_animation(
                        ElementId::Name(format!("settings-sec-enter-{set_rev}").into()),
                        Animation::new(Duration::from_millis(190)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).pt(px((1.0 - ease) * 8.0))
                        },
                    ),
            )
    }

    // ─── Dynamic Ambient Live Lyrics View (GPU-Blurred Cover + Spring Line Scroll!) ─

    /// Dedicated Fullscreen Visual Lyrics Stage (completely separate from Classic Lyrics!)
    fn render_visual_lyrics_stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(track) = self.current_track.clone() else {
            return div().size_full().bg(color(0x030305)).into_any_element();
        };
        let Some(lyrics_ref) = self.current_lyrics.as_ref() else {
            return div().size_full().bg(color(0x030305)).into_any_element();
        };
        let mode = self.visual_lyrics_mode;
        let light = mode.is_light_canvas();
        let effective_ms = (self.display_pos_ms as i64 - lyrics_ref.offset_ms).max(0) as f64;
        let ambient_scene = track
            .cover_url
            .as_deref()
            .and_then(|u| self.ambient_cache.get(u))
            .cloned();
        let base_rgb = ambient_scene
            .as_ref()
            .map(|s| s.base_rgb)
            .unwrap_or(0x101016);
        let accent_rgbs: Vec<u32> = ambient_scene
            .as_ref()
            .map(|s| s.accent_rgbs.clone())
            .unwrap_or_default();
        let orbs: Vec<Arc<Image>> = ambient_scene.map(|s| s.orbs).unwrap_or_default();
        let vw = self.viewport_w.max(980.0);
        let vh = self.viewport_h.max(660.0);
        let mode_rev = self.visual_mode_rev;

        let hud_bg = if light {
            color_alpha(0xFFFFFFDC)
        } else {
            color_alpha(0x14151CCC)
        };
        let hud_border = if light {
            color_alpha(0x11121818)
        } else {
            color_alpha(0xFFFFFF1E)
        };
        let hud_text = if light {
            color(TEXT_PRIMARY)
        } else {
            color(TEXT_ON_BRAND)
        };
        let hud_muted = if light {
            color(TEXT_SECONDARY)
        } else {
            color_alpha(0xFFFFFF99)
        };

        div()
            .relative()
            .size_full()
            .overflow_hidden()
            // Layer 1: Full-Viewport 120fps Kinetic Visual Lyrics Canvas
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(visual_lyrics::render_visual_canvas(
                        mode,
                        &track,
                        lyrics_ref,
                        effective_ms,
                        self.anim_time_s,
                        vw,
                        vh,
                        base_rgb,
                        &accent_rgbs,
                        &orbs,
                    ))
                    .with_animation(
                        ElementId::Name(format!("vis-mode-{mode_rev}").into()),
                        Animation::new(Duration::from_millis(220)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease)
                        },
                    ),
            )
            // Layer 2: Minimal Adaptive Top Bar (Back + Draggable Region + Window Controls)
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .right_0()
                    .h(px(52.0))
                    .pl(px(16.0))
                    .pr(px(8.0))
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .id("vis-back-pill")
                            .h(px(32.0))
                            .px(px(12.0))
                            .rounded(px(10.0))
                            .bg(if light {
                                color_alpha(0x11121810)
                            } else {
                                color_alpha(0xFFFFFF18)
                            })
                            .hover(move |s| {
                                s.bg(if light {
                                    color_alpha(0x1112181E)
                                } else {
                                    color_alpha(0xFFFFFF2A)
                                })
                            })
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .cursor_pointer()
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                this.set_visual_open(false, cx);
                            }))
                            .child(
                                svg()
                                    .path("icons/chevron-down.svg")
                                    .size(px(14.0))
                                    .text_color(hud_text),
                            )
                            .child(
                                div()
                                    .text_size(px(12.5))
                                    .font_weight(gpui::FontWeight::MEDIUM)
                                    .text_color(hud_text)
                                    .child("Back"),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .window_control_area(WindowControlArea::Drag),
                    )
                    .child(self.window_chrome.clone()),
            )
            // Layer 3: Minimal Floating Bottom HUD (Mini Track + Play/Pause + Tunnel / Book Switcher ONLY)
            .child(
                div()
                    .absolute()
                    .bottom(px(20.0))
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(
                        div()
                            .h(px(46.0))
                            .px(px(10.0))
                            .rounded_full()
                            .bg(hud_bg)
                            .border_1()
                            .border_color(hud_border)
                            .shadow(vec![make_shadow(0x0A0B10, 0.22, 8.0, 24.0)])
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(10.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(8.0))
                                    .child(self.render_cover(track.cover_url.as_deref(), 28.0, 8.0))
                                    .child(
                                        div()
                                            .max_w(px(140.0))
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.0))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(hud_text)
                                            .child(track.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .id("vis-hud-play")
                                            .size(px(28.0))
                                            .rounded_full()
                                            .bg(color(BRAND_PRIMARY))
                                            .hover(|s| s.bg(color(BRAND_HOVER)))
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
                                                    .size(px(12.0))
                                                    .text_color(color(TEXT_ON_BRAND)),
                                            ),
                                    ),
                            )
                            .child(div().w(px(1.0)).h(px(20.0)).bg(hud_border))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(3.0))
                                    .children(VisualLyricsMode::ALL.into_iter().map(|m| {
                                        let active = self.visual_lyrics_mode == m;
                                        let lbl = m.label();
                                        div()
                                            .id(ElementId::Name(format!("vis-hud-m-{lbl}").into()))
                                            .h(px(30.0))
                                            .px(px(12.0))
                                            .rounded_full()
                                            .bg(if active {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color_alpha(0x00000000)
                                            })
                                            .hover(move |s| {
                                                if active {
                                                    s
                                                } else {
                                                    s.bg(if light {
                                                        color_alpha(0x11121810)
                                                    } else {
                                                        color_alpha(0xFFFFFF18)
                                                    })
                                                }
                                            })
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.open_visual_lyrics_mode(m, cx);
                                            }))
                                            .child(
                                                div()
                                                    .whitespace_nowrap()
                                                    .text_size(px(11.5))
                                                    .font_weight(if active {
                                                        gpui::FontWeight::BOLD
                                                    } else {
                                                        gpui::FontWeight::MEDIUM
                                                    })
                                                    .text_color(if active {
                                                        color(TEXT_ON_BRAND)
                                                    } else {
                                                        hud_muted
                                                    })
                                                    .child(lbl),
                                            )
                                    })),
                            ),
                    ),
            )
            .into_any_element()
    }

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
                                                            .child(self.render_artist_links(
                                                                "lyrics-deck".into(),
                                                                &track.artists,
                                                                m.deck_artist_sz,
                                                                color_alpha(0xFFFFFF99),
                                                                color(TEXT_ON_BRAND),
                                                                cx,
                                                            )),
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
                            // Right: Spring-Scrolling Smooth 120fps Progressive Lyrics (Mouse-Wheel Scrollable!)
                            .child(
                                div()
                                    .id("lyrics-stage-column")
                                    .relative()
                                    .flex_1()
                                    .h_full()
                                    .overflow_hidden()
                                    .on_scroll(cx.listener(
                                        |this, ev: &gpui::ScrollEvent, _win, cx| {
                                            let dy: f32 = match ev.delta {
                                                gpui::ScrollDelta::Pixels(p) => p.y.into(),
                                                gpui::ScrollDelta::Lines(l) => l.y * 52.0,
                                            };
                                            this.lyrics_manual_offset =
                                                (this.lyrics_manual_offset + dy).clamp(-3600.0, 3600.0);
                                            this.lyrics_last_scroll = Some(Instant::now());
                                            cx.notify();
                                        },
                                    ))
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
                                                                        this.lyrics_manual_offset = 0.0;
                                                                        this.lyrics_last_scroll = None;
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
                                                                        this.lyrics_manual_offset = 0.0;
                                                                        this.lyrics_last_scroll = None;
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
                                            let plain_lines: Vec<String> = plain
                                                .lines()
                                                .map(|s| s.trim().to_string())
                                                .filter(|s| !s.is_empty())
                                                .collect();
                                            div()
                                                .id("lyrics-plain-scroll")
                                                .size_full()
                                                .overflow_y_scroll()
                                                .py(px(36.0))
                                                .flex()
                                                .flex_col()
                                                .gap(px(16.0))
                                                .children(plain_lines.into_iter().map(|ln| {
                                                    div()
                                                        .text_size(px(
                                                            (m.font_sz * 0.84).clamp(22.0, 34.0),
                                                        ))
                                                        .line_height(px(
                                                            (m.line_lh * 0.86).clamp(32.0, 46.0),
                                                        ))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color_alpha(0xFFFFFFDD))
                                                        .child(ln)
                                                }))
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

    // ─── Slide-In Queue Drawer (Up Next / File d'attente) ───────────────────────

    fn render_queue_drawer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rev = self.queue_anim_rev;
        let cur_id = self.current_track.as_ref().map(|t| t.id.clone());
        let cur_idx = cur_id
            .as_ref()
            .and_then(|id| self.queue.iter().position(|t| &t.id == id));
        let upcoming: Vec<(usize, ApiTrack)> = if let Some(ci) = cur_idx {
            self.queue
                .iter()
                .enumerate()
                .skip(ci + 1)
                .map(|(i, t)| (i, t.clone()))
                .collect()
        } else {
            self.queue
                .iter()
                .enumerate()
                .map(|(i, t)| (i, t.clone()))
                .collect()
        };
        let full_q = self.queue.clone();

        div()
            .id("queue-drawer-panel")
            .w(px(344.0))
            .h_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .border_l_1()
            .border_color(color(BORDER_SUBTLE))
            .flex()
            .flex_col()
            .child(
                div()
                    .h(px(54.0))
                    .px(px(18.0))
                    .border_b_1()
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
                            .gap(px(8.0))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(17.0))
                                    .font_weight(gpui::FontWeight::BOLD)
                                    .text_color(color(TEXT_PRIMARY))
                                    .child("Up Next"),
                            )
                            .child(
                                div()
                                    .px(px(7.0))
                                    .py(px(2.0))
                                    .rounded_full()
                                    .bg(color(BG_SUBTLE))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_MUTED))
                                    .child(format!("{}", upcoming.len())),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(6.0))
                            .when(!upcoming.is_empty(), |d| {
                                d.child(
                                    div()
                                        .id("queue-clear-btn")
                                        .px(px(8.0))
                                        .py(px(4.0))
                                        .rounded(px(7.0))
                                        .hover(|s| s.bg(color(BG_SUBTLE)))
                                        .text_size(px(12.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(color(TEXT_SECONDARY))
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.clear_upcoming_queue(cx);
                                        }))
                                        .child("Clear"),
                                )
                            })
                            .child(
                                div()
                                    .id("queue-close-btn")
                                    .size(px(28.0))
                                    .rounded(px(8.0))
                                    .hover(|s| s.bg(color(BG_SUBTLE)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_queue(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/x.svg")
                                            .size(px(13.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .id("queue-scroll-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(14.0))
                    .flex()
                    .flex_col()
                    .gap(px(14.0))
                    .when_some(self.current_track.clone(), |d, cur| {
                        let cov = cur.cover_url.clone();
                        let title = cur.title.clone();
                        let artist = cur.artist_line();
                        d.child(
                            div()
                                .flex()
                                .flex_col()
                                .gap(px(8.0))
                                .child(
                                    div()
                                        .px(px(4.0))
                                        .text_size(px(11.0))
                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                        .text_color(color(TEXT_MUTED))
                                        .child("NOW PLAYING"),
                                )
                                .child(
                                    div()
                                        .p(px(10.0))
                                        .rounded(px(14.0))
                                        .bg(color(BRAND_TINT))
                                        .border_1()
                                        .border_color(color(BRAND_PEACH))
                                        .flex()
                                        .flex_row()
                                        .items_center()
                                        .gap(px(11.0))
                                        .child(self.render_cover(cov.as_deref(), 44.0, 9.0))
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
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(BRAND_PRIMARY))
                                                        .child(title),
                                                )
                                                .child(
                                                    div()
                                                        .w_full()
                                                        .whitespace_nowrap()
                                                        .overflow_hidden()
                                                        .text_ellipsis()
                                                        .text_size(px(11.5))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child(artist),
                                                ),
                                        ),
                                ),
                        )
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(
                                div()
                                    .px(px(4.0))
                                    .text_size(px(11.0))
                                    .font_weight(gpui::FontWeight::SEMIBOLD)
                                    .text_color(color(TEXT_MUTED))
                                    .child("NEXT IN QUEUE"),
                            )
                            .child(if upcoming.is_empty() {
                                div()
                                    .p(px(20.0))
                                    .rounded(px(14.0))
                                    .bg(color(BG_ALABASTER))
                                    .text_size(px(12.5))
                                    .text_color(color(TEXT_MUTED))
                                    .child("Right-click any track and choose Play Next or Add to Queue.")
                                    .into_any_element()
                            } else {
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.0))
                                    .children(upcoming.into_iter().map(|(q_idx, t)| {
                                        let t_play = t.clone();
                                        let q_clone = full_q.clone();
                                        let cov = t.cover_url.clone();
                                        let title = t.title.clone();
                                        let artist = t.artist_line();
                                        div()
                                            .id(ElementId::Name(format!("q-item-{q_idx}").into()))
                                            .h(px(52.0))
                                            .px(px(8.0))
                                            .rounded(px(10.0))
                                            .hover(|s| s.bg(color(BG_ALABASTER)))
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .gap(px(10.0))
                                            .cursor_pointer()
                                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                                this.play_track(
                                                    t_play.clone(),
                                                    Some(q_clone.clone()),
                                                    cx,
                                                );
                                            }))
                                            .child(self.render_cover(cov.as_deref(), 36.0, 8.0))
                                            .child(
                                                div()
                                                    .flex_1()
                                                    .min_w_0()
                                                    .flex()
                                                    .flex_col()
                                                    .gap(px(1.0))
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(12.5))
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
                                                            .text_size(px(11.5))
                                                            .text_color(color(TEXT_MUTED))
                                                            .child(artist),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("q-rem-{q_idx}").into(),
                                                    ))
                                                    .size(px(24.0))
                                                    .flex_shrink_0()
                                                    .rounded(px(6.0))
                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                    .flex()
                                                    .items_center()
                                                    .justify_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            cx.stop_propagation();
                                                            this.remove_from_queue(q_idx, cx);
                                                        },
                                                    ))
                                                    .child(
                                                        svg()
                                                            .path("icons/x.svg")
                                                            .size(px(11.0))
                                                            .text_color(color(TEXT_MUTED)),
                                                    ),
                                            )
                                    }))
                                    .into_any_element()
                            }),
                    ),
            )
            .with_animation(
                ElementId::Name(format!("queue-slide-{rev}").into()),
                Animation::new(Duration::from_millis(220)),
                |el, delta| {
                    let ease = 1.0 - (1.0 - delta).powi(3);
                    el.opacity(ease).ml(px((1.0 - ease) * 28.0))
                },
            )
    }

    // ─── Spring-Animated Right-Click Track Context Menu ─────────────────────────

    fn render_context_menu(
        &self,
        menu: TrackContextMenu,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let track = menu.track;
        let is_liked = self.liked_ids.contains(&track.id);
        let t_radio = track.clone();
        let t_next = track.clone();
        let t_queue = track.clone();
        let t_like = track.clone();
        let t_copy = track.clone();
        let t_pl = track.clone();
        let rem_id = menu.removable_item_id;
        let show_pls = menu.show_playlists;
        let rev = menu.rev;

        let menu_row = |id: &'static str, icon: &'static str, label: &'static str, danger: bool| {
            div()
                .id(id)
                .h(px(36.0))
                .px(px(10.0))
                .rounded(px(9.0))
                .hover(move |s| {
                    s.bg(if danger {
                        color(0xFEE2E2)
                    } else {
                        color(BG_SUBTLE)
                    })
                })
                .flex()
                .flex_row()
                .items_center()
                .gap(px(10.0))
                .cursor_pointer()
                .child(svg().path(icon).size(px(15.0)).text_color(if danger {
                    color(DANGER)
                } else {
                    color(TEXT_SECONDARY)
                }))
                .child(
                    div()
                        .flex_1()
                        .whitespace_nowrap()
                        .text_size(px(13.0))
                        .font_weight(gpui::FontWeight::MEDIUM)
                        .text_color(if danger {
                            color(DANGER)
                        } else {
                            color(TEXT_PRIMARY)
                        })
                        .child(label),
                )
        };

        div()
            .id("ctx-menu-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _ev, _win, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _ev, _win, cx| {
                    this.close_context_menu(cx);
                }),
            )
            .child(
                div()
                    .id("ctx-menu-card")
                    .absolute()
                    .left(px(menu.x))
                    .top(px(menu.y))
                    .w(px(248.0))
                    .p(px(6.0))
                    .rounded(px(15.0))
                    .bg(color(0xFAFAFC))
                    .border_1()
                    .border_color(color(BORDER_DEFAULT))
                    .shadow(vec![
                        make_shadow(0x111114, 0.14, 10.0, 28.0),
                        make_shadow(0x111114, 0.05, 2.0, 6.0),
                    ])
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    // Mini Track Header inside Menu
                    .child(
                        div()
                            .px(px(10.0))
                            .py(px(7.0))
                            .mb(px(2.0))
                            .border_b_1()
                            .border_color(color(BORDER_SUBTLE))
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(9.0))
                            .child(self.render_cover(track.cover_url.as_deref(), 32.0, 7.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.5))
                                            .font_weight(gpui::FontWeight::SEMIBOLD)
                                            .text_color(color(TEXT_PRIMARY))
                                            .child(track.title.clone()),
                                    )
                                    .child(
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(11.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child(track.artist_line()),
                                    ),
                            ),
                    )
                    // Go to Artist (when track has an artist)
                    .when_some(track.artists.first().cloned(), |d, primary_artist| {
                        d.child(
                            menu_row("ctx-artist", "icons/user.svg", "Go to Artist", false)
                                .on_click(cx.listener(move |this, _ev, _win, cx| {
                                    this.close_context_menu(cx);
                                    this.open_artist_by_name(primary_artist.clone(), cx);
                                })),
                        )
                    })
                    // Start Radio
                    .child(
                        menu_row("ctx-radio", "icons/radio.svg", "Start Radio", false).on_click(
                            cx.listener(move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                this.start_track_radio(t_radio.clone(), cx);
                            }),
                        ),
                    )
                    // Play Next
                    .child(
                        menu_row("ctx-play-next", "icons/play-next.svg", "Play Next", false)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                this.close_context_menu(cx);
                                this.queue_play_next(t_next.clone(), cx);
                            })),
                    )
                    // Add to Queue
                    .child(
                        menu_row(
                            "ctx-add-queue",
                            "icons/list-plus.svg",
                            "Add to Queue",
                            false,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.close_context_menu(cx);
                            this.queue_add_end(t_queue.clone(), cx);
                        })),
                    )
                    .child(div().h(px(1.0)).mx(px(8.0)).my(px(2.0)).bg(color(BORDER_SUBTLE)))
                    // Like / Unlike
                    .child(
                        menu_row(
                            "ctx-like",
                            if is_liked {
                                "icons/heart.svg"
                            } else {
                                "icons/heart-outline.svg"
                            },
                            if is_liked {
                                "Remove from Liked"
                            } else {
                                "Like Song"
                            },
                            false,
                        )
                        .on_click(cx.listener(move |this, _ev, _win, cx| {
                            this.close_context_menu(cx);
                            this.toggle_like(t_like.clone(), cx);
                        })),
                    )
                    // Add to Playlist (expands real playlist chooser!)
                    .child(
                        menu_row("ctx-add-pl-toggle", "icons/plus.svg", "Add to Playlist", false)
                            .child(
                                svg()
                                    .path(if show_pls {
                                        "icons/chevron-down.svg"
                                    } else {
                                        "icons/chevron-right.svg"
                                    })
                                    .size(px(12.0))
                                    .text_color(color(TEXT_MUTED)),
                            )
                            .on_click(cx.listener(|this, _ev, _win, cx| {
                                if let Some(m) = &mut this.context_menu {
                                    m.show_playlists = !m.show_playlists;
                                }
                                cx.notify();
                            })),
                    )
                    .when(show_pls, |d| {
                        d.child(
                            div()
                                .mx(px(6.0))
                                .my(px(2.0))
                                .p(px(4.0))
                                .max_h(px(150.0))
                                .id("ctx-pl-list")
                                .overflow_y_scroll()
                                .rounded(px(10.0))
                                .bg(color(BG_SUBTLE))
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(if self.playlists.is_empty() {
                                    div()
                                        .px(px(8.0))
                                        .py(px(6.0))
                                        .text_size(px(12.0))
                                        .text_color(color(TEXT_MUTED))
                                        .child("No playlists yet")
                                        .into_any_element()
                                } else {
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(1.0))
                                        .children(self.playlists.iter().enumerate().map(
                                            |(pi, pl)| {
                                                let pid = pl.id.clone();
                                                let pname = pl.name.clone();
                                                let t_add = t_pl.clone();
                                                div()
                                                    .id(ElementId::Name(
                                                        format!("ctx-pl-pick-{pi}").into(),
                                                    ))
                                                    .h(px(30.0))
                                                    .px(px(8.0))
                                                    .rounded(px(7.0))
                                                    .hover(|s| s.bg(color(BG_WHITE)))
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_click(cx.listener(
                                                        move |this, _ev, _win, cx| {
                                                            this.close_context_menu(cx);
                                                            this.add_track_to_specific_playlist(
                                                                pid.clone(),
                                                                pname.clone(),
                                                                t_add.clone(),
                                                                cx,
                                                            );
                                                        },
                                                    ))
                                                    .child(
                                                        div()
                                                            .w_full()
                                                            .whitespace_nowrap()
                                                            .overflow_hidden()
                                                            .text_ellipsis()
                                                            .text_size(px(12.5))
                                                            .font_weight(gpui::FontWeight::MEDIUM)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child(pl.name.clone()),
                                                    )
                                            },
                                        ))
                                        .into_any_element()
                                }),
                        )
                    })
                    // Copy Track Info
                    .child(
                        menu_row("ctx-share", "icons/share.svg", "Copy Song Info", false)
                            .on_click(cx.listener(move |this, _ev, _win, cx| {
                                let label =
                                    format!("{} — {}", t_copy.title, t_copy.artist_line());
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(label));
                                this.close_context_menu(cx);
                                this.show_toast("Copied track info to clipboard", false, cx);
                            })),
                    )
                    // Remove from active playlist if applicable
                    .when_some(rem_id, |d, item_id| {
                        d.child(div().h(px(1.0)).mx(px(8.0)).my(px(2.0)).bg(color(BORDER_SUBTLE)))
                            .child(
                                menu_row(
                                    "ctx-rem-pl",
                                    "icons/trash.svg",
                                    "Remove from Playlist",
                                    true,
                                )
                                .on_click(cx.listener(
                                    move |this, _ev, _win, cx| {
                                        this.close_context_menu(cx);
                                        this.remove_item_from_active_playlist(item_id.clone(), cx);
                                    },
                                )),
                            )
                    })
                    .with_animation(
                        ElementId::Name(format!("ctx-pop-{rev}").into()),
                        Animation::new(Duration::from_millis(140)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease).mt(px((1.0 - ease) * -6.0))
                        },
                    ),
            )
    }

    // ─── Floating Studio Player Dock (Sleek, Refined, Tactile) ──────────────────

    fn render_player_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let track = self.current_track.clone();
        let dur_ms = track.as_ref().map(|t| t.duration_ms.max(1)).unwrap_or(1);
        let progress = (self.position_ms as f32 / dur_ms as f32).clamp(0.0, 1.0);
        let vol_ratio = if self.muted { 0.0 } else { self.volume };
        let is_liked = track
            .as_ref()
            .map(|t| self.liked_ids.contains(&t.id))
            .unwrap_or(false);
        let seek_active = self.seek_hover || self.seeking;
        let vol_active = self.vol_hover || self.dragging_volume;
        let queue_open = self.queue_open;

        div()
            .w_full()
            .flex_shrink_0()
            .bg(color(BG_WHITE))
            .px(px(14.0))
            .pt(px(4.0))
            .pb(px(12.0))
            .child(
                div()
                    .h(px(72.0))
                    .w_full()
                    .px(px(16.0))
                    .rounded(px(18.0))
                    .bg(color(0xF7F7FA))
                    .border_1()
                    .border_color(color(0xEAEAF0))
                    .shadow(vec![
                        make_shadow(0x111114, 0.05, 4.0, 16.0),
                        make_inset_shadow(0xFFFFFF, 0.85, 1.0, 0.0),
                    ])
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap(px(16.0))
                    // Left: Cover + Compact Meta + Tucked Heart (never awkwardly floating far away!)
                    .child(
                        div()
                            .w(px(280.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(px(12.0))
                            .child(
                                div()
                                    .id("player-cover-btn")
                                    .rounded(px(11.0))
                                    .cursor_pointer()
                                    .shadow(vec![make_shadow(0x111114, 0.12, 2.0, 8.0)])
                                    .hover(|s| s.opacity(0.92))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.current_track.is_some() {
                                            this.set_lyrics_open(true, cx);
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
                                    .max_w(px(174.0))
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
                                    .child(if let Some(t) = &track {
                                        self.render_artist_links(
                                            "player-bar".into(),
                                            &t.artists,
                                            12.0,
                                            color(TEXT_MUTED),
                                            color(BRAND_PRIMARY),
                                            cx,
                                        )
                                    } else {
                                        div()
                                            .w_full()
                                            .whitespace_nowrap()
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .text_size(px(12.0))
                                            .text_color(color(TEXT_MUTED))
                                            .child("Choose a track")
                                            .into_any_element()
                                    }),
                            )
                            .when_some(track.clone(), |d, t_like| {
                                d.child(
                                    div()
                                        .id("player-like")
                                        .size(px(30.0))
                                        .flex_shrink_0()
                                        .rounded_full()
                                        .hover(|s| s.bg(color(0xEAEAF2)))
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
                    // Center: Sleek Circular Transport Controls + Whisper-Thin Seek Bar
                    .child(
                        div()
                            .flex_1()
                            .max_w(px(620.0))
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(14.0))
                                    .child(
                                        div()
                                            .id("player-shuffle")
                                            .size(px(28.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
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
                                                    .size(px(14.5))
                                                    .text_color(if self.shuffle {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_MUTED)
                                                    }),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .id("player-prev")
                                            .size(px(30.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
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
                                    // Refined Circular Loom Peach Play/Pause Orb
                                    .child(
                                        div()
                                            .id("player-play-pause")
                                            .size(px(36.0))
                                            .rounded_full()
                                            .bg(linear_gradient(
                                                180.0,
                                                linear_color_stop(color(0xF5936B), 0.0),
                                                linear_color_stop(color(BRAND_PRIMARY), 1.0),
                                            ))
                                            .shadow(vec![
                                                make_inset_shadow(0xFFFFFF, 0.32, 1.0, 2.0),
                                                make_shadow(BRAND_PRIMARY, 0.30, 3.0, 10.0),
                                            ])
                                            .hover(|s| {
                                                s.bg(linear_gradient(
                                                    180.0,
                                                    linear_color_stop(color(0xF79F7A), 0.0),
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
                                                    .text_size(px(11.0))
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
                                                    .size(px(14.5))
                                                    .text_color(color(TEXT_ON_BRAND))
                                                    .into_any_element()
                                            }),
                                    )
                                    .child(
                                        div()
                                            .id("player-next")
                                            .size(px(30.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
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
                                            .size(px(28.0))
                                            .rounded_full()
                                            .hover(|s| s.bg(color(0xEAEAF2)))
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
                                                    .size(px(14.5))
                                                    .text_color(if self.repeat {
                                                        color(BRAND_PRIMARY)
                                                    } else {
                                                        color(TEXT_MUTED)
                                                    }),
                                            ),
                                    ),
                            )
                            // Sleek Whisper-Thin Seek Track (Thumb appears cleanly on hover/drag!)
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(
                                        div()
                                            .w(px(36.0))
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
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
                                                    .h(px(16.0))
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .cursor_pointer()
                                                    .on_hover(cx.listener(
                                                        |this, hovered, _win, cx| {
                                                            if this.seek_hover != *hovered {
                                                                this.seek_hover = *hovered;
                                                                cx.notify();
                                                            }
                                                        },
                                                    ))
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
                                                            .h(px(if seek_active {
                                                                5.0
                                                            } else {
                                                                3.5
                                                            }))
                                                            .w_full()
                                                            .rounded_full()
                                                            .bg(color(0xE2E2EA))
                                                            .child(
                                                                div()
                                                                    .h_full()
                                                                    .w(gpui::relative(progress))
                                                                    .rounded_full()
                                                                    .bg(color(BRAND_PRIMARY)),
                                                            )
                                                            .when(seek_active, |d| {
                                                                d.child(
                                                                    div()
                                                                        .absolute()
                                                                        .top(px(-3.0))
                                                                        .left(gpui::relative(
                                                                            progress,
                                                                        ))
                                                                        .ml(px(-5.5))
                                                                        .size(px(11.0))
                                                                        .rounded_full()
                                                                        .bg(color(BRAND_PRIMARY))
                                                                        .shadow(vec![make_shadow(
                                                                            BRAND_PRIMARY,
                                                                            0.35,
                                                                            1.0,
                                                                            5.0,
                                                                        )]),
                                                                )
                                                            }),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .w(px(36.0))
                                            .flex()
                                            .justify_end()
                                            .text_size(px(11.0))
                                            .font_weight(gpui::FontWeight::MEDIUM)
                                            .text_color(color(TEXT_MUTED))
                                            .child(
                                                if track
                                                    .as_ref()
                                                    .map(|t| t.duration_ms > 0)
                                                    .unwrap_or(false)
                                                {
                                                    api::format_ms(dur_ms)
                                                } else {
                                                    "—".to_string()
                                                },
                                            ),
                                    ),
                            ),
                    )
                    // Right: Clean Icon-Only Studio Toolbar (Lyrics • Queue • Volume • Expand)
                    .child(
                        div()
                            .w(px(280.0))
                            .flex_shrink_0()
                            .flex()
                            .flex_row()
                            .items_center()
                            .justify_end()
                            .gap(px(4.0))
                            // Windows-Tray Style Up-Arrow next to Lyrics Mic (Audio FX & Future Studio Tools!)
                            .child({
                                let fx_on = self.has_active_fx();
                                let open = self.tray_open;
                                div()
                                    .id("player-tray-toggle")
                                    .relative()
                                    .size(px(30.0))
                                    .rounded(px(9.0))
                                    .bg(if open {
                                        color(BRAND_TINT)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .hover(|s| {
                                        s.bg(if open {
                                            color(BRAND_TINT)
                                        } else {
                                            color(0xEAEAF2)
                                        })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_tray(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path(if open {
                                                "icons/chevron-down.svg"
                                            } else {
                                                "icons/chevron-up.svg"
                                            })
                                            .size(px(14.0))
                                            .text_color(if open || fx_on {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            }),
                                    )
                                    .when(fx_on, |d| {
                                        d.child(
                                            div()
                                                .absolute()
                                                .top(px(4.0))
                                                .right(px(4.0))
                                                .size(px(6.0))
                                                .rounded_full()
                                                .bg(color(BRAND_PRIMARY)),
                                        )
                                    })
                            })
                            .child(
                                div()
                                    .id("player-lyrics-toggle")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.current_track.is_some() {
                                            this.set_lyrics_open(true, cx);
                                        }
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/lyrics.svg")
                                            .size(px(16.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-queue-toggle")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .bg(if queue_open {
                                        color(BRAND_TINT)
                                    } else {
                                        color_alpha(0x00000000)
                                    })
                                    .hover(|s| {
                                        s.bg(if queue_open {
                                            color(BRAND_TINT)
                                        } else {
                                            color(0xEAEAF2)
                                        })
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.toggle_queue(cx);
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/queue.svg")
                                            .size(px(16.5))
                                            .text_color(if queue_open {
                                                color(BRAND_PRIMARY)
                                            } else {
                                                color(TEXT_SECONDARY)
                                            }),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-mute-btn")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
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
                                            .size(px(16.0))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            )
                            .child(
                                div()
                                    .w(px(92.0))
                                    .mr(px(4.0))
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
                                            .h(px(16.0))
                                            .w_full()
                                            .flex()
                                            .items_center()
                                            .cursor_pointer()
                                            .on_hover(cx.listener(|this, hovered, _win, cx| {
                                                if this.vol_hover != *hovered {
                                                    this.vol_hover = *hovered;
                                                    cx.notify();
                                                }
                                            }))
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(
                                                    |this, ev: &MouseDownEvent, _win, cx| {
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
                                                    .h(px(if vol_active { 5.0 } else { 3.5 }))
                                                    .w_full()
                                                    .rounded_full()
                                                    .bg(color(0xE2E2EA))
                                                    .child(
                                                        div()
                                                            .h_full()
                                                            .w(gpui::relative(vol_ratio))
                                                            .rounded_full()
                                                            .bg(color(BRAND_PRIMARY)),
                                                    )
                                                    .when(vol_active, |d| {
                                                        d.child(
                                                            div()
                                                                .absolute()
                                                                .top(px(-3.0))
                                                                .left(gpui::relative(vol_ratio))
                                                                .ml(px(-5.0))
                                                                .size(px(10.5))
                                                                .rounded_full()
                                                                .bg(color(BRAND_PRIMARY))
                                                                .shadow(vec![make_shadow(
                                                                    BRAND_PRIMARY,
                                                                    0.32,
                                                                    1.0,
                                                                    4.0,
                                                                )]),
                                                        )
                                                    }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .id("player-expand-btn")
                                    .size(px(32.0))
                                    .rounded(px(9.0))
                                    .hover(|s| s.bg(color(0xEAEAF2)))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        if this.current_track.is_some() {
                                            this.set_lyrics_open(true, cx);
                                        }
                                    }))
                                    .child(
                                        svg()
                                            .path("icons/expand.svg")
                                            .size(px(15.5))
                                            .text_color(color(TEXT_SECONDARY)),
                                    ),
                            ),
                    ),
            )
    }
    // ─── Windows-Style Floating Studio Tools Tray (Speed, Pitch, Reverb & Future Tools) ──

    fn render_tools_tray_popover(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let rev = self.tray_anim_rev;
        let view_rev = self.tray_view_rev;
        let has_fx = self.has_active_speed_fx();
        let eq_on = self.eq_enabled;
        let eq_non_flat = self.eq_bands.iter().any(|b| b.abs() > 0.05);
        let tray_w = match self.tray_view {
            TrayView::Menu => 284.0,
            TrayView::AudioFx => 356.0,
            TrayView::Equalizer => 436.0,
            TrayView::VisualLyrics => 376.0,
        };

        let speed_ratio = ((self.fx_speed - 0.50) / 1.00).clamp(0.0, 1.0);
        let pitch_ratio = ((self.fx_pitch_st + 12.0) / 24.0).clamp(0.0, 1.0);
        let presets: [f32; 6] = [0.8, 0.9, 1.0, 1.15, 1.25, 1.35];
        let matched_preset = presets
            .iter()
            .position(|&p| (self.fx_speed - p).abs() < 0.015);

        let render_spring_switch = |id: &'static str, knob_id: &'static str, on: bool| {
            div()
                .id(id)
                .w(px(42.0))
                .h(px(24.0))
                .p(px(2.0))
                .rounded_full()
                .bg(if on {
                    color(BRAND_PRIMARY)
                } else {
                    color(0xD2D4E0)
                })
                .flex()
                .items_center()
                .cursor_pointer()
                .child(
                    div()
                        .size(px(20.0))
                        .rounded_full()
                        .bg(color(BG_WHITE))
                        .shadow(vec![make_shadow(0x111114, 0.18, 1.0, 4.0)])
                        .with_spring(
                            knob_id,
                            SpringAnimation::new(SpringConfig::new(460.0, 28.0, 1.0)).to(if on {
                                18.0
                            } else {
                                0.0
                            }),
                            |el, x| el.ml(px(x)),
                        ),
                )
        };

        let fx_summary = if !has_fx {
            "Off".to_string()
        } else {
            let mut parts: Vec<String> = Vec::new();
            if (self.fx_speed - 1.0).abs() > 0.005 {
                parts.push(format!("{:.2}×", self.fx_speed));
            }
            if !self.fx_link_speed_pitch && self.fx_pitch_st.abs() > 0.05 {
                parts.push(format!("{:+.1}st", self.fx_pitch_st));
            }
            if self.fx_reverb {
                parts.push("Reverb".to_string());
            }
            parts.join(" • ")
        };

        let speed_label = format!("{:.2}×", self.fx_speed);
        let pitch_label = if self.fx_pitch_st > 0.05 {
            format!("+{:.1} st", self.fx_pitch_st)
        } else if self.fx_pitch_st < -0.05 {
            format!("{:.1} st", self.fx_pitch_st)
        } else {
            "0.0 st".to_string()
        };

        let vibes: [(&str, f32, bool); 4] = [
            ("Normal", 1.0, false),
            ("Slowed", 0.82, true),
            ("Nightcore", 1.25, false),
            ("Chopped", 0.74, true),
        ];

        div()
            .id("tools-tray-backdrop")
            .absolute()
            .inset_0()
            .on_mouse_down(MouseButton::Left, |_, _, cx| {
                cx.stop_propagation();
            })
            .on_click(cx.listener(|this, _ev, _win, cx| {
                cx.stop_propagation();
                this.tray_open = false;
                cx.notify();
            }))
            .child(
                div()
                    .id("tools-tray-card")
                    .absolute()
                    .bottom(px(94.0))
                    .right(px(24.0))
                    .w(px(tray_w))
                    .p(px(14.0))
                    .rounded(px(22.0))
                    // Distinct cool studio-alabaster shell + crisp border + deep elevation shadow
                    // so it pops unmistakably off the pure-white app canvas!
                    .bg(color(0xF1F2F7))
                    .border_1()
                    .border_color(color(0xD4D6E2))
                    .shadow(vec![
                        make_shadow(0x111114, 0.22, 16.0, 42.0),
                        make_shadow(0x111114, 0.08, 3.0, 10.0),
                    ])
                    .flex()
                    .flex_col()
                    .gap(px(12.0))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .on_click(|_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(match self.tray_view {
                                TrayView::Menu => {
                                    // ── View 1: Compact, Extensible Windows-Style Studio Tools Menu ──
                                    let eq_badge = if eq_on {
                                        self.eq_preset_name.to_string()
                                    } else {
                                        "Off".to_string()
                                    };
                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(8.0))
                                        .child(
                                            div()
                                                .px(px(4.0))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .text_size(px(14.0))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Studio Tools"),
                                                ),
                                        )
                                        // Compact Tile 1: Audio FX (Speed, Pitch & Reverb)
                                        .child(
                                            div()
                                                .id("tray-menu-audio-fx")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if has_fx {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::AudioFx, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if has_fx {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/sparkles.svg")
                                                                .size(px(15.0))
                                                                .text_color(if has_fx {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Audio FX"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if has_fx {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if has_fx {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(fx_summary),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                ),
                                        )
                                        // Compact Tile 2: 10-Band Studio Equalizer
                                        .child(
                                            div()
                                                .id("tray-menu-equalizer")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if eq_on {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::Equalizer, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if eq_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/sliders.svg")
                                                                .size(px(15.0))
                                                                .text_color(if eq_on {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Equalizer"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if eq_on {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if eq_on {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(eq_badge),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                ),
                                        )
                                        // Compact Tile 3: Visual Lyrics Studio (Syllable-Synced Kinetic Modes)
                                        .child({
                                            let vis_on = self.visual_open;
                                            let vis_badge = if vis_on {
                                                self.visual_lyrics_mode.label().to_string()
                                            } else {
                                                "2 Modes".to_string()
                                            };
                                            div()
                                                .id("tray-menu-visual-lyrics")
                                                .w_full()
                                                .h(px(46.0))
                                                .px(px(10.0))
                                                .rounded(px(13.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(if vis_on {
                                                    color(BRAND_PEACH)
                                                } else {
                                                    color(0xE2E4EE)
                                                })
                                                .shadow(vec![make_shadow(0x111114, 0.04, 1.5, 5.0)])
                                                .hover(|s| {
                                                    s.bg(color(0xFDFDFD))
                                                        .border_color(color(BRAND_PRIMARY))
                                                })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .gap(px(10.0))
                                                .cursor_pointer()
                                                .on_click(cx.listener(|this, _ev, _win, cx| {
                                                    this.set_tray_view(TrayView::VisualLyrics, cx);
                                                }))
                                                .child(
                                                    div()
                                                        .size(px(30.0))
                                                        .flex_shrink_0()
                                                        .rounded(px(9.0))
                                                        .bg(if vis_on {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BRAND_TINT)
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .child(
                                                            svg()
                                                                .path("icons/lyrics.svg")
                                                                .size(px(15.0))
                                                                .text_color(if vis_on {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(BRAND_PRIMARY)
                                                                }),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex_1()
                                                        .min_w_0()
                                                        .text_size(px(13.0))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("Visual Lyrics"),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(5.0))
                                                        .child(
                                                            div()
                                                                .px(px(7.0))
                                                                .py(px(2.0))
                                                                .rounded_full()
                                                                .bg(if vis_on {
                                                                    color(BRAND_TINT)
                                                                } else {
                                                                    color(BG_SUBTLE)
                                                                })
                                                                .text_size(px(10.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if vis_on {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .child(vis_badge),
                                                        )
                                                        .child(
                                                            svg()
                                                                .path("icons/chevron-right.svg")
                                                                .size(px(12.0))
                                                                .text_color(color(TEXT_MUTED)),
                                                        ),
                                                )
                                        })
                                        .into_any_element()
                                }
                                TrayView::AudioFx => {
                                // ── View 2: Original Loom Audio FX Studio (Fully Spring-Animated!) ──
                                div()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(11.0))
                                    // Header with Back to Studio Tools Menu + Reset
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(2.0))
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
                                                        div()
                                                            .id("tray-back-to-menu")
                                                            .size(px(28.0))
                                                            .rounded(px(9.0))
                                                            .bg(color(BG_WHITE))
                                                            .border_1()
                                                            .border_color(color(0xE0E2EC))
                                                            .hover(|s| s.bg(color(BG_SUBTLE)))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.set_tray_view(
                                                                        TrayView::Menu,
                                                                        cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                svg()
                                                                    .path("icons/chevron-left.svg")
                                                                    .size(px(13.0))
                                                                    .text_color(color(TEXT_PRIMARY)),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .font_family(FONT_DISPLAY)
                                                            .text_size(px(15.0))
                                                            .font_weight(gpui::FontWeight::BOLD)
                                                            .text_color(color(TEXT_PRIMARY))
                                                            .child("Audio FX"),
                                                    ),
                                            )
                                            .when(has_fx, |d| {
                                                d.child(
                                                    div()
                                                        .id("tray-fx-reset")
                                                        .px(px(10.0))
                                                        .py(px(4.0))
                                                        .rounded(px(8.0))
                                                        .bg(color(BRAND_TINT))
                                                        .border_1()
                                                        .border_color(color(BRAND_PEACH))
                                                        .hover(|s| s.bg(color(0xFDE0D2)))
                                                        .text_size(px(11.5))
                                                        .font_weight(gpui::FontWeight::SEMIBOLD)
                                                        .text_color(color(BRAND_PRIMARY))
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.reset_fx(cx);
                                                            },
                                                        ))
                                                        .child("Reset"),
                                                )
                                            }),
                                    )
                                    // 1. One-Click Musical Vibe Chips (Original Loom Concept)
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_row()
                                            .gap(px(6.0))
                                            .children(vibes.into_iter().enumerate().map(
                                                |(i, (name, spd, rev_on))| {
                                                    let active = (self.fx_speed - spd).abs() < 0.02
                                                        && self.fx_reverb == rev_on
                                                        && self.fx_link_speed_pitch;
                                                    div()
                                                        .id(ElementId::Name(
                                                            format!("fx-vibe-{i}").into(),
                                                        ))
                                                        .flex_1()
                                                        .h(px(30.0))
                                                        .rounded(px(10.0))
                                                        .bg(if active {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(BG_WHITE)
                                                        })
                                                        .border_1()
                                                        .border_color(if active {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(0xE2E4EE)
                                                        })
                                                        .hover(move |s| {
                                                            if active {
                                                                s
                                                            } else {
                                                                s.border_color(color(BRAND_PEACH))
                                                                    .bg(color(BRAND_TINT))
                                                            }
                                                        })
                                                        .flex()
                                                        .items_center()
                                                        .justify_center()
                                                        .cursor_pointer()
                                                        .on_click(cx.listener(
                                                            move |this, _ev, _win, cx| {
                                                                this.apply_fx_vibe(spd, rev_on, cx);
                                                            },
                                                        ))
                                                        .child(
                                                            div()
                                                                .text_size(px(11.5))
                                                                .font_weight(
                                                                    gpui::FontWeight::SEMIBOLD,
                                                                )
                                                                .text_color(if active {
                                                                    color(TEXT_ON_BRAND)
                                                                } else {
                                                                    color(TEXT_PRIMARY)
                                                                })
                                                                .child(name),
                                                        )
                                                },
                                            )),
                                    )
                                    // 2. Tempo Studio Card (Spring-Animated Slider + Quick Multipliers)
                                    .child(
                                        div()
                                            .w_full()
                                            .p(px(13.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_baseline()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("TEMPO"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-readout")
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(18.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .hover(|s| {
                                                                        s.text_color(color(
                                                                            BRAND_PRIMARY,
                                                                        ))
                                                                    })
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                1.0, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child(speed_label),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                this.fx_speed
                                                                                    - 0.05,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("−"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-speed-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_speed(
                                                                                this.fx_speed
                                                                                    + 0.05,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Animated Continuous Tempo Slider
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
                                                                    this.fx_speed_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("fx-speed-ruler")
                                                            .w_full()
                                                            .h(px(22.0))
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
                                                                        cx.stop_propagation();
                                                                        this.dragging_speed = true;
                                                                        this.speed_from_mouse_x(
                                                                            ev.position.x,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .relative()
                                                                    .w_full()
                                                                    .h(px(6.0))
                                                                    .rounded_full()
                                                                    .bg(color(0xEAEBF2))
                                                                    // Center 1.0x notch
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-2.0))
                                                                            .left(gpui::relative(
                                                                                0.5,
                                                                            ))
                                                                            .ml(px(-1.0))
                                                                            .w(px(2.0))
                                                                            .h(px(10.0))
                                                                            .rounded_full()
                                                                            .bg(color(0xC6C8D6)),
                                                                    )
                                                                    // Spring-animated peach fill
                                                                    .child(
                                                                        div()
                                                                            .h_full()
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .with_spring(
                                                                                "fx-speed-fill",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(speed_ratio),
                                                                                |el, r| {
                                                                                    el.w(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    )
                                                                    // Spring-animated glowing thumb
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-5.0))
                                                                            .ml(px(-8.0))
                                                                            .size(px(16.0))
                                                                            .rounded_full()
                                                                            .bg(color(BG_WHITE))
                                                                            .border_2()
                                                                            .border_color(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .shadow(vec![
                                                                                make_shadow(
                                                                                    BRAND_PRIMARY,
                                                                                    0.32,
                                                                                    2.0,
                                                                                    8.0,
                                                                                ),
                                                                            ])
                                                                            .with_spring(
                                                                                "fx-speed-thumb",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(speed_ratio),
                                                                                |el, r| {
                                                                                    el.left(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    ),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Sliding Preset Multiplier Strip
                                            .child(
                                                div()
                                                    .relative()
                                                    .w_full()
                                                    .h(px(30.0))
                                                    .p(px(2.0))
                                                    .rounded(px(9.0))
                                                    .bg(color(0xF1F2F7))
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .when_some(matched_preset, |d, p_idx| {
                                                        let step_w = 49.0f32;
                                                        d.child(
                                                            div()
                                                                .absolute()
                                                                .top(px(2.0))
                                                                .left(px(2.0))
                                                                .w(px(step_w))
                                                                .h(px(26.0))
                                                                .rounded(px(7.0))
                                                                .bg(color(BG_WHITE))
                                                                .shadow(vec![make_shadow(
                                                                    0x111114, 0.08, 1.0, 4.0,
                                                                )])
                                                                .with_spring(
                                                                    "fx-preset-pill",
                                                                    SpringAnimation::new(
                                                                        SpringConfig::new(
                                                                            420.0, 30.0, 1.0,
                                                                        ),
                                                                    )
                                                                    .to((p_idx as f32) * step_w),
                                                                    |el, x| el.left(px(2.0 + x)),
                                                                ),
                                                        )
                                                    })
                                                    .children(presets.into_iter().enumerate().map(
                                                        |(i, val)| {
                                                            let active =
                                                                matched_preset == Some(i);
                                                            let lbl = if (val * 100.0).round()
                                                                as i32
                                                                % 10
                                                                == 0
                                                            {
                                                                format!("{val:.1}×")
                                                            } else {
                                                                format!("{val:.2}×")
                                                            };
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("fx-preset-{i}").into(),
                                                                ))
                                                                .relative()
                                                                .flex_1()
                                                                .h_full()
                                                                .rounded(px(7.0))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.set_fx_speed(val, cx);
                                                                    },
                                                                ))
                                                                .child(
                                                                    div()
                                                                        .text_size(px(11.0))
                                                                        .font_weight(if active {
                                                                            gpui::FontWeight::BOLD
                                                                        } else {
                                                                            gpui::FontWeight::MEDIUM
                                                                        })
                                                                        .text_color(if active {
                                                                            color(BRAND_PRIMARY)
                                                                        } else {
                                                                            color(TEXT_SECONDARY)
                                                                        })
                                                                        .child(lbl),
                                                                )
                                                        },
                                                    )),
                                            ),
                                    )
                                    // 3. Pitch Studio Card (Spring-Animated Bipolar Slider)
                                    .child(
                                        div()
                                            .w_full()
                                            .p(px(13.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(8.0))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_baseline()
                                                            .gap(px(8.0))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("PITCH"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-readout")
                                                                    .font_family(FONT_DISPLAY)
                                                                    .text_size(px(17.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .hover(|s| {
                                                                        s.text_color(color(
                                                                            BRAND_PRIMARY,
                                                                        ))
                                                                    })
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                0.0, cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child(pitch_label),
                                                            ),
                                                    )
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .flex_row()
                                                            .items_center()
                                                            .gap(px(4.0))
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-minus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                this.fx_pitch_st
                                                                                    - 0.5,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("−"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .id("fx-pitch-plus")
                                                                    .w(px(28.0))
                                                                    .h(px(26.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BG_SUBTLE))
                                                                    .hover(|s| s.bg(color(BG_HOVER)))
                                                                    .flex()
                                                                    .items_center()
                                                                    .justify_center()
                                                                    .text_size(px(14.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::BOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.set_fx_pitch(
                                                                                this.fx_pitch_st
                                                                                    + 0.5,
                                                                                cx,
                                                                            );
                                                                        },
                                                                    ))
                                                                    .child("+"),
                                                            ),
                                                    ),
                                            )
                                            // Spring-Animated Bipolar Center-Origin Pitch Slider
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
                                                                    this.fx_pitch_bounds = Some(b);
                                                                });
                                                            }
                                                        }
                                                    })
                                                    .child(
                                                        div()
                                                            .id("fx-pitch-ruler")
                                                            .w_full()
                                                            .h(px(22.0))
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
                                                                        cx.stop_propagation();
                                                                        this.dragging_pitch = true;
                                                                        this.pitch_from_mouse_x(
                                                                            ev.position.x,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .relative()
                                                                    .w_full()
                                                                    .h(px(6.0))
                                                                    .rounded_full()
                                                                    .bg(color(0xEAEBF2))
                                                                    // Center 0.0 st notch
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-2.0))
                                                                            .left(gpui::relative(
                                                                                0.5,
                                                                            ))
                                                                            .ml(px(-1.0))
                                                                            .w(px(2.0))
                                                                            .h(px(10.0))
                                                                            .rounded_full()
                                                                            .bg(color(0xC6C8D6)),
                                                                    )
                                                                    // Spring-animated bipolar fill from 0.5 center
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top_0()
                                                                            .h_full()
                                                                            .rounded_full()
                                                                            .bg(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .with_spring(
                                                                                "fx-pitch-fill",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(pitch_ratio),
                                                                                |el, r| {
                                                                                    let rc = r.clamp(0.0, 1.0);
                                                                                    let start = rc.min(0.5);
                                                                                    let span = (rc - 0.5).abs();
                                                                                    el.left(gpui::relative(start))
                                                                                        .w(gpui::relative(span))
                                                                                },
                                                                            ),
                                                                    )
                                                                    // Spring-animated thumb
                                                                    .child(
                                                                        div()
                                                                            .absolute()
                                                                            .top(px(-5.0))
                                                                            .ml(px(-8.0))
                                                                            .size(px(16.0))
                                                                            .rounded_full()
                                                                            .bg(color(BG_WHITE))
                                                                            .border_2()
                                                                            .border_color(color(
                                                                                BRAND_PRIMARY,
                                                                            ))
                                                                            .shadow(vec![
                                                                                make_shadow(
                                                                                    BRAND_PRIMARY,
                                                                                    0.32,
                                                                                    2.0,
                                                                                    8.0,
                                                                                ),
                                                                            ])
                                                                            .with_spring(
                                                                                "fx-pitch-thumb",
                                                                                SpringAnimation::new(
                                                                                    SpringConfig::new(
                                                                                        380.0,
                                                                                        28.0,
                                                                                        1.0,
                                                                                    ),
                                                                                )
                                                                                .to(pitch_ratio),
                                                                                |el, r| {
                                                                                    el.left(gpui::relative(
                                                                                        r.clamp(0.0, 1.0),
                                                                                    ))
                                                                                },
                                                                            ),
                                                                    ),
                                                            ),
                                                    ),
                                            ),
                                    )
                                    // 4. Spring-Animated Switches Card
                                    .child(
                                        div()
                                            .w_full()
                                            .px(px(13.0))
                                            .py(px(10.0))
                                            .rounded(px(16.0))
                                            .bg(color(BG_WHITE))
                                            .border_1()
                                            .border_color(color(0xE2E4EE))
                                            .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                            .flex()
                                            .flex_col()
                                            .gap(px(10.0))
                                            // Switch 1: Vinyl Link
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Vinyl Link"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child("Lock pitch to speed"),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-link-toggle",
                                                            "fx-link-knob",
                                                            self.fx_link_speed_pitch,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.toggle_fx_link(cx);
                                                            },
                                                        )),
                                                    ),
                                            )
                                            .child(
                                                div().h(px(1.0)).w_full().bg(color(0xEFEFF5)),
                                            )
                                            // Switch 2: Stereo Reverb
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .gap(px(5.0))
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(12.5))
                                                                            .font_weight(
                                                                                gpui::FontWeight::SEMIBOLD,
                                                                            )
                                                                            .text_color(color(
                                                                                TEXT_PRIMARY,
                                                                            ))
                                                                            .child("Stereo Reverb"),
                                                                    )
                                                                    .child(
                                                                        svg()
                                                                            .path(
                                                                                "icons/sparkles.svg",
                                                                            )
                                                                            .size(px(12.0))
                                                                            .text_color(
                                                                                if self.fx_reverb {
                                                                                    color(
                                                                                        BRAND_PRIMARY,
                                                                                    )
                                                                                } else {
                                                                                    color(TEXT_MUTED)
                                                                                },
                                                                            ),
                                                                    ),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(
                                                                        "Atmospheric room space",
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-reverb-toggle",
                                                            "fx-reverb-knob",
                                                            self.fx_reverb,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.fx_reverb = !this.fx_reverb;
                                                                this.sync_audio_fx();
                                                                cx.notify();
                                                            },
                                                        )),
                                                    ),
                                            )
                                            .child(
                                                div().h(px(1.0)).w_full().bg(color(0xEFEFF5)),
                                            )
                                            // Switch 3: Persist across tracks
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(10.0))
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .flex()
                                                            .flex_col()
                                                            .child(
                                                                div()
                                                                    .text_size(px(12.5))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(TEXT_PRIMARY))
                                                                    .child("Keep Across Tracks"),
                                                            )
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .text_color(color(TEXT_MUTED))
                                                                    .child(
                                                                        "Persist FX on next song",
                                                                    ),
                                                            ),
                                                    )
                                                    .child(
                                                        render_spring_switch(
                                                            "fx-keep-toggle",
                                                            "fx-keep-knob",
                                                            self.fx_keep_across_tracks,
                                                        )
                                                        .on_click(cx.listener(
                                                            |this, _ev, _win, cx| {
                                                                this.fx_keep_across_tracks =
                                                                    !this.fx_keep_across_tracks;
                                                                cx.notify();
                                                            },
                                                        )),
                                                    ),
                                            ),
                                    )
                                    .into_any_element()
                                }
                                TrayView::Equalizer => {
                                    // ── View 3: Original 10-Band Loom Studio Equalizer ──
                                    let band_labels: [&str; 10] = [
                                        "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k",
                                        "16k",
                                    ];
                                    let eq_cats: [(EqCategory, &str); 3] = [
                                        (EqCategory::Enhance, "Enhance"),
                                        (EqCategory::Genres, "Genres"),
                                        (EqCategory::Devices, "Devices"),
                                    ];
                                    let cat_idx = self.eq_category.index();

                                    let presets_list: &[(&'static str, [f32; 10])] =
                                        match self.eq_category {
                                            EqCategory::Enhance => &[
                                                ("Flat", [0.0; 10]),
                                                (
                                                    "Bass Boost",
                                                    [5.5, 5.0, 3.5, 1.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.0],
                                                ),
                                                (
                                                    "Sub-Bass",
                                                    [7.5, 5.5, 2.0, 0.0, -0.5, 0.0, 0.0, 0.5, 0.5, 0.0],
                                                ),
                                                (
                                                    "Mid-Bass",
                                                    [1.5, 4.0, 6.0, 4.0, 1.0, 0.0, 0.0, 0.5, 0.5, 0.0],
                                                ),
                                                (
                                                    "Vocals",
                                                    [-1.5, -1.0, 0.0, 1.5, 3.5, 4.5, 4.0, 2.5, 1.0, 0.5],
                                                ),
                                                (
                                                    "Treble",
                                                    [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.5, 4.5, 5.5, 6.0],
                                                ),
                                                (
                                                    "Loudness",
                                                    [5.0, 4.0, 2.0, 0.0, -1.5, -1.0, 0.5, 2.5, 4.5, 5.0],
                                                ),
                                            ],
                                            EqCategory::Genres => &[
                                                (
                                                    "Hip-Hop",
                                                    [5.5, 4.5, 2.5, 1.0, -1.0, 0.0, 1.5, 2.5, 3.0, 2.0],
                                                ),
                                                (
                                                    "Electronic",
                                                    [6.0, 5.0, 2.0, 0.0, -1.5, 0.5, 1.5, 3.5, 4.5, 4.0],
                                                ),
                                                (
                                                    "Pop",
                                                    [1.5, 2.5, 2.0, 0.5, 0.0, 1.0, 2.0, 2.5, 2.0, 1.5],
                                                ),
                                                (
                                                    "Rock",
                                                    [4.0, 3.0, 1.5, -0.5, -1.5, 0.5, 2.5, 3.5, 3.5, 2.5],
                                                ),
                                                (
                                                    "R&B",
                                                    [4.5, 4.0, 2.5, 1.0, -0.5, 1.0, 2.0, 1.5, 2.0, 2.5],
                                                ),
                                                (
                                                    "Jazz",
                                                    [2.0, 1.5, 1.0, 2.0, -1.0, -0.5, 1.0, 2.0, 2.5, 2.0],
                                                ),
                                                (
                                                    "Classical",
                                                    [2.5, 2.0, 0.5, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.5],
                                                ),
                                            ],
                                            EqCategory::Devices => &[
                                                (
                                                    "Headphones",
                                                    [2.5, 2.0, 1.0, 0.0, -0.5, 0.5, 1.5, 2.0, 2.5, 3.0],
                                                ),
                                                (
                                                    "Earbuds",
                                                    [4.0, 3.0, 1.5, 0.0, 0.5, 1.5, 2.0, 2.5, 2.0, 1.5],
                                                ),
                                                (
                                                    "Laptop",
                                                    [-2.0, 3.0, 4.5, 3.0, 1.0, 1.5, 2.5, 3.0, 2.0, 1.0],
                                                ),
                                                (
                                                    "Speakers",
                                                    [1.5, 1.0, 0.5, 0.0, 0.0, 0.0, 0.5, 1.0, 1.5, 1.5],
                                                ),
                                                (
                                                    "Car Audio",
                                                    [3.5, 2.5, -1.0, -1.5, 0.5, 1.5, 2.5, 2.5, 3.0, 2.0],
                                                ),
                                                (
                                                    "Late Night",
                                                    [-4.0, -2.5, -1.0, 0.5, 2.0, 3.0, 2.5, 1.5, 0.5, -0.5],
                                                ),
                                            ],
                                        };

                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(11.0))
                                        // Header: Back + Title + Reset + Master Toggle
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(2.0))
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
                                                            div()
                                                                .id("eq-back-to-menu")
                                                                .size(px(28.0))
                                                                .rounded(px(9.0))
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(0xE0E2EC))
                                                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    |this, _ev, _win, cx| {
                                                                        this.set_tray_view(
                                                                            TrayView::Menu,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    svg()
                                                                        .path(
                                                                            "icons/chevron-left.svg",
                                                                        )
                                                                        .size(px(13.0))
                                                                        .text_color(color(
                                                                            TEXT_PRIMARY,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(15.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Equalizer"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .flex_row()
                                                        .items_center()
                                                        .gap(px(8.0))
                                                        .when(eq_non_flat, |d| {
                                                            d.child(
                                                                div()
                                                                    .id("eq-reset-btn")
                                                                    .px(px(9.0))
                                                                    .py(px(4.0))
                                                                    .rounded(px(8.0))
                                                                    .bg(color(BRAND_TINT))
                                                                    .border_1()
                                                                    .border_color(color(
                                                                        BRAND_PEACH,
                                                                    ))
                                                                    .hover(|s| {
                                                                        s.bg(color(0xFDE0D2))
                                                                    })
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(color(
                                                                        BRAND_PRIMARY,
                                                                    ))
                                                                    .cursor_pointer()
                                                                    .on_click(cx.listener(
                                                                        |this, _ev, _win, cx| {
                                                                            this.reset_eq(cx);
                                                                        },
                                                                    ))
                                                                    .child("Flat"),
                                                            )
                                                        })
                                                        .child(
                                                            render_spring_switch(
                                                                "eq-master-toggle",
                                                                "eq-master-knob",
                                                                eq_on,
                                                            )
                                                            .on_click(cx.listener(
                                                                |this, _ev, _win, cx| {
                                                                    this.eq_enabled =
                                                                        !this.eq_enabled;
                                                                    this.sync_eq();
                                                                    cx.notify();
                                                                },
                                                            )),
                                                        ),
                                                ),
                                        )
                                        // Spring-Sliding Preset Category Bar (Enhance | Genres | Devices)
                                        .child(
                                            div()
                                                .relative()
                                                .w_full()
                                                .h(px(32.0))
                                                .p(px(2.0))
                                                .rounded(px(10.0))
                                                .bg(color(0xE4E6F0))
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .child({
                                                    let step_w = 134.0f32;
                                                    div()
                                                        .absolute()
                                                        .top(px(2.0))
                                                        .left(px(2.0))
                                                        .w(px(step_w))
                                                        .h(px(28.0))
                                                        .rounded(px(8.0))
                                                        .bg(color(BG_WHITE))
                                                        .shadow(vec![make_shadow(
                                                            0x111114, 0.08, 1.0, 4.0,
                                                        )])
                                                        .with_spring(
                                                            "eq-cat-pill",
                                                            SpringAnimation::new(
                                                                SpringConfig::new(420.0, 30.0, 1.0),
                                                            )
                                                            .to((cat_idx as f32) * step_w),
                                                            |el, x| el.left(px(2.0 + x)),
                                                        )
                                                })
                                                .children(eq_cats.into_iter().map(
                                                    |(cat, label)| {
                                                        let active = self.eq_category == cat;
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("eq-cat-{label}").into(),
                                                            ))
                                                            .relative()
                                                            .flex_1()
                                                            .h_full()
                                                            .rounded(px(8.0))
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.eq_category = cat;
                                                                    cx.notify();
                                                                },
                                                            ))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.5))
                                                                    .font_weight(if active {
                                                                        gpui::FontWeight::BOLD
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
                                        )
                                        // Preset Chips Wrap Grid
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_row()
                                                .flex_wrap()
                                                .gap(px(6.0))
                                                .children(presets_list.iter().enumerate().map(
                                                    |(i, &(name, bands))| {
                                                        let active =
                                                            self.eq_preset_name == name && eq_on;
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("eq-pre-{cat_idx}-{i}")
                                                                    .into(),
                                                            ))
                                                            .h(px(27.0))
                                                            .px(px(10.0))
                                                            .rounded(px(9.0))
                                                            .bg(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(BG_WHITE)
                                                            })
                                                            .border_1()
                                                            .border_color(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(0xE2E4EE)
                                                            })
                                                            .hover(move |s| {
                                                                if active {
                                                                    s
                                                                } else {
                                                                    s.border_color(color(
                                                                        BRAND_PEACH,
                                                                    ))
                                                                    .bg(color(BRAND_TINT))
                                                                }
                                                            })
                                                            .flex()
                                                            .items_center()
                                                            .justify_center()
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.apply_eq_preset(
                                                                        name, bands, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                div()
                                                                    .text_size(px(11.0))
                                                                    .font_weight(
                                                                        gpui::FontWeight::SEMIBOLD,
                                                                    )
                                                                    .text_color(if active {
                                                                        color(TEXT_ON_BRAND)
                                                                    } else {
                                                                        color(TEXT_PRIMARY)
                                                                    })
                                                                    .child(name),
                                                            )
                                                    },
                                                )),
                                        )
                                        // 10-Band Vertical Studio Fader Console (Spring-Animated!)
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(10.0))
                                                .py(px(12.0))
                                                .rounded(px(16.0))
                                                .bg(color(BG_WHITE))
                                                .border_1()
                                                .border_color(color(0xE2E4EE))
                                                .shadow(vec![make_shadow(0x111114, 0.04, 2.0, 6.0)])
                                                .opacity(if eq_on { 1.0 } else { 0.52 })
                                                .flex()
                                                .flex_row()
                                                .items_center()
                                                .justify_between()
                                                .gap(px(2.0))
                                                .children((0..10).map(|i| {
                                                    let db = self.eq_bands[i];
                                                    // 0.0 = top (+12 dB), 0.5 = center (0 dB), 1.0 = bottom (-12 dB)
                                                    let top_ratio =
                                                        ((12.0 - db) / 24.0).clamp(0.0, 1.0);
                                                    let db_str = if db > 0.25 {
                                                        format!("+{:.0}", db)
                                                    } else if db < -0.25 {
                                                        format!("{:.0}", db)
                                                    } else {
                                                        "0".to_string()
                                                    };
                                                    div()
                                                        .flex_1()
                                                        .flex()
                                                        .flex_col()
                                                        .items_center()
                                                        .gap(px(6.0))
                                                        // Clickable dB value (click to snap band to 0 dB)
                                                        .child(
                                                            div()
                                                                .id(ElementId::Name(
                                                                    format!("eq-val-{i}").into(),
                                                                ))
                                                                .text_size(px(10.0))
                                                                .font_weight(if db.abs() > 0.25 {
                                                                    gpui::FontWeight::BOLD
                                                                } else {
                                                                    gpui::FontWeight::MEDIUM
                                                                })
                                                                .text_color(if db.abs() > 0.25 {
                                                                    color(BRAND_PRIMARY)
                                                                } else {
                                                                    color(TEXT_MUTED)
                                                                })
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    move |this, _ev, _win, cx| {
                                                                        this.set_eq_band(
                                                                            i, 0.0, cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(db_str),
                                                        )
                                                        // Vertical Interactive Fader Track
                                                        .child(
                                                            div()
                                                                .w(px(26.0))
                                                                .h(px(126.0))
                                                                .flex()
                                                                .justify_center()
                                                                .on_children_prepainted({
                                                                    let entity =
                                                                        cx.entity().clone();
                                                                    move |bounds_list, _win, cx| {
                                                                        if let Some(b) = bounds_list
                                                                            .first()
                                                                            .copied()
                                                                        {
                                                                            entity.update(
                                                                                cx,
                                                                                |this, _| {
                                                                                    this.eq_band_bounds
                                                                                        [i] =
                                                                                        Some(b);
                                                                                },
                                                                            );
                                                                        }
                                                                    }
                                                                })
                                                                .child(
                                                                    div()
                                                                        .id(ElementId::Name(
                                                                            format!(
                                                                                "eq-fader-{i}"
                                                                            )
                                                                            .into(),
                                                                        ))
                                                                        .w(px(26.0))
                                                                        .h(px(126.0))
                                                                        .flex()
                                                                        .justify_center()
                                                                        .cursor_pointer()
                                                                        .on_mouse_down(
                                                                            MouseButton::Left,
                                                                            cx.listener(
                                                                                move |this,
                                                                                      ev: &MouseDownEvent,
                                                                                      _win,
                                                                                      cx| {
                                                                                    cx.stop_propagation();
                                                                                    this.dragging_eq_band = Some(i);
                                                                                    this.eq_band_from_mouse_y(i, ev.position.y, cx);
                                                                                },
                                                                            ),
                                                                        )
                                                                        .child(
                                                                            div()
                                                                                .relative()
                                                                                .w(px(5.0))
                                                                                .h_full()
                                                                                .rounded_full()
                                                                                .bg(color(0xEAEBF2))
                                                                                // Center 0 dB hairline notch
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .top(
                                                                                            gpui::relative(
                                                                                                0.5,
                                                                                            ),
                                                                                        )
                                                                                        .left(px(
                                                                                            -3.0,
                                                                                        ))
                                                                                        .w(px(11.0))
                                                                                        .h(px(1.5))
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            0xCDD0DE,
                                                                                        )),
                                                                                )
                                                                                // Spring-animated bipolar fill from 0 dB center
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .left_0()
                                                                                        .w_full()
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            BRAND_PRIMARY,
                                                                                        ))
                                                                                        .with_spring(
                                                                                            ElementId::Name(
                                                                                                format!(
                                                                                                    "eq-fill-{i}"
                                                                                                )
                                                                                                .into(),
                                                                                            ),
                                                                                            SpringAnimation::new(
                                                                                                SpringConfig::new(
                                                                                                    380.0,
                                                                                                    28.0,
                                                                                                    1.0,
                                                                                                ),
                                                                                            )
                                                                                            .to(top_ratio),
                                                                                            |el, r| {
                                                                                                let rc = r.clamp(0.0, 1.0);
                                                                                                let start = rc.min(0.5);
                                                                                                let span = (rc - 0.5).abs();
                                                                                                el.top(gpui::relative(start))
                                                                                                    .h(gpui::relative(span))
                                                                                            },
                                                                                        ),
                                                                                )
                                                                                // Spring-animated fader thumb
                                                                                .child(
                                                                                    div()
                                                                                        .absolute()
                                                                                        .left(px(
                                                                                            -4.5,
                                                                                        ))
                                                                                        .mt(px(
                                                                                            -7.0,
                                                                                        ))
                                                                                        .size(px(
                                                                                            14.0,
                                                                                        ))
                                                                                        .rounded_full()
                                                                                        .bg(color(
                                                                                            BG_WHITE,
                                                                                        ))
                                                                                        .border_2()
                                                                                        .border_color(
                                                                                            color(
                                                                                                BRAND_PRIMARY,
                                                                                            ),
                                                                                        )
                                                                                        .shadow(vec![
                                                                                            make_shadow(
                                                                                                BRAND_PRIMARY,
                                                                                                0.28,
                                                                                                1.5,
                                                                                                6.0,
                                                                                            ),
                                                                                        ])
                                                                                        .with_spring(
                                                                                            ElementId::Name(
                                                                                                format!(
                                                                                                    "eq-thumb-{i}"
                                                                                                )
                                                                                                .into(),
                                                                                            ),
                                                                                            SpringAnimation::new(
                                                                                                SpringConfig::new(
                                                                                                    380.0,
                                                                                                    28.0,
                                                                                                    1.0,
                                                                                                ),
                                                                                            )
                                                                                            .to(top_ratio),
                                                                                            |el, r| {
                                                                                                el.top(gpui::relative(
                                                                                                    r.clamp(0.0, 1.0),
                                                                                                ))
                                                                                            },
                                                                                        ),
                                                                                ),
                                                                        ),
                                                                ),
                                                        )
                                                        // Frequency Label
                                                        .child(
                                                            div()
                                                                .text_size(px(10.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::MEDIUM,
                                                                )
                                                                .text_color(color(TEXT_MUTED))
                                                                .child(band_labels[i]),
                                                        )
                                                })),
                                        )
                                        .into_any_element()
                                }
                                TrayView::VisualLyrics => {
                                    // ── View 4: Visual Lyrics Studio Picker (Completely Separate from Classic Lyrics!) ──
                                    let has_syl = self.has_syllable_lyrics();
                                    let lyrics_pending = self.lyrics_loading
                                        || (self.current_track.is_some()
                                            && self.current_lyrics.is_none());

                                    div()
                                        .w_full()
                                        .flex()
                                        .flex_col()
                                        .gap(px(11.0))
                                        // Header: Back + Title + Syllable Sync Status Pill
                                        .child(
                                            div()
                                                .w_full()
                                                .px(px(2.0))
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
                                                            div()
                                                                .id("vis-back-to-menu")
                                                                .size(px(28.0))
                                                                .rounded(px(9.0))
                                                                .bg(color(BG_WHITE))
                                                                .border_1()
                                                                .border_color(color(0xE0E2EC))
                                                                .hover(|s| s.bg(color(BG_SUBTLE)))
                                                                .flex()
                                                                .items_center()
                                                                .justify_center()
                                                                .cursor_pointer()
                                                                .on_click(cx.listener(
                                                                    |this, _ev, _win, cx| {
                                                                        this.set_tray_view(
                                                                            TrayView::Menu,
                                                                            cx,
                                                                        );
                                                                    },
                                                                ))
                                                                .child(
                                                                    svg()
                                                                        .path(
                                                                            "icons/chevron-left.svg",
                                                                        )
                                                                        .size(px(13.0))
                                                                        .text_color(color(
                                                                            TEXT_PRIMARY,
                                                                        )),
                                                                ),
                                                        )
                                                        .child(
                                                            div()
                                                                .font_family(FONT_DISPLAY)
                                                                .text_size(px(15.0))
                                                                .font_weight(
                                                                    gpui::FontWeight::BOLD,
                                                                )
                                                                .text_color(color(TEXT_PRIMARY))
                                                                .child("Visual Lyrics"),
                                                        ),
                                                )
                                                .child(
                                                    div()
                                                        .px(px(8.0))
                                                        .py(px(3.0))
                                                        .rounded_full()
                                                        .bg(if has_syl {
                                                            color(0xDCFCE7)
                                                        } else if lyrics_pending {
                                                            color(BRAND_TINT)
                                                        } else {
                                                            color(BG_SUBTLE)
                                                        })
                                                        .text_size(px(10.0))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(if has_syl {
                                                            color(0x15803D)
                                                        } else if lyrics_pending {
                                                            color(BRAND_PRIMARY)
                                                        } else {
                                                            color(TEXT_MUTED)
                                                        })
                                                        .child(if has_syl {
                                                            "Syllable Ready"
                                                        } else if lyrics_pending {
                                                            "Ready to Load"
                                                        } else {
                                                            "Syllable Only"
                                                        }),
                                                ),
                                        )
                                        // 2-Column Visual Mode Showcase (Tunnel & Book)
                                        .child(
                                            div()
                                                .w_full()
                                                .flex()
                                                .flex_row()
                                                .gap(px(10.0))
                                                .children(VisualLyricsMode::ALL.into_iter().map(
                                                    |m| {
                                                        let active = self.visual_open
                                                            && self.visual_lyrics_mode == m;
                                                        let lbl = m.label();
                                                        div()
                                                            .id(ElementId::Name(
                                                                format!("vis-card-{lbl}").into(),
                                                            ))
                                                            .flex_1()
                                                            .p(px(8.0))
                                                            .rounded(px(15.0))
                                                            .bg(color(BG_WHITE))
                                                            .border_1()
                                                            .border_color(if active {
                                                                color(BRAND_PRIMARY)
                                                            } else {
                                                                color(0xE2E4EE)
                                                            })
                                                            .shadow(vec![make_shadow(
                                                                0x111114, 0.05, 2.0, 6.0,
                                                            )])
                                                            .opacity(
                                                                if has_syl || lyrics_pending {
                                                                    1.0
                                                                } else {
                                                                    0.56
                                                                },
                                                            )
                                                            .hover(move |s| {
                                                                s.border_color(color(BRAND_PRIMARY))
                                                            })
                                                            .flex()
                                                            .flex_col()
                                                            .gap(px(8.0))
                                                            .cursor_pointer()
                                                            .on_click(cx.listener(
                                                                move |this, _ev, _win, cx| {
                                                                    this.open_visual_lyrics_mode(
                                                                        m, cx,
                                                                    );
                                                                },
                                                            ))
                                                            .child(
                                                                visual_lyrics::render_mode_preview_swatch(m),
                                                            )
                                                            .child(
                                                                div()
                                                                    .px(px(2.0))
                                                                    .flex()
                                                                    .flex_row()
                                                                    .items_center()
                                                                    .justify_between()
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(12.5))
                                                                            .font_weight(
                                                                                gpui::FontWeight::SEMIBOLD,
                                                                            )
                                                                            .text_color(if active {
                                                                                color(BRAND_PRIMARY)
                                                                            } else {
                                                                                color(TEXT_PRIMARY)
                                                                            })
                                                                            .child(lbl),
                                                                    )
                                                                    .child(
                                                                        div()
                                                                            .text_size(px(10.0))
                                                                            .text_color(color(
                                                                                TEXT_MUTED,
                                                                            ))
                                                                            .child(m.tag()),
                                                                    ),
                                                            )
                                                    },
                                                )),
                                        )
                                        .into_any_element()
                                }
                            })
                            // Smooth transition whenever switching between Studio Tools Menu & Audio FX
                            .with_animation(
                                ElementId::Name(format!("tray-view-{view_rev}").into()),
                                Animation::new(Duration::from_millis(190)),
                                |el, delta| {
                                    let ease = 1.0 - (1.0 - delta).powi(3);
                                    el.opacity(ease).pt(px((1.0 - ease) * 6.0))
                                },
                            ),
                    )
                    // Smooth spring-like slide-up + fade entrance when opening the tray
                    .with_animation(
                        ElementId::Name(format!("tray-enter-{rev}").into()),
                        Animation::new(Duration::from_millis(240)),
                        |el, delta| {
                            let ease = 1.0 - (1.0 - delta).powi(3);
                            el.opacity(ease)
                                .bottom(px(94.0 - (1.0 - ease) * 18.0))
                        },
                    ),
            )
    }
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.media_bridge.is_none() {
            let hwnd = raw_window_handle::HasWindowHandle::window_handle(window)
                .ok()
                .and_then(|wh| match wh.as_raw() {
                    raw_window_handle::RawWindowHandle::Win32(h) => {
                        Some(h.hwnd.get() as *mut std::ffi::c_void)
                    }
                    _ => None,
                });
            self.media_bridge = Some(SystemMediaBridge::new(hwnd));
            self.sync_system_media();
        }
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
            .font_family(FONT_UI)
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
                if this.dragging_speed {
                    this.speed_from_mouse_x(ev.position.x, cx);
                }
                if this.dragging_pitch {
                    this.pitch_from_mouse_x(ev.position.x, cx);
                }
                if let Some(band_idx) = this.dragging_eq_band {
                    this.eq_band_from_mouse_y(band_idx, ev.position.y, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _ev: &MouseUpEvent, _win, cx| {
                    if this.seeking
                        || this.dragging_volume
                        || this.dragging_speed
                        || this.dragging_pitch
                        || this.dragging_eq_band.is_some()
                    {
                        this.seeking = false;
                        this.dragging_volume = false;
                        this.dragging_speed = false;
                        this.dragging_pitch = false;
                        this.dragging_eq_band = None;
                        cx.notify();
                    }
                }),
            )
            // Dedicated Visual Lyrics Stage OR Classic Ambient Lyrics Theater OR Pure-White App Shell
            .child(if self.visual_open {
                self.render_visual_lyrics_stage(cx).into_any_element()
            } else if self.lyrics_open {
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
                            .flex_row()
                            .overflow_hidden()
                            .child(
                                div()
                                    .id("main-content-scroll")
                                    .flex_1()
                                    .min_w_0()
                                    .h_full()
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
                                                Page::Artist(_) => {
                                                    self.render_artist_page(cx).into_any_element()
                                                }
                                                Page::Album(_) => self
                                                    .render_collection_page(true, cx)
                                                    .into_any_element(),
                                                Page::ExternalPlaylist(_) => self
                                                    .render_collection_page(false, cx)
                                                    .into_any_element(),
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
                            )
                            // Slide-in Up Next / Queue Drawer!
                            .when(self.queue_open, |d| d.child(self.render_queue_drawer(cx))),
                    )
                    .child(self.render_player_bar(cx))
                    .into_any_element()
            })
            // Windows-Style Studio Tools Tray Popover (Speed, Pitch, Reverb & Future Tools)
            .when(self.tray_open && !self.lyrics_open && !self.visual_open, |d| {
                d.child(self.render_tools_tray_popover(cx))
            })
            // Right-Click Floating Context Menu
            .when_some(self.context_menu.clone(), |d, menu| {
                d.child(self.render_context_menu(menu, cx))
            })
            // Animated YouTube Reliability Popup when a track skips prematurely
            .when(self.yt_skip_prompt_open && !self.yt_connected, |d| {
                let rev = self.yt_skip_prompt_rev;
                d.child(
                    div()
                        .id("yt-skip-popup")
                        .absolute()
                        .bottom(px(98.0))
                        .right(px(24.0))
                        .w(px(360.0))
                        .p(px(18.0))
                        .rounded(px(18.0))
                        .bg(color(BG_WHITE))
                        .border_1()
                        .border_color(color(BORDER_DEFAULT))
                        .shadow(vec![
                            make_shadow(0x111114, 0.16, 12.0, 32.0),
                            make_shadow(BRAND_PRIMARY, 0.08, 4.0, 14.0),
                        ])
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_start()
                                .justify_between()
                                .gap(px(12.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .flex()
                                        .flex_row()
                                        .items_start()
                                        .gap(px(10.0))
                                        .child(
                                            div()
                                                .size(px(34.0))
                                                .flex_shrink_0()
                                                .rounded(px(10.0))
                                                .bg(color(BRAND_TINT))
                                                .flex()
                                                .items_center()
                                                .justify_center()
                                                .child(
                                                    svg()
                                                        .path("icons/sparkles.svg")
                                                        .size(px(16.0))
                                                        .text_color(color(BRAND_PRIMARY)),
                                                ),
                                        )
                                        .child(
                                            div()
                                                .flex_1()
                                                .flex()
                                                .flex_col()
                                                .gap(px(3.0))
                                                .child(
                                                    div()
                                                        .font_family(FONT_DISPLAY)
                                                        .text_size(px(14.5))
                                                        .font_weight(gpui::FontWeight::BOLD)
                                                        .text_color(color(TEXT_PRIMARY))
                                                        .child("The music is skipping itself?"),
                                                )
                                                .child(
                                                    div()
                                                        .text_size(px(12.5))
                                                        .line_height(px(17.5))
                                                        .text_color(color(TEXT_SECONDARY))
                                                        .child("Login to your YouTube account for better reliability."),
                                                ),
                                        ),
                                )
                                .child(
                                    div()
                                        .id("yt-skip-popup-close")
                                        .size(px(24.0))
                                        .flex_shrink_0()
                                        .rounded(px(7.0))
                                        .hover(|s| s.bg(color(BG_SUBTLE)))
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .cursor_pointer()
                                        .on_click(cx.listener(|this, _ev, _win, cx| {
                                            this.yt_skip_prompt_open = false;
                                            this.yt_skip_prompt_dismissed = true;
                                            cx.notify();
                                        }))
                                        .child(
                                            svg()
                                                .path("icons/x.svg")
                                                .size(px(13.0))
                                                .text_color(color(TEXT_MUTED)),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .w_full()
                                .flex()
                                .flex_row()
                                .items_center()
                                .justify_end()
                                .gap(px(8.0))
                                .child(
                                    self.render_secondary_btn(
                                        "yt-skip-popup-later",
                                        "Later",
                                        None,
                                    )
                                    .h(px(34.0))
                                    .px(px(12.0))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.yt_skip_prompt_open = false;
                                        this.yt_skip_prompt_dismissed = true;
                                        cx.notify();
                                    })),
                                )
                                .child(
                                    self.render_primary_btn(
                                        "yt-skip-popup-connect",
                                        "Connect YouTube",
                                        Some("icons/youtube.svg"),
                                    )
                                    .h(px(34.0))
                                    .px(px(14.0))
                                    .on_click(cx.listener(|this, _ev, _win, cx| {
                                        this.yt_skip_prompt_open = false;
                                        this.set_lyrics_open(false, cx);
                                        this.settings_section = SettingsSection::Integrations;
                                        this.navigate(Page::Settings, cx);
                                        this.start_youtube_connect(cx);
                                    })),
                                ),
                        )
                        .with_animation(
                            ElementId::Name(format!("yt-skip-enter-{rev}").into()),
                            Animation::new(Duration::from_millis(280)),
                            |el, delta| {
                                let ease = 1.0 - (1.0 - delta).powi(3);
                                el.opacity(ease)
                                    .bottom(px(98.0 - (1.0 - ease) * 18.0))
                            },
                        ),
                )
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
