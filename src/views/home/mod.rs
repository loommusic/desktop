mod chrome;
mod discovery_pages;
mod library_pages;
mod lyrics_view;
mod mixing;
mod mixes_view;
mod motion;
mod ordering;
mod playback;
mod shell;
mod state;
mod tools_tray;
mod wrapped_settings;

use crate::art::{Tint, woven};
use gpui::{
    Animation, AnimationExt, AppContext, Bounds, Context, ElementId, Entity, EventEmitter, FocusHandle, Image,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    ObjectFit, ParentElement, Pixels, Render, SpringAnimation, SpringConfig, Subscription,
    StatefulInteractiveElement, Styled, StyledImage, Window, WindowControlArea, div, img,
    linear_color_stop, linear_gradient, prelude::FluentBuilder, px, svg,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use crate::api::{
    self, ApiConnectDevice, ApiImportJob, ApiLyrics, ApiOAuthAccount, ApiPlaylist,
    ApiPlaylistItem, ApiTrack, ApiWrapped, UserProfile,
};
use crate::audio::AudioEngine;
use crate::audio_cache;
use crate::components::text_input::TextInput;
use crate::components::titlebar::WindowChrome;
use crate::media_controls::{SystemMediaAction, SystemMediaBridge};
use crate::theme::{
    BG_ALABASTER, BG_FRAME, BG_HOVER, BG_SUBTLE, BG_WHITE, BORDER_DEFAULT, BORDER_SUBTLE, BRAND_HOVER,
    BRAND_PEACH, BRAND_PRIMARY, BRAND_TINT, DANGER, FONT_DISPLAY, FONT_UI, SUCCESS, TEXT_MUTED,
    TEXT_ON_BRAND, TEXT_PRIMARY, TEXT_SECONDARY, color, color_alpha, make_shadow,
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
    Mix(usize),
    Search,
    Library,
    LikedSongs,
    CachedSongs,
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
            Page::Home | Page::Mix(_) => Some(0),
            Page::Search | Page::Artist(_) | Page::Album(_) | Page::ExternalPlaylist(_) => Some(1),
            Page::Library | Page::LikedSongs | Page::CachedSongs | Page::Playlist(_) | Page::Import => Some(2),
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SettingsSection {
    Account,
    Appearance,
    Playback,
    Cache,
    Integrations,
}

impl SettingsSection {
    fn index(self) -> usize {
        match self {
            SettingsSection::Account => 0,
            SettingsSection::Appearance => 1,
            SettingsSection::Playback => 2,
            SettingsSection::Cache => 3,
            SettingsSection::Integrations => 4,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TrayView {
    Menu,
    AudioFx,
    Equalizer,
    VisualLyrics,
    Sleeper,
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
    connect_client: Option<crate::connect::LoomConnectClient>,
    connect_online: bool,
    remote_target_id: Option<String>,
    connect_picker_open: bool,
    connect_picker_rev: u64,
    remote_playback: Option<crate::connect::ConnectPlaybackState>,
    last_connect_sync: Instant,
    pending_seek_after_load_ms: Option<u64>,

    // Native Audio Player, Windows SMTC Media Keys & 120fps Lyrics
    audio: AudioEngine,
    media_bridge: Option<SystemMediaBridge>,
    audio_loading: bool,
    play_request_id: u64,
    video_id_cache: HashMap<String, String>,
    /// Songs kept on this computer, as of `cached_rev`.
    cached_tracks: Vec<ApiTrack>,
    cached_bytes: u64,
    cached_rev: u64,
    /// Shuffle draws the next song early, so that it can be loaded ahead: (current, next).
    shuffle_next: Option<(String, ApiTrack)>,
    saving_ahead: bool,
    failed_in_a_row: u32,
    confirm_clear_cache: bool,
    resolved_artists_cache: HashMap<String, Vec<String>>,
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

    // Auto-Updater (GitHub Releases)
    available_update: Option<crate::updater::UpdateInfo>,
    update_dismissed: bool,
    update_checking: bool,
    update_downloading: bool,
    update_anim_rev: u64,

    // Sleep Timer (Sleeper)
    sleep_timer_until: Option<Instant>,
    sleep_end_of_track: bool,
    sleep_last_displayed_sec: u64,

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

    playlist_search_input: Entity<TextInput>,
    mixing: mixing::Mixing,
    ordering: ordering::Ordering,
    page_scroll: gpui::ScrollHandle,
    /// Plays as the server returned them, newest first, repeats kept.
    play_history: Vec<ApiTrack>,
    playlist_tracks: Vec<ApiTrack>,
    taste_log: crate::mixes::TasteLog,
    daily: crate::mixes::Daily,
    mixes_loading: bool,
    mixes_tried: Option<Instant>,
    mixes_rev: u64,
    picks: Vec<crate::mixes::Pick>,
    picks_seed: u64,
    picks_rev: u64,
    /// Seconds really heard of the current track, and whether they were logged.
    listened_s: f32,
    listen_noted: bool,
    queue_extending: bool,
    hover_card: Option<String>,
    /// Last track liked from the dock, so that its heart beats once.
    like_pop: Option<String>,
    toast_rev: u64,
    discord_shown: Option<crate::discord::Playing>,
    /// Page last entered, without the settings window.
    shown_page: Option<Page>,
    stops_cache: RefCell<HashMap<String, [u32; 4]>>,
    _shortcuts: Subscription,
    /// Holds the keyboard whenever no text field does, so Space can play and pause.
    focus_handle: FocusHandle,
    _focus_lost: Option<Subscription>,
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
        let window_chrome = cx.new(|cx| {
            let mut wc = WindowChrome::new_inline(cx);
            if crate::theme::is_dark_mode() {
                wc.set_dark(true, cx);
            }
            wc
        });
        let search_input = cx.new(|cx| {
            TextInput::new(
                "search-input",
                "",
                "Songs, artists, albums",
                false,
                cx,
            )
            .bare()
        });
        let playlist_search_input = cx.new(|cx| {
            TextInput::new("playlist-search", "", "Search in playlist", false, cx).bare()
        });
        cx.observe(&playlist_search_input, |_, _, cx| cx.notify()).detach();
        let _shortcuts = cx.observe_keystrokes(|this, ev, window, cx| {
            let k = &ev.keystroke;
            if k.key == "k" && (k.modifiers.control || k.modifiers.platform) {
                if this.page == Page::Settings {
                    this.close_settings(cx);
                }
                this.set_lyrics_open(false, cx);
                this.set_visual_open(false, cx);
                this.search_input.update(cx, |i, cx| i.focus(window, cx));
            } else if k.key == "escape" && this.mixing.editor.is_some() {
                this.close_mix_editor(cx);
            } else if k.key == "escape" && this.page == Page::Settings {
                this.close_settings(cx);
            }
        });
        let new_playlist_input =
            cx.new(|cx| TextInput::new("new-pl-input", "", "Give your playlist a name...", false, cx));
        let import_url_input = cx.new(|cx| {
            TextInput::new(
                "import-url-input",
                "",
                "Paste Spotify, Deezer, YouTube, SoundCloud, Apple Music, or Liner URL...",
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

        let connect_client = Some(crate::connect::LoomConnectClient::start(token.clone()));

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
            connect_client,
            connect_online: false,
            remote_target_id: None,
            connect_picker_open: false,
            connect_picker_rev: 0,
            remote_playback: None,
            last_connect_sync: Instant::now(),
            pending_seek_after_load_ms: None,
            audio: AudioEngine::new(),
            media_bridge: None,
            audio_loading: false,
            play_request_id: 0,
            video_id_cache: HashMap::new(),
            cached_tracks: Vec::new(),
            cached_bytes: 0,
            cached_rev: 0,
            shuffle_next: None,
            saving_ahead: false,
            failed_in_a_row: 0,
            confirm_clear_cache: false,
            resolved_artists_cache: HashMap::new(),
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
            available_update: None,
            update_dismissed: false,
            update_checking: false,
            update_downloading: false,
            update_anim_rev: 0,
            sleep_timer_until: None,
            sleep_end_of_track: false,
            sleep_last_displayed_sec: 0,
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
            playlist_search_input,
            mixing: Default::default(),
            ordering: Default::default(),
            page_scroll: Default::default(),
            play_history: Vec::new(),
            playlist_tracks: Vec::new(),
            taste_log: Default::default(),
            daily: Default::default(),
            mixes_loading: false,
            mixes_tried: None,
            mixes_rev: 0,
            picks: Vec::new(),
            picks_seed: crate::mixes::now_secs() / 3600,
            picks_rev: 0,
            listened_s: 0.0,
            listen_noted: false,
            queue_extending: false,
            hover_card: None,
            like_pop: None,
            toast_rev: 0,
            discord_shown: None,
            shown_page: Some(Page::Home),
            stops_cache: RefCell::new(HashMap::new()),
            _shortcuts,
            focus_handle: cx.focus_handle(),
            _focus_lost: None,
        };

        this.ensure_user_avatar_loaded(cx);
        this.restore_home(cx);
        this.load_initial_data(cx);
        this.start_playback_ticker(cx);
        this.check_for_updates(false, cx);
        this
    }

    /// The server knows this session. Loads again what could not be loaded while `offline`.
    pub fn session_confirmed(&mut self, user: UserProfile, offline: bool, cx: &mut Context<Self>) {
        self.user = user;
        self.sync_settings_inputs(cx);
        self.ensure_user_avatar_loaded(cx);
        if offline {
            self.load_initial_data(cx);
        }
        cx.notify();
    }

    pub fn set_session(&mut self, token: String, user: UserProfile, cx: &mut Context<Self>) {
        if let Some(old) = self.connect_client.take() {
            old.shutdown();
        }
        self.connect_client = Some(crate::connect::LoomConnectClient::start(token.clone()));
        self.connect_online = false;
        self.token = token;
        self.user = user;
        self.sync_settings_inputs(cx);
        self.ensure_user_avatar_loaded(cx);
        self.load_initial_data(cx);
        cx.notify();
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
        if self._focus_lost.is_none() {
            // A field that disappears while focused hands the keyboard back to the page.
            self._focus_lost = Some(cx.on_focus_lost(window, |this, window, cx| {
                window.focus(&this.focus_handle, cx);
            }));
            cx.defer_in(window, |this, window, cx| window.focus(&this.focus_handle, cx));
        }
        let vp = window.viewport_size();
        let vw: f32 = vp.width.into();
        let vh: f32 = vp.height.into();
        if vw > 100.0 && vh > 100.0 {
            self.viewport_w = vw;
            self.viewport_h = vh;
        }
        crate::art::set_scale(window.scale_factor());
        let page_rev = self.page_anim_rev;
        let settings_open = self.page == Page::Settings;

        div()
            .relative()
            .size_full()
            .font_family(FONT_UI)
            .bg(color(BG_WHITE))
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "space"
                    && !ev.keystroke.modifiers.modified()
                    && this.focus_handle.is_focused(window)
                {
                    if !ev.is_held {
                        this.toggle_play_pause(cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(self.pointer_watch(cx))
            // Dedicated Visual Lyrics Stage OR Classic Ambient Lyrics Theater OR Pure-White App Shell
            .child(if self.visual_open {
                self.render_visual_lyrics_stage(cx).into_any_element()
            } else if self.lyrics_open {
                self.render_lyrics_theater(cx).into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .flex_row()
                    .bg(color(BG_FRAME))
                    .child(self.render_rail(cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .flex()
                            .flex_col()
                            .child(self.render_frame_bar(window, cx))
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .mr(px(shell::FRAME_PAD))
                                    .mb(px(shell::FRAME_PAD))
                                    .overflow_hidden()
                                    .bg(color(BG_WHITE))
                                    .flex()
                                    .flex_row()
                                    .child(
                                        div()
                                            .id("main-content-scroll")
                                            .flex_1()
                                            .min_w_0()
                                            .h_full()
                                            .overflow_y_scroll()
                                            .track_scroll(&self.page_scroll)
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .flex_col()
                                                    .flex_shrink_0()
                                                    .pb(px(shell::DOCK_CLEARANCE))
                                                    .child(self.render_current_page(cx))
                                                    .with_animation(
                                                        ElementId::Name(
                                                            format!("page-enter-{page_rev}").into(),
                                                        ),
                                                        Animation::new(Duration::from_millis(210)),
                                                        |el, delta| el.opacity(1.0 - (1.0 - delta).powi(3)),
                                                    ),
                                            ),
                                    )
                                    .when(self.queue_open, |d| d.child(self.render_queue_drawer(cx)))
                                    // Lets the page dissolve under the dock instead of showing below it.
                                    .child(
                                        div().absolute().left_0().right_0().bottom_0().h(px(72.0)).bg(linear_gradient(
                                            0.0,
                                            linear_color_stop(color(BG_WHITE), 0.35),
                                            linear_color_stop(gpui::Hsla::from(color(BG_WHITE)).opacity(0.0), 1.0),
                                        )),
                                    )
                                    .child(self.render_panel_corners())
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(shell::FRAME_PAD))
                                            .right(px(shell::FRAME_PAD))
                                            .bottom(px(shell::FRAME_PAD))
                                            .occlude()
                                            .child(self.render_player_bar(cx)),
                                    ),
                            ),
                    )
                    .into_any_element()
            })
            .when(settings_open && !self.lyrics_open && !self.visual_open, |d| {
                d.child(self.render_settings_modal(cx))
            })
            // Windows-Style Studio Tools Tray Popover (Speed, Pitch, Reverb & Future Tools)
            .when(self.tray_open && !self.lyrics_open && !self.visual_open, |d| {
                d.child(self.render_tools_tray_popover(cx))
            })
            // Spotify-Connect Style Floating Device Picker Popover
            .when(
                self.connect_picker_open && !self.lyrics_open && !self.visual_open,
                |d| d.child(self.render_connect_popover(cx)),
            )
            // Right-Click Floating Context Menu
            .when_some(self.context_menu.clone(), |d, menu| {
                d.child(self.render_context_menu(menu, cx))
            })
            .when_some(self.mixing.editor.clone().filter(|_| !self.lyrics_open && !self.visual_open), |d, ed| {
                d.child(self.render_mix_editor(ed, cx))
            })
            .when_some(self.available_update.clone().filter(|_| !self.update_dismissed), |d, upd| {
                d.child(self.render_update_card(&upd, cx))
            })
            // Animated YouTube Reliability Popup when a track skips prematurely
            .when(self.yt_skip_prompt_open && !self.yt_connected, |d| {
                let rev = self.yt_skip_prompt_rev;
                d.child(
                    div()
                        .id("yt-skip-popup")
                        .absolute()
                        .bottom(px(112.0))
                        .right(px(24.0))
                        .w(px(360.0))
                        .p(px(18.0))
                        .rounded(px(14.0))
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
                                                .min_w_0()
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
                                    .bottom(px(112.0 - (1.0 - ease) * 18.0))
                            },
                        ),
                )
            })
            // Short messages, centred above the player
            .when_some(self.toast.clone(), |d, (msg, is_err)| {
                let (surface, ink) = crate::theme::toast_colors();
                d.child(
                    div()
                        .absolute()
                        .bottom(px(112.0))
                        .left_0()
                        .right_0()
                        .px(px(24.0))
                        .flex()
                        .justify_center()
                        .child(
                            div()
                                .max_w(px(520.0))
                                .px(px(16.0))
                                .py(px(11.0))
                                .rounded(px(12.0))
                                .bg(surface)
                                .border_1()
                                .border_color(color_alpha(0xFFFFFF14))
                                .shadow(vec![make_shadow(0x111114, 0.26, 8.0, 24.0)])
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(10.0))
                                .child(
                                    svg()
                                        .path(if is_err { "icons/x.svg" } else { "icons/check.svg" })
                                        .size(px(14.0))
                                        .flex_shrink_0()
                                        .text_color(if is_err {
                                            crate::theme::raw_color(0xFF7B72)
                                        } else {
                                            crate::theme::raw_color(crate::theme::current_accent_rgb())
                                        }),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_size(px(13.0))
                                        .line_height(px(18.0))
                                        .font_weight(gpui::FontWeight::MEDIUM)
                                        .text_color(ink)
                                        .child(msg),
                                ),
                        )
                        .with_spring(
                            ElementId::Name(format!("toast-{}", self.toast_rev).into()),
                            motion::lively(1.0).from(0.0),
                            |el, x| el.opacity(x.clamp(0.0, 1.0)).bottom(px(112.0 - (1.0 - x) * 26.0)),
                        ),
                )
            })
    }
}

/// Release notes as short plain lines: no markdown, no bare links.
fn plain_notes(raw: &str) -> Vec<String> {
    raw.lines()
        .filter(|l| !l.contains("Full Changelog") && !l.trim_start().starts_with('#'))
        .map(|l| {
            let l = l.trim().trim_start_matches(['*', '-', '>']).replace(['*', '`'], "");
            let words: Vec<&str> = l.split_whitespace().take_while(|w| !w.starts_with("http")).collect();
            words.join(" ").trim_end_matches(" in").trim_end_matches(':').to_string()
        })
        .filter(|l| l.chars().count() > 2)
        .take(4)
        .collect()
}

#[cfg(test)]
#[test]
fn release_notes_become_plain_lines() {
    assert!(plain_notes("**Full Changelog**: https://github.com/a/b/compare/v1...v2").is_empty());
    assert_eq!(plain_notes("## New\n* **Mixes** between songs\n- Fix `seek` by @a in https://x.y/1\n\n"), ["Mixes between songs", "Fix seek by @a"]);
}

impl HomeView {
    fn render_update_card(&self, upd: &crate::updater::UpdateInfo, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        const W: f32 = 352.0;
        let rev = self.update_anim_rev;
        let busy = self.update_downloading;
        let notes = plain_notes(&upd.release_notes);
        let cloth = crate::theme::accent_deep_rgb();
        let later = |this: &mut Self, cx: &mut Context<Self>| {
            this.update_dismissed = true;
            cx.notify();
        };
        div()
            .id("update-avail-popup")
            .absolute()
            .bottom(px(112.0))
            .right(px(24.0))
            .w(px(W))
            .rounded(px(18.0))
            .overflow_hidden()
            .occlude()
            .bg(shell::raised())
            .shadow(vec![make_shadow(0x111114, 0.26, 16.0, 44.0)])
            .flex()
            .flex_col()
            .child(
                div()
                    .relative()
                    .h(px(116.0))
                    .w_full()
                    .rounded_t(px(18.0))
                    .overflow_hidden()
                    .bg(crate::theme::raw_color(cloth))
                    .child(
                        img(woven("saved", 116.0, 116.0, Tint::Over(cloth)))
                            .absolute()
                            .top_0()
                            .right_0()
                            .size(px(116.0))
                            .rounded_tr(px(18.0)),
                    )
                    .child(
                        div()
                            .absolute()
                            .left(px(20.0))
                            .bottom(px(16.0))
                            .text_color(crate::theme::raw_color(0xFFEBD9))
                            .flex()
                            .flex_col()
                            .child(div().text_size(px(13.0)).opacity(0.85).child("New version of Loom"))
                            .child(
                                div()
                                    .font_family(FONT_DISPLAY)
                                    .text_size(px(34.0))
                                    .line_height(px(38.0))
                                    .font_weight(gpui::FontWeight::EXTRA_BOLD)
                                    .child(upd.version.clone()),
                            ),
                    ),
            )
            .child(
                div()
                    .p(px(20.0))
                    .flex()
                    .flex_col()
                    .gap(px(16.0))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .text_size(px(13.0))
                            .line_height(px(19.0))
                            .text_color(color(TEXT_SECONDARY))
                            .when(notes.is_empty(), |d| {
                                d.child("It downloads in the background, then Loom closes to install it.")
                            })
                            .children(notes.into_iter().map(|n| {
                                div()
                                    .flex()
                                    .flex_row()
                                    .gap(px(9.0))
                                    .child(div().mt(px(7.0)).size(px(5.0)).flex_shrink_0().rounded_full().bg(color(BRAND_PRIMARY)))
                                    .child(div().flex_1().min_w_0().line_clamp(2).child(n))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .gap(px(8.0))
                            .child(
                                self.render_primary_btn(
                                    "update-install-btn",
                                    if busy { "Downloading…" } else { "Update now" },
                                    None,
                                )
                                .flex_1()
                                .justify_center()
                                .when(busy, |d| d.opacity(0.6))
                                .on_click(cx.listener(|this, _ev, _win, cx| this.install_available_update(cx))),
                            )
                            .child(
                                self.render_secondary_btn("update-later-btn", "Later", None)
                                    .on_click(cx.listener(move |this, _ev, _win, cx| later(this, cx))),
                            ),
                    ),
            )
            .with_spring(
                ElementId::Name(format!("upd-pop-{rev}").into()),
                motion::lively(1.0).from(0.0),
                |el, x| el.opacity(x.clamp(0.0, 1.0)).bottom(px(112.0 - (1.0 - x) * 30.0)),
            )
    }

    /// Follows the pointer for the whole window. Element listeners stay silent under the dock and
    /// the popovers, which would leave a slider stuck to a pointer that has let go.
    fn pointer_watch(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let view = cx.entity();
        gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let on_move = view.clone();
                window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        on_move.update(cx, |this, cx| {
                            if ev.pressed_button == Some(MouseButton::Left) {
                                this.drag_slider(ev.position, cx);
                            } else {
                                this.release_sliders(cx);
                                this.leave_sliders(ev.position, cx);
                            }
                        });
                    }
                });
                let on_up = view.clone();
                window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                    if phase == gpui::DispatchPhase::Capture && ev.button == MouseButton::Left {
                        on_up.update(cx, |this, cx| this.release_sliders(cx));
                    }
                });
                // Any click leaves the current text field; a click on a field focuses it right after.
                window.on_mouse_event(move |_: &MouseDownEvent, phase, window, cx| {
                    if phase == gpui::DispatchPhase::Capture {
                        let focus = view.read(cx).focus_handle.clone();
                        window.focus(&focus, cx);
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn drag_slider(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        if self.seeking {
            self.seek_from_mouse_x(at.x, cx);
        }
        if self.dragging_volume {
            self.volume_from_mouse_x(at.x, cx);
        }
        if self.dragging_speed {
            self.speed_from_mouse_x(at.x, cx);
        }
        if self.dragging_pitch {
            self.pitch_from_mouse_x(at.x, cx);
        }
        if let Some(band) = self.dragging_eq_band {
            self.eq_band_from_mouse_y(band, at.y, cx);
        }
    }

    /// Same reason: a slider the pointer has left goes back to its thin shape.
    fn leave_sliders(&mut self, at: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let over = |b: Option<Bounds<Pixels>>| b.is_some_and(|b| b.contains(&at));
        let (seek, vol) = (self.seek_hover && over(self.seek_bounds), self.vol_hover && over(self.volume_bounds));
        if (seek, vol) != (self.seek_hover, self.vol_hover) {
            (self.seek_hover, self.vol_hover) = (seek, vol);
            cx.notify();
        }
    }

    fn holds_slider(&self) -> bool {
        self.seeking
            || self.dragging_volume
            || self.dragging_speed
            || self.dragging_pitch
            || self.dragging_eq_band.is_some()
    }

    fn release_sliders(&mut self, cx: &mut Context<Self>) {
        if self.holds_slider() {
            self.seeking = false;
            self.dragging_volume = false;
            self.dragging_speed = false;
            self.dragging_pitch = false;
            self.dragging_eq_band = None;
            cx.notify();
        }
    }

    fn render_current_page(&self, cx: &mut Context<Self>) -> gpui::AnyElement {
        match self.visible_page() {
            Page::Home | Page::Settings => self.render_home_page(cx).into_any_element(),
            Page::Mix(n) => self.render_mix_page(*n, cx),
            Page::Search => self.render_search_page(cx).into_any_element(),
            Page::Artist(_) => self.render_artist_page(cx).into_any_element(),
            Page::Album(_) => self.render_collection_page(true, cx).into_any_element(),
            Page::ExternalPlaylist(_) => self.render_collection_page(false, cx).into_any_element(),
            Page::Library => self.render_library_page(cx).into_any_element(),
            Page::LikedSongs => self.render_liked_songs_page(cx).into_any_element(),
            Page::CachedSongs => self.render_cached_songs_page(cx).into_any_element(),
            Page::Playlist(_) => self.render_playlist_page(cx).into_any_element(),
            Page::Import => self.render_import_page(cx).into_any_element(),
            Page::Wrapped => self.render_wrapped_page(cx).into_any_element(),
        }
    }
}
