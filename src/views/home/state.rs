use super::*;

impl HomeView {
    // ─── Navigation ─────────────────────────────────────────────────────────────

    pub(super) fn has_syllable_lyrics(&self) -> bool {
        visual_lyrics::has_syllable_lyrics(self.current_lyrics.as_ref())
    }

    pub(super) fn sleep_remaining_secs(&self) -> Option<u64> {
        let deadline = self.sleep_timer_until?;
        let now = Instant::now();
        if now >= deadline {
            Some(0)
        } else {
            Some(deadline.duration_since(now).as_secs() + 1)
        }
    }

    pub(super) fn has_active_sleep_timer(&self) -> bool {
        self.sleep_timer_until.is_some() || self.sleep_end_of_track
    }

    pub(super) fn set_sleep_timer_mins(&mut self, mins: u64, cx: &mut Context<Self>) {
        self.sleep_end_of_track = false;
        self.sleep_timer_until = Some(Instant::now() + Duration::from_secs(mins * 60));
        self.sleep_last_displayed_sec = mins * 60;
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        self.show_toast(format!("Sleeper set for {mins} min"), false, cx);
        cx.notify();
    }

    pub(super) fn adjust_sleep_timer_mins(&mut self, delta_mins: i64, cx: &mut Context<Self>) {
        let cur_secs = self.sleep_remaining_secs().unwrap_or(0) as i64;
        let next_secs = (cur_secs + delta_mins * 60).clamp(60, 4 * 3600) as u64;
        self.sleep_end_of_track = false;
        self.sleep_timer_until = Some(Instant::now() + Duration::from_secs(next_secs));
        self.sleep_last_displayed_sec = next_secs;
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        cx.notify();
    }

    pub(super) fn set_sleep_end_of_track(&mut self, cx: &mut Context<Self>) {
        self.sleep_timer_until = None;
        self.sleep_end_of_track = true;
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        self.show_toast("Sleeper: pausing after current track", false, cx);
        cx.notify();
    }

    pub(super) fn cancel_sleep_timer(&mut self, cx: &mut Context<Self>) {
        self.sleep_timer_until = None;
        self.sleep_end_of_track = false;
        self.sleep_last_displayed_sec = 0;
        self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        self.show_toast("Sleeper turned off", false, cx);
        cx.notify();
    }

    pub(super) fn set_dark_mode(&mut self, dark: bool, cx: &mut Context<Self>) {
        if crate::theme::is_dark_mode() == dark {
            return;
        }
        crate::theme::set_dark_mode(dark);
        self.sync_window_chrome_for_lyrics(cx);
        cx.notify();
    }

    pub(super) fn set_accent_rgb(&mut self, rgb_hex: u32, cx: &mut Context<Self>) {
        if crate::theme::current_accent_rgb() == (rgb_hex & 0xFFFFFF) {
            return;
        }
        crate::theme::set_accent_rgb(rgb_hex);
        cx.notify();
    }

    pub(super) fn check_for_updates(&mut self, manual: bool, cx: &mut Context<Self>) {
        if self.update_checking {
            return;
        }
        self.update_checking = true;
        if manual {
            self.update_dismissed = false;
            cx.notify();
        }
        let task = cx
            .background_executor()
            .spawn(async move { crate::updater::check_for_update() });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.update_checking = false;
                match res {
                    Ok(Some(info)) => {
                        view.available_update = Some(info);
                        view.update_dismissed = false;
                        view.update_anim_rev = view.update_anim_rev.wrapping_add(1);
                    }
                    Ok(None) => {
                        if manual {
                            view.show_toast(
                                format!(
                                    "You're up to date (v{})",
                                    crate::updater::CURRENT_VERSION
                                ),
                                false,
                                cx,
                            );
                        }
                    }
                    Err(e) => {
                        if manual {
                            view.show_toast(e, true, cx);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn install_available_update(&mut self, cx: &mut Context<Self>) {
        if self.update_downloading {
            return;
        }
        let Some(info) = self.available_update.clone() else {
            return;
        };
        self.update_downloading = true;
        self.show_toast(format!("Downloading Loom v{}...", info.version), false, cx);
        cx.notify();

        let task = cx
            .background_executor()
            .spawn(async move { crate::updater::download_and_launch_installer(&info) });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                view.update_downloading = false;
                match res {
                    Ok(_) => {
                        view.show_toast("Launching installer...", false, cx);
                        cx.quit();
                    }
                    Err(e) => {
                        view.show_toast(e, true, cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    pub(super) fn my_connect_device_id(&self) -> Option<&str> {
        self.connect_client.as_ref().map(|c| c.device_id.as_str())
    }

    pub(super) fn my_connect_device_name(&self) -> String {
        self.connect_client
            .as_ref()
            .map(|c| c.device_name.clone())
            .unwrap_or_else(|| "Windows • Loom Desktop".to_string())
    }

    pub(super) fn toggle_connect_picker(&mut self, cx: &mut Context<Self>) {
        self.connect_picker_open = !self.connect_picker_open;
        if self.connect_picker_open {
            self.tray_open = false;
            self.connect_picker_rev = self.connect_picker_rev.wrapping_add(1);
            self.refresh_connect_devices(cx);
        }
        cx.notify();
    }

    pub(super) fn remote_target_device_name(&self) -> Option<String> {
        let tid = self.remote_target_id.as_deref()?;
        self.connect_devices
            .iter()
            .find(|d| d.device_id == tid)
            .map(|d| d.device_name.clone())
            .or_else(|| Some("Another device".to_string()))
    }

    pub(super) fn broadcast_connect_state(&mut self) {
        // Never overwrite the active remote device's state while we are only acting as a remote controller!
        if self.remote_target_id.is_some() {
            return;
        }
        let Some(client) = &self.connect_client else {
            return;
        };
        let duration_ms = self
            .current_track
            .as_ref()
            .map(|t| t.duration_ms)
            .unwrap_or(0);
        let state = crate::connect::ConnectPlaybackState {
            track: self.current_track.clone(),
            is_playing: self.is_playing,
            position_ms: self.position_ms,
            duration_ms,
            volume: if self.muted { 0.0 } else { self.volume },
            shuffle: self.shuffle,
            repeat: self.repeat,
        };
        client.send_state_sync(&state);
        self.last_connect_sync = Instant::now();
    }

    pub(super) fn select_connect_device(
        &mut self,
        target_device_id: String,
        cx: &mut Context<Self>,
    ) {
        let my_id = self.my_connect_device_id().map(String::from);
        let is_me = my_id.as_deref() == Some(target_device_id.as_str());
        self.connect_picker_open = false;

        if is_me {
            // Pull playback back to THIS PC!
            let was_remote = self.remote_target_id.is_some();
            self.remote_target_id = None;
            let token = self.token.clone();
            let target_c = target_device_id.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = crate::connect::transfer_playback_rest(&token, &target_c, true);
                })
                .detach();

            if was_remote {
                let resume_track = self
                    .remote_playback
                    .as_ref()
                    .and_then(|rp| rp.track.clone())
                    .or_else(|| self.current_track.clone());
                let resume_pos = self
                    .remote_playback
                    .as_ref()
                    .map(|rp| rp.position_ms)
                    .unwrap_or(self.position_ms);
                if let Some(tr) = resume_track {
                    let same_loaded = self.audio.has_track()
                        && self.current_track.as_ref().map(|c| c.id.as_str())
                            == Some(tr.id.as_str());
                    if same_loaded {
                        self.audio.seek(resume_pos);
                        self.position_ms = resume_pos;
                        self.display_pos_ms = resume_pos as f64;
                        self.audio.play();
                        self.is_playing = true;
                        self.last_tick = Instant::now();
                        self.sync_system_media();
                        self.broadcast_connect_state();
                    } else {
                        self.pending_seek_after_load_ms = Some(resume_pos);
                        self.play_track_local(tr, None, cx);
                    }
                    self.show_toast("Listening on this PC", false, cx);
                }
            }
            cx.notify();
            return;
        }

        // Switching playback TO another device (e.g. Android phone)!
        let outgoing_track = self.current_track.clone();
        let outgoing_pos = self.position_ms;
        let outgoing_queue: Vec<ApiTrack> = self.queue.iter().take(25).cloned().collect();
        let target_name = self
            .connect_devices
            .iter()
            .find(|d| d.device_id == target_device_id)
            .map(|d| d.device_name.clone())
            .unwrap_or_else(|| "device".to_string());

        // 1. Pause local audio immediately
        if self.is_playing {
            self.audio.pause();
            self.is_playing = false;
            self.sync_system_media();
        }

        // 2. Enter Remote Controller Mode for target_device_id
        self.remote_target_id = Some(target_device_id.clone());

        // 3. Push our current track + exact position + queue directly via WS command so target streams it immediately!
        if let Some(tr) = outgoing_track {
            self.send_connect_command(
                &target_device_id,
                "play_track",
                serde_json::json!({
                    "track": tr,
                    "queue": outgoing_queue,
                    "positionMs": outgoing_pos,
                    "play": true,
                }),
            );
            self.is_playing = true;
        }

        // 4. Notify server to mark target as active device across all sessions
        let token = self.token.clone();
        let target_c = target_device_id.clone();
        cx.background_executor()
            .spawn(async move {
                let _ = crate::connect::transfer_playback_rest(&token, &target_c, true);
            })
            .detach();

        self.show_toast(format!("Listening on {target_name}"), false, cx);
        cx.notify();
    }

    pub(super) fn send_connect_command(
        &self,
        target_device_id: &str,
        command: &str,
        payload: serde_json::Value,
    ) {
        if let Some(client) = &self.connect_client {
            client.send_command(target_device_id, command, payload);
        }
    }

    pub(super) fn refresh_connect_devices(&mut self, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let task = cx
            .background_executor()
            .spawn(async move { api::fetch_connect_devices(&token) });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                if let Ok(devs) = res {
                    view.connect_devices = devs;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(super) fn poll_connect_events(&mut self, cx: &mut Context<Self>) -> bool {
        let events = self
            .connect_client
            .as_ref()
            .map(|c| c.poll_events())
            .unwrap_or_default();
        if events.is_empty() {
            return false;
        }
        let my_id = self.my_connect_device_id().map(String::from);
        for ev in events {
            match ev {
                crate::connect::ConnectEvent::Connected => {
                    self.connect_online = true;
                    if self.current_track.is_some() {
                        self.broadcast_connect_state();
                    }
                }
                crate::connect::ConnectEvent::Disconnected => {
                    self.connect_online = false;
                }
                crate::connect::ConnectEvent::DevicesUpdated(devs) => {
                    if let Some(tid) = self.remote_target_id.clone() {
                        if !devs.iter().any(|d| d.device_id == tid) {
                            self.remote_target_id = None;
                            self.is_playing = false;
                            self.show_toast("Remote device disconnected", false, cx);
                        }
                    }
                    self.connect_devices = devs;
                }
                crate::connect::ConnectEvent::StateSync {
                    from_device_id,
                    state,
                } => {
                    if let Some(t) = &state.track {
                        if let Some(u) = &t.cover_url {
                            self.ensure_image_loaded(u, false, cx);
                        }
                    }
                    // If we are controlling this device, mirror its live track, progress, and play state!
                    if self.remote_target_id.as_deref() == Some(from_device_id.as_str()) {
                        if let Some(rem_track) = state.track.clone() {
                            let track_changed = self
                                .current_track
                                .as_ref()
                                .map(|c| c.id != rem_track.id)
                                .unwrap_or(true);
                            if track_changed {
                                if let Some(u) = &rem_track.cover_url {
                                    self.ensure_image_loaded(u, true, cx);
                                }
                                self.current_track = Some(rem_track.clone());
                                self.fetch_lyrics_for(&rem_track, cx);
                            }
                        }
                        self.is_playing = state.is_playing;
                        if !self.seeking {
                            self.position_ms = state.position_ms;
                            self.display_pos_ms = state.position_ms as f64;
                        }
                        self.shuffle = state.shuffle;
                        self.repeat = state.repeat;
                        self.last_tick = Instant::now();
                    }
                    self.remote_playback = Some(state);
                }
                crate::connect::ConnectEvent::TransferPlayback {
                    target_device_id,
                    play,
                    devices,
                } => {
                    self.connect_devices = devices;
                    if my_id.as_deref() == Some(target_device_id.as_str()) {
                        self.remote_target_id = None;
                        // If we aren't already loading a transferred track, resume from remote_playback
                        if !self.audio_loading {
                            if let Some(rp) = self.remote_playback.clone() {
                                if let Some(remote_track) = rp.track {
                                    let same_track = self
                                        .current_track
                                        .as_ref()
                                        .map(|c| c.id == remote_track.id)
                                        .unwrap_or(false);
                                    if same_track && self.audio.has_track() {
                                        self.position_ms = rp.position_ms;
                                        self.display_pos_ms = rp.position_ms as f64;
                                        self.audio.seek(rp.position_ms);
                                        if play && !self.is_playing {
                                            self.audio.play();
                                            self.is_playing = true;
                                            self.last_tick = Instant::now();
                                            self.sync_system_media();
                                        }
                                        self.broadcast_connect_state();
                                    } else {
                                        self.pending_seek_after_load_ms = Some(rp.position_ms);
                                        self.play_track_local(remote_track, None, cx);
                                    }
                                    self.show_toast("Playback transferred here", false, cx);
                                } else if play && !self.is_playing {
                                    self.toggle_play_pause(cx);
                                }
                            } else if play && !self.is_playing {
                                self.toggle_play_pause(cx);
                            }
                        }
                    } else {
                        // Playback moved to another device: pause local audio & follow that device as remote controller!
                        if self.is_playing && self.audio.has_track() {
                            self.audio.pause();
                            self.is_playing = false;
                            self.sync_system_media();
                        }
                        self.remote_target_id = Some(target_device_id);
                    }
                }
                crate::connect::ConnectEvent::Command { command, payload } => {
                    match command.as_str() {
                        "play_track" => {
                            self.remote_target_id = None;
                            if let Some(track_val) = payload.get("track") {
                                if let Ok(track) =
                                    serde_json::from_value::<ApiTrack>(track_val.clone())
                                {
                                    let new_q = payload.get("queue").and_then(|qv| {
                                        serde_json::from_value::<Vec<ApiTrack>>(qv.clone()).ok()
                                    });
                                    let pos_ms = payload
                                        .get("positionMs")
                                        .and_then(|v| v.as_u64())
                                        .unwrap_or(0);
                                    self.pending_seek_after_load_ms =
                                        if pos_ms > 1200 { Some(pos_ms) } else { None };
                                    self.play_track_local(track, new_q, cx);
                                }
                            }
                        }
                        "play" => {
                            self.remote_target_id = None;
                            if !self.is_playing {
                                self.toggle_play_pause(cx);
                            }
                        }
                        "pause" => {
                            if self.is_playing {
                                self.audio.pause();
                                self.is_playing = false;
                                self.sync_system_media();
                                self.broadcast_connect_state();
                            }
                        }
                        "next" => {
                            self.remote_target_id = None;
                            self.play_next(cx);
                        }
                        "prev" => {
                            self.remote_target_id = None;
                            self.play_prev(cx);
                        }
                        "seek" => {
                            if let Some(ms) = payload.get("positionMs").and_then(|v| v.as_u64()) {
                                self.position_ms = ms;
                                self.display_pos_ms = ms as f64;
                                self.lyrics_wave_line = None;
                                self.audio.seek(ms);
                                self.last_tick = Instant::now();
                                self.broadcast_connect_state();
                            }
                        }
                        "volume" => {
                            if let Some(v) = payload.get("volume").and_then(|v| v.as_f64()) {
                                let clamped = (v as f32).clamp(0.0, 1.0);
                                self.volume = clamped;
                                self.muted = clamped <= 0.005;
                                self.audio.set_volume(if self.muted { 0.0 } else { clamped });
                                self.broadcast_connect_state();
                            }
                        }
                        "shuffle" => {
                            self.shuffle = payload
                                .get("enabled")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(!self.shuffle);
                            self.broadcast_connect_state();
                        }
                        "repeat" => {
                            self.repeat = payload
                                .get("enabled")
                                .and_then(|v| v.as_bool())
                                .unwrap_or(!self.repeat);
                            self.broadcast_connect_state();
                        }
                        _ => {}
                    }
                }
            }
        }
        true
    }

    pub(super) fn sync_window_chrome_for_lyrics(&self, cx: &mut Context<Self>) {
        let dark_chrome = if self.visual_open {
            !self.visual_lyrics_mode.is_light_canvas()
        } else if self.lyrics_open {
            true
        } else {
            crate::theme::is_dark_mode()
        };
        self.window_chrome
            .update(cx, |wc, cx| wc.set_dark(dark_chrome, cx));
    }

    pub(super) fn set_lyrics_open(&mut self, open: bool, cx: &mut Context<Self>) {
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

    pub(super) fn set_visual_open(&mut self, open: bool, cx: &mut Context<Self>) {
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

    pub(super) fn open_visual_lyrics_mode(&mut self, mode: VisualLyricsMode, cx: &mut Context<Self>) {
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

    pub(super) fn navigate(&mut self, target: Page, cx: &mut Context<Self>) {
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

    pub(super) fn go_back(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn go_forward(&mut self, cx: &mut Context<Self>) {
        if self.nav_pos + 1 < self.nav_history.len() {
            self.nav_pos += 1;
            let target = self.nav_history[self.nav_pos].clone();
            self.apply_page(target, cx);
        }
    }

    pub(super) fn apply_page(&mut self, target: Page, cx: &mut Context<Self>) {
        self.page = target.clone();
        // The settings window opens over a page that stays as it is.
        let under = self.visible_page().clone();
        if self.shown_page.as_ref() != Some(&under) {
            self.shown_page = Some(under);
            self.page_anim_rev = self.page_anim_rev.wrapping_add(1);
            self.hover_card = None;
        }
        self.playlist_search_input.update(cx, |i, cx| i.clear(cx));
        match target {
            Page::Home => self.refresh_daily(cx),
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
            Page::LikedSongs => self.hear_source("liked".into(), cx),
            _ => {}
        }
        cx.notify();
    }

    // ─── Data & Image Loading ───────────────────────────────────────────────────

    pub(super) fn sync_settings_inputs(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn ensure_user_avatar_loaded(&mut self, cx: &mut Context<Self>) {
        if let Some(url) = self.user.avatar_url.clone() {
            self.ensure_image_loaded(&url, false, cx);
        }
    }

    pub(super) fn ensure_image_loaded(&mut self, url: &str, build_ambient: bool, cx: &mut Context<Self>) {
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
        let failed_url = url_owned.clone();
        let task = cx.background_executor().spawn(async move {
            let (format, bytes) = api::fetch_remote_image(&url_owned)?;
            let ambient = if build_ambient {
                api::build_ambient_backdrop(&bytes)
            } else {
                None
            };
            let mips = crate::art::build_mips(&bytes);
            Ok::<_, String>((url_owned, format, bytes, ambient, mips))
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok((url_key, format, bytes, ambient_opt, mips)) => {
                    view.image_inflight.remove(&url_key);
                    let image = Arc::new(Image::from_bytes(format, bytes));
                    crate::art::store_mips(image.id(), mips);
                    view.image_cache.insert(url_key.clone(), image);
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
                // Free to be asked for again, once back online for example.
                Err(_) => {
                    view.image_inflight.remove(&failed_url);
                }
            });
        })
        .detach();
    }

    pub(super) fn preload_track_covers(&mut self, tracks: &[ApiTrack], cx: &mut Context<Self>) {
        for t in tracks {
            if let Some(url) = &t.cover_url {
                self.ensure_image_loaded(url, false, cx);
            }
        }
    }

    pub(super) fn dedup_tracks(tracks: Vec<ApiTrack>) -> Vec<ApiTrack> {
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

    fn preload_playlist_covers(&mut self, cx: &mut Context<Self>) {
        let mut urls: Vec<String> = self.playlists.iter().filter_map(|p| p.cover_url.clone()).collect();
        urls.extend(self.playlist_covers.values().flatten().cloned());
        for u in urls {
            self.ensure_image_loaded(&u, false, cx);
        }
    }

    fn preload_home_covers(&mut self, cx: &mut Context<Self>) {
        for list in [self.recommendations.clone(), self.recent_tracks.clone(), self.liked_tracks.clone()] {
            self.preload_track_covers(&list, cx);
        }
    }

    /// Shows the app as it was left, before any answer from the network.
    pub(super) fn restore_home(&mut self, cx: &mut Context<Self>) {
        self.sync_cached(cx);
        let home = crate::mixes::load_home();
        if home.user.as_ref().map(|u| &u.id) != Some(&self.user.id) {
            return;
        }
        self.playlists = home.playlists;
        self.playlist_covers = home.playlist_covers;
        self.playlist_counts = home.playlist_counts;
        self.playlist_tracks = home.playlist_tracks;
        self.liked_ids = home.liked.iter().map(|t| t.id.clone()).collect();
        self.liked_tracks = home.liked;
        self.recent_tracks = Self::dedup_tracks(home.history.clone());
        self.recent_tracks.truncate(50);
        self.play_history = home.history;
        self.recommendations = home.recommendations;
        self.queue = home.queue;
        self.taste_log = crate::mixes::load_log(&self.user.id);
        self.mixing.settings = crate::mixes::load_mixing(&self.user.id);
        self.daily = crate::mixes::load_daily(&self.user.id);
        if let Some(track) = home.current {
            if let Some(url) = &track.cover_url {
                self.ensure_image_loaded(url, true, cx);
            }
            self.fetch_lyrics_for(&track, cx);
            self.current_track = Some(track);
        }
        self.preload_playlist_covers(cx);
        self.preload_home_covers(cx);
        self.refresh_picks(cx);
    }

    pub(super) fn save_home(&self, cx: &mut Context<Self>) {
        let home = crate::mixes::HomeSnapshot {
            user: Some(self.user.clone()),
            playlists: self.playlists.clone(),
            playlist_covers: self.playlist_covers.clone(),
            playlist_counts: self.playlist_counts.clone(),
            playlist_tracks: self.playlist_tracks.clone(),
            liked: self.liked_tracks.clone(),
            history: self.play_history.clone(),
            recommendations: self.recommendations.clone(),
            current: self.current_track.clone(),
            queue: self.queue.iter().take(200).cloned().collect(),
        };
        cx.background_executor().spawn(async move { crate::mixes::save_home(&home) }).detach();
    }

    // ─── Songs Kept On This Computer ────────────────────────────────────────────

    pub(super) fn sync_cached(&mut self, cx: &mut Context<Self>) {
        let rev = audio_cache::revision();
        if rev == self.cached_rev {
            return;
        }
        self.cached_rev = rev;
        self.cached_tracks = audio_cache::tracks();
        self.cached_bytes = audio_cache::used_bytes();
        // Also saves the covers, for when there is no connection.
        self.preload_track_covers(&self.cached_tracks.clone(), cx);
        cx.notify();
    }

    fn load_in_background(&self, track: ApiTrack, cx: &mut Context<Self>) -> gpui::Task<bool> {
        let (token, quality) = (self.token.clone(), self.settings_audio_quality.clone());
        let vid = self.known_video(&track.id);
        cx.background_executor()
            .spawn(async move { audio_cache::contains(&track.id) || audio_cache::load(&token, &track, vid, &quality).is_ok() })
    }

    pub(super) fn known_video(&self, id: &str) -> Option<String> {
        self.video_id_cache.get(id).cloned().or_else(|| id.strip_prefix("yt:").map(String::from))
    }

    /// Downloads the two songs that come next while the current one plays: skipping is instant.
    pub(super) fn load_next_ahead(&mut self, cx: &mut Context<Self>) {
        if self.remote_target_id.is_some() || self.repeat {
            return;
        }
        let Some(next) = self.next_track() else { return };
        let after = self
            .queue
            .iter()
            .position(|t| t.id == next.id)
            .and_then(|i| self.queue.get(i + 1))
            .filter(|_| !self.shuffle)
            .cloned();
        let req_id = self.play_request_id;
        cx.spawn(async move |this, cx| {
            for track in std::iter::once(next).chain(after) {
                let Ok(Some(job)) = this.update(cx, |view, cx| {
                    (view.play_request_id == req_id).then(|| view.load_in_background(track, cx))
                }) else {
                    return;
                };
                job.await;
                let _ = this.update(cx, |view, cx| view.sync_cached(cx));
            }
        })
        .detach();
    }

    /// Quietly saves the songs most likely to be played next: quick picks, the start of each mix,
    /// the latest likes. One at a time, and never while a song is being waited for.
    pub(super) fn start_saving_ahead(&mut self, cx: &mut Context<Self>) {
        if self.saving_ahead {
            return;
        }
        self.saving_ahead = true;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            let wanted = this.update(cx, |view, _| {
                let picks = view.picks.iter().map(|p| p.track.clone());
                let mixes = view.daily.mixes.iter().flat_map(|m| m.tracks.iter().take(4).cloned());
                let liked = view.liked_tracks.iter().take(15).cloned();
                let mut list = Self::dedup_tracks(picks.chain(mixes).chain(liked).collect());
                list.retain(|t| !audio_cache::contains(&t.id));
                list.truncate(30);
                list
            });
            for track in wanted.unwrap_or_default() {
                while this.update(cx, |view, _| view.audio_loading).unwrap_or(false) {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                }
                if !audio_cache::has_room_ahead() {
                    break;
                }
                let Ok(job) = this.update(cx, |view, cx| view.load_in_background(track, cx)) else { return };
                job.await;
                let _ = this.update(cx, |view, cx| view.sync_cached(cx));
                cx.background_executor().timer(Duration::from_millis(2500)).await;
            }
            let _ = this.update(cx, |view, _| view.saving_ahead = false);
        })
        .detach();
    }

    pub(super) fn load_initial_data(&mut self, cx: &mut Context<Self>) {
        let token = self.token.clone();
        self.taste_log = crate::mixes::load_log(&self.user.id);
        self.mixing.settings = crate::mixes::load_mixing(&self.user.id);
        self.daily = crate::mixes::load_daily(&self.user.id);
        self.mixes_tried = None;
        let task = cx.background_executor().spawn(async move {
            // All at once. What fails stays as it was on screen.
            let (playlists, likes, history, recs, accounts, devices) = std::thread::scope(|s| {
                let playlists = s.spawn(|| api::fetch_playlists(&token).ok());
                let likes = s.spawn(|| api::fetch_likes(&token).ok());
                let history = s.spawn(|| api::fetch_history(&token).ok());
                let recs = s.spawn(|| api::fetch_recommendations(&token).ok());
                let accounts = s.spawn(|| api::fetch_oauth_accounts(&token).unwrap_or_default());
                let devices = s.spawn(|| api::fetch_connect_devices(&token).unwrap_or_default());
                (
                    playlists.join().ok().flatten(),
                    likes.join().ok().flatten(),
                    history.join().ok().flatten(),
                    recs.join().ok().flatten(),
                    accounts.join().unwrap_or_default(),
                    devices.join().unwrap_or_default(),
                )
            });

            // Preload first 4 unique cover URLs + track counts for every playlist (Spotify-style 2×2 mosaics!)
            let mut pl_covers_map: HashMap<String, Vec<String>> = HashMap::new();
            let mut pl_counts_map: HashMap<String, usize> = HashMap::new();
            let mut pl_tracks: Vec<ApiTrack> = Vec::new();
            let details: Vec<_> = std::thread::scope(|scope| {
                let jobs: Vec<_> = playlists
                    .iter()
                    .flatten()
                    .take(12)
                    .map(|pl| {
                        let token = &token;
                        (pl, scope.spawn(move || api::fetch_playlist_detail(token, &pl.id)))
                    })
                    .collect();
                jobs.into_iter().filter_map(|(pl, job)| Some((pl, job.join().ok()?.ok()?))).collect()
            });
            for (pl, (_, items)) in details {
                pl_tracks.extend(items.iter().map(|i| i.track.clone()));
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

            (
                playlists,
                pl_covers_map,
                pl_counts_map,
                likes,
                history,
                recs,
                pl_tracks,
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
                pl_tracks,
                accounts,
                devices,
            ) = task.await;
            let _ = this.update(cx, |view, cx| {
                if let Some(playlists) = playlists {
                    view.playlists = playlists;
                    view.playlist_tracks = pl_tracks;
                }
                // Merged: a playlist whose details did not load keeps its cover.
                view.playlist_covers.extend(pl_covers_map);
                view.playlist_counts.extend(pl_counts_map);
                view.preload_playlist_covers(cx);

                if likes.is_some() {
                    view.liked_ids.clear();
                    view.liked_tracks.clear();
                }
                for like in likes.unwrap_or_default() {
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

                crate::mix_store::arrange(&mut view.liked_tracks, &view.mixing.settings.liked_order, true, |t| &t.id);

                // Deduplicate Recently Played so the same song never repeats 150 times!
                if let Some(history) = history {
                    // A song started while this was loading is not in the answer yet.
                    let playing = view.current_track.clone().filter(|_| view.is_playing);
                    view.recent_tracks = Self::dedup_tracks(playing.into_iter().chain(history.iter().cloned()).collect());
                    view.recent_tracks.truncate(50);
                    view.play_history = history;
                }
                if let Some(recs) = recs {
                    view.recommendations = Self::dedup_tracks(recs);
                }
                view.oauth_accounts = accounts;
                view.connect_devices = devices;

                view.preload_home_covers(cx);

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
                view.refresh_picks(cx);
                view.refresh_daily(cx);
                view.save_home(cx);
                view.start_saving_ahead(cx);
                cx.emit(HomeViewEvent::InitialDataLoaded);
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn lyrics_metrics(&self) -> LyricsMetrics {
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

    pub(super) fn estimate_line_heights(lyrics: &ApiLyrics, m: LyricsMetrics) -> Vec<f32> {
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

    pub(super) fn compute_target_wave_pos(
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

    pub(super) fn step_lyrics_physics(&mut self, dt_s: f32) {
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

    pub(super) fn start_playback_ticker(&mut self, cx: &mut Context<Self>) {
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
                let real_s = now.duration_since(view.last_tick).as_secs_f32().min(2.0);
                view.count_listening(real_s, cx);
                view.last_tick = now;

                if view.lyrics_open || view.visual_open || view.is_playing {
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

                view.step_mix(cx);
                view.sync_discord(false);
                // The system may have kept the release of the button to itself.
                if view.holds_slider() && !mouse_button_down() {
                    view.release_sliders(cx);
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
                    if view.sleep_end_of_track {
                        view.sleep_end_of_track = false;
                        view.position_ms = 0;
                        view.display_pos_ms = 0.0;
                        view.is_playing = false;
                        view.sync_system_media();
                        view.broadcast_connect_state();
                        view.show_toast("Sleep timer ended — playback paused", false, cx);
                    } else if view.repeat {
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

                // Sleep Timer (Sleeper) gentle 5s volume fade-out & auto-pause
                if let Some(deadline) = view.sleep_timer_until {
                    let now_t = Instant::now();
                    if now_t >= deadline {
                        view.sleep_timer_until = None;
                        view.sleep_last_displayed_sec = 0;
                        if let Some(tid) = view.remote_target_id.clone() {
                            view.send_connect_command(&tid, "pause", serde_json::json!({}));
                            view.is_playing = false;
                        } else if view.is_playing {
                            view.audio.pause();
                            view.is_playing = false;
                            view.sync_system_media();
                            view.broadcast_connect_state();
                        }
                        view.audio
                            .set_volume(if view.muted { 0.0 } else { view.volume });
                        view.show_toast("Sleep timer ended — playback paused", false, cx);
                        cx.notify();
                    } else {
                        let rem = deadline.duration_since(now_t);
                        let rem_f = rem.as_secs_f32();
                        if rem_f <= 5.0 && view.is_playing && view.remote_target_id.is_none() {
                            let base_vol = if view.muted { 0.0 } else { view.volume };
                            view.audio.set_volume((base_vol * (rem_f / 5.0)).clamp(0.0, 1.0));
                        }
                        let rem_sec = rem.as_secs() + 1;
                        if view.tray_open && rem_sec != view.sleep_last_displayed_sec {
                            view.sleep_last_displayed_sec = rem_sec;
                            cx.notify();
                        }
                    }
                }

                let mut needs_redraw = view.lyrics_open || view.visual_open;
                if view.poll_connect_events(cx) {
                    needs_redraw = true;
                }
                if view.is_playing && !view.seeking && view.remote_target_id.is_some() {
                    // Smoothly advance mirrored progress bar while controlling a remote device!
                    let dur = view
                        .current_track
                        .as_ref()
                        .map(|t| t.duration_ms)
                        .unwrap_or(0);
                    view.display_pos_ms += dt_ms;
                    if dur > 0 && view.display_pos_ms > dur as f64 {
                        view.display_pos_ms = dur as f64;
                    }
                    view.position_ms = view.display_pos_ms.max(0.0) as u64;
                    needs_redraw = true;
                } else if view.is_playing && !view.seeking && view.audio.has_track() {
                    view.display_pos_ms += dt_ms * (view.fx_speed as f64);
                    let hw_ms = view.audio.position_ms() as f64;
                    let diff = hw_ms - view.display_pos_ms;
                    if diff.abs() > 140.0 {
                        view.display_pos_ms = hw_ms;
                    } else {
                        view.display_pos_ms += diff * 0.05;
                    }
                    view.position_ms = view.display_pos_ms.max(0.0) as u64;
                    if view.connect_online
                        && view.last_connect_sync.elapsed() >= Duration::from_millis(2000)
                    {
                        view.broadcast_connect_state();
                    }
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

    /// Tells Discord about the current song when something changed: song, pause, jump.
    pub(super) fn sync_discord(&mut self, force: bool) {
        let playing = self.current_track.clone().filter(|_| self.is_playing && crate::discord::enabled());
        let next = playing.map(|track| {
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
            crate::discord::Playing { track, started_ms: now.saturating_sub(self.position_ms) }
        });
        let same = match (&next, &self.discord_shown) {
            (None, None) => true,
            (Some(a), Some(b)) => a.track.id == b.track.id && a.started_ms.abs_diff(b.started_ms) < 3_000,
            _ => false,
        };
        if !same || force {
            self.discord_shown = next.clone();
            crate::discord::show(next);
        }
    }

    pub(super) fn show_toast(&mut self, msg: impl Into<String>, is_error: bool, cx: &mut Context<Self>) {
        let text = msg.into();
        self.toast = Some((text.clone(), is_error));
        self.toast_rev = self.toast_rev.wrapping_add(1);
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

    pub(super) fn load_wrapped(&mut self, period: &'static str, cx: &mut Context<Self>) {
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

    pub(super) fn run_search(&mut self, cx: &mut Context<Self>) {
        let query = self.search_input.read(cx).value().trim().to_string();
        if query.is_empty() {
            return;
        }
        self.run_search_query(query, cx);
    }

    pub(super) fn run_search_query(&mut self, query: String, cx: &mut Context<Self>) {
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
        let q_songs = q.clone();
        let task = cx.background_executor().spawn(async move {
            let t_rich = std::thread::spawn(move || youtube::search_rich_entities(&q_ent));
            let t_ytm_songs = std::thread::spawn(move || youtube::search_ytm_songs_meta(&q_songs));
            let mut songs = api::search_tracks(&token, &q);
            let ytm_songs = t_ytm_songs.join().unwrap_or_default();
            if let Ok(ref mut list) = songs {
                youtube::enrich_tracks_from_ytm(list, &ytm_songs);
            }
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
                    Ok(mut tracks) => {
                        for t in &mut tracks {
                            if t.artists.len() > 1 {
                                view.resolved_artists_cache
                                    .insert(t.id.clone(), t.artists.clone());
                            } else if let Some(cached) = view.resolved_artists_cache.get(&t.id) {
                                if cached.len() > t.artists.len() {
                                    t.artists = cached.clone();
                                }
                            }
                        }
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

    pub(super) fn open_artist(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::Artist(browse_id), cx);
    }

    pub(super) fn open_artist_by_name(&mut self, name: String, cx: &mut Context<Self>) {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return;
        }
        self.navigate(Page::Artist(format!("name:{trimmed}")), cx);
    }

    pub(super) fn open_album(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::Album(browse_id), cx);
    }

    pub(super) fn open_external_playlist(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::ExternalPlaylist(browse_id), cx);
    }

    pub(super) fn fetch_artist_detail(&mut self, browse_id: String, cx: &mut Context<Self>) {
        self.artist_loading = true;
        self.active_artist = None;
        cx.notify();

        let token = self.token.clone();
        let task = cx.background_executor().spawn(async move {
            let mut detail = if let Some(name) = browse_id.strip_prefix("name:") {
                youtube::fetch_artist_by_name(name)?
            } else {
                youtube::fetch_artist_detail(&browse_id)?
            };
            // Merge Loom catalog tracks (Deezer/iTunes) so Music-Premium-only songs hidden from YTM
            // (e.g. Nekfeu "Elle pleut", PNL "La misère est si belle" / "Menace") still appear on the artist page!
            if !detail.name.trim().is_empty() {
                if let Ok(cat_tracks) = api::search_tracks(&token, &detail.name) {
                    let artist_low = detail.name.to_lowercase();
                    let norm = |s: &str| -> String {
                        s.to_lowercase()
                            .split('(')
                            .next()
                            .unwrap_or("")
                            .split('[')
                            .next()
                            .unwrap_or("")
                            .chars()
                            .filter(|c| c.is_alphanumeric())
                            .collect()
                    };
                    let mut seen_titles: std::collections::HashSet<String> = detail
                        .top_songs
                        .iter()
                        .map(|(_, t)| norm(&t.title))
                        .collect();
                    for ct in cat_tracks {
                        let matches_artist = ct.artists.iter().any(|a| {
                            let al = a.to_lowercase();
                            al == artist_low || al.contains(&artist_low) || artist_low.contains(&al)
                        });
                        if !matches_artist {
                            continue;
                        }
                        let nt = norm(&ct.title);
                        if !nt.is_empty() && seen_titles.insert(nt) {
                            detail.top_songs.push((String::new(), ct));
                        }
                    }
                }
            }
            Ok::<_, String>(detail)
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
                            if !vid.is_empty() {
                                view.video_id_cache.insert(t.id.clone(), vid.clone());
                            }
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

    pub(super) fn fetch_collection_detail(&mut self, browse_id: String, cx: &mut Context<Self>) {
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

    pub(super) fn browse_genre(&mut self, genre: String, cx: &mut Context<Self>) {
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

    pub(super) fn open_playlist(&mut self, playlist_id: String, cx: &mut Context<Self>) {
        self.navigate(Page::Playlist(playlist_id), cx);
    }

    pub(super) fn fetch_playlist_contents(&mut self, playlist_id: String, cx: &mut Context<Self>) {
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
                    Ok((pl, mut items)) => {
                        view.keep_wanted_order(&pl.id, &mut items);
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
                        let source = pl.id.clone();
                        view.active_playlist = Some(pl);
                        view.active_playlist_items = items;
                        view.hear_source(source, cx);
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

    pub(super) fn create_playlist(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn delete_active_playlist(&mut self, playlist_id: String, cx: &mut Context<Self>) {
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

    pub(super) fn toggle_active_playlist_public(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn remove_item_from_active_playlist(&mut self, item_id: String, cx: &mut Context<Self>) {
        let Some(pl) = &self.active_playlist else {
            return;
        };
        let playlist_id = pl.id.clone();
        self.active_playlist_items.retain(|i| i.id != item_id);
        self.forget_in_orders(&item_id);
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
}

#[cfg(windows)]
fn mouse_button_down() -> bool {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetAsyncKeyState(key: i32) -> i16;
    }
    // Either physical button: left and right may be swapped in the system settings.
    unsafe { GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0 }
}

#[cfg(not(windows))]
fn mouse_button_down() -> bool {
    true
}
