use super::*;

impl HomeView {
    pub(super) fn open_track_menu(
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

    pub(super) fn close_context_menu(&mut self, cx: &mut Context<Self>) {
        if self.context_menu.is_some() {
            self.context_menu = None;
            cx.notify();
        }
    }

    pub(super) fn toggle_queue(&mut self, cx: &mut Context<Self>) {
        self.queue_open = !self.queue_open;
        if self.queue_open {
            self.queue_anim_rev = self.queue_anim_rev.wrapping_add(1);
        }
        cx.notify();
    }

    pub(super) fn queue_play_next(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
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

    pub(super) fn queue_add_end(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let title = track.title.clone();
        self.queue.push(track);
        self.show_toast(format!("Added \"{title}\" to queue"), false, cx);
        cx.notify();
    }

    pub(super) fn remove_from_queue(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx < self.queue.len() {
            self.queue.remove(idx);
            cx.notify();
        }
    }

    pub(super) fn clear_upcoming_queue(&mut self, cx: &mut Context<Self>) {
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
    pub(super) fn play_track_with_similar_queue(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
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

    pub(super) fn start_track_radio(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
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

    pub(super) fn play_shuffled(&mut self, tracks: Vec<ApiTrack>, cx: &mut Context<Self>) {
        if tracks.is_empty() {
            return;
        }
        self.shuffle = true;
        let salt = self.last_tick.elapsed().subsec_nanos() as usize;
        let start_idx = salt % tracks.len();
        let first = tracks[start_idx].clone();
        self.play_track(first, Some(tracks), cx);
    }

    pub(super) fn report_wrong_audio(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let title = track.title.clone();
        self.show_toast(format!("Reporting \"{title}\"..."), false, cx);
        self.video_id_cache.remove(&track.id);
        let task = cx
            .background_executor()
            .spawn(async move {
                audio_cache::remove(&track.id);
                api::report_wrong_audio(&token, &track)
            });
        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| match res {
                Ok(()) => view.show_toast("Reported wrong audio — thank you!", false, cx),
                Err(e) => view.show_toast(e, true, cx),
            });
        })
        .detach();
    }

    pub(super) fn sync_system_media(&mut self) {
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

    pub(super) fn add_track_to_specific_playlist(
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
    pub(super) fn add_track_to_target_playlist(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        if self.playlists.is_empty() {
            self.show_toast("Create a playlist in Library first", true, cx);
            return;
        }
        let idx = self.add_target_playlist_idx % self.playlists.len();
        let target = self.playlists[idx].clone();
        self.add_track_to_specific_playlist(target.id, target.name, track, cx);
    }

    pub(super) fn start_import_playlist(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn poll_import_job(&mut self, job_id: String, cx: &mut Context<Self>) {
        let token = self.token.clone();
        cx.spawn(async move |this, cx| {
            // Large playlists take several minutes: follow the job for up to an hour.
            let mut errors = 0;
            for _ in 0..1800 {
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
                            let partial = job.error.is_some();
                            errors = 0;
                            view.import_job = Some(job);
                            if status == "completed" {
                                view.show_toast("Playlist imported!", false, cx);
                                view.load_initial_data(cx);
                                // Stay on the import page when it has a warning to show.
                                if let Some(pid) = target_pid.filter(|_| !partial) {
                                    if view.page == Page::Import {
                                        view.open_playlist(pid, cx);
                                    }
                                }
                            }
                            cx.notify();
                            finished
                        }
                        Err(_) => {
                            errors += 1;
                            errors >= 5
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

    pub(super) fn pick_and_upload_avatar(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn save_settings(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn start_youtube_connect(&mut self, cx: &mut Context<Self>) {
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

    pub(super) fn poll_youtube_connect(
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

    pub(super) fn disconnect_youtube(&mut self, cx: &mut Context<Self>) {
        youtube::disconnect_youtube();
        self.yt_connected = false;
        self.yt_auth_challenge = None;
        self.show_toast("YouTube disconnected", false, cx);
        cx.notify();
    }

    // ─── Playback & Lyrics ──────────────────────────────────────────────────────

    pub(super) fn play_track(
        &mut self,
        track: ApiTrack,
        new_queue: Option<Vec<ApiTrack>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(target_id) = self.remote_target_id.clone() {
            if let Some(q) = &new_queue {
                self.queue = q.clone();
            }
            if let Some(url) = &track.cover_url {
                self.ensure_image_loaded(url, true, cx);
            }
            let send_q: Vec<ApiTrack> = new_queue
                .unwrap_or_else(|| self.queue.clone())
                .into_iter()
                .take(25)
                .collect();
            self.current_track = Some(track.clone());
            self.is_playing = true;
            self.position_ms = 0;
            self.display_pos_ms = 0.0;
            self.last_tick = Instant::now();
            self.fetch_lyrics_for(&track, cx);
            self.send_connect_command(
                &target_id,
                "play_track",
                serde_json::json!({
                    "track": track,
                    "queue": send_q,
                    "positionMs": 0,
                    "play": true,
                }),
            );
            cx.notify();
            return;
        }
        self.play_track_local(track, new_queue, cx);
    }

    pub(super) fn play_track_local(
        &mut self,
        track: ApiTrack,
        new_queue: Option<Vec<ApiTrack>>,
        cx: &mut Context<Self>,
    ) {
        if let Some(q) = new_queue {
            self.take_queue(q);
        }
        self.mixing_reset();
        self.audio.stop();
        let track = self.turn_to(track, cx);
        self.is_playing = false;
        self.sync_system_media();
        let req_id = self.play_request_id;
        let track_id = track.id.clone();
        let cached_vid = self.known_video(&track_id);
        let quality = self.settings_audio_quality.clone();
        let volume = if self.muted { 0.0 } else { self.volume };

        let track_for_yt = track.clone();
        let token_for_fallback = self.token.clone();
        let task = cx.background_executor().spawn(async move {
            let loaded = audio_cache::load(&token_for_fallback, &track_for_yt, cached_vid, &quality)?;
            audio_cache::mark_playing(&track_for_yt.id);
            Ok::<_, String>((loaded.video_id, loaded.duration_ms, loaded.partial, loaded.bytes, loaded.artists))
        });

        cx.spawn(async move |this, cx| {
            let res = task.await;
            let _ = this.update(cx, |view, cx| {
                if view.play_request_id != req_id {
                    return;
                }
                view.audio_loading = false;
                match res {
                    Ok((vid, stream_dur_ms, is_partial, bytes, resolved_artists)) => {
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
                        if resolved_artists.len() > 1 {
                            view.resolved_artists_cache
                                .insert(track_id.clone(), resolved_artists.clone());
                            if let Some(cur) = &mut view.current_track {
                                if cur.id == track_id && resolved_artists.len() > cur.artists.len()
                                {
                                    cur.artists = resolved_artists.clone();
                                }
                            }
                            for list in [
                                &mut view.recent_tracks,
                                &mut view.queue,
                                &mut view.search_results,
                                &mut view.liked_tracks,
                                &mut view.recommendations,
                            ] {
                                for t in list.iter_mut() {
                                    if t.id == track_id && resolved_artists.len() > t.artists.len()
                                    {
                                        t.artists = resolved_artists.clone();
                                    }
                                }
                            }
                        }
                        if let Some(cur) = &mut view.current_track {
                            if cur.duration_ms == 0 && stream_dur_ms > 0 {
                                cur.duration_ms = stream_dur_ms;
                            }
                        }
                        view.audio.load_and_play(bytes, volume);
                        view.is_playing = true;
                        let resume_ms = view.pending_seek_after_load_ms.take().filter(|ms| *ms > 1200).unwrap_or(0);
                        if resume_ms > 0 {
                            view.audio.seek(resume_ms);
                        }
                        view.position_ms = resume_ms;
                        view.display_pos_ms = resume_ms as f64;
                        view.track_started(track, cx);
                    }
                    Err(e) => {
                        view.is_playing = false;
                        view.sync_system_media();
                        if !view.yt_connected && !view.yt_skip_prompt_dismissed {
                            view.yt_skip_prompt_open = true;
                            view.yt_skip_prompt_rev = view.yt_skip_prompt_rev.wrapping_add(1);
                        }
                        view.show_toast(e, true, cx);
                        view.skip_unavailable(req_id, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Makes a song the current one everywhere in the app, without touching the sound.
    pub(super) fn turn_to(&mut self, mut track: ApiTrack, cx: &mut Context<Self>) -> ApiTrack {
        // Immediately split combined artist strings / extract "(feat. ...)" from title or cache
        let parsed = youtube::extract_feat_artists(&track.title, &track.artists);
        if parsed.len() > track.artists.len() {
            track.artists = parsed;
        }
        if let Some(cached_artists) = self.resolved_artists_cache.get(&track.id) {
            if cached_artists.len() > track.artists.len() {
                track.artists = cached_artists.clone();
            }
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

        self.close_listening(&track.id, cx);
        // Update local deduplicated Recently Played immediately
        self.recent_tracks.retain(|t| t.id != track.id);
        self.recent_tracks.insert(0, track.clone());

        self.play_request_id = self.play_request_id.wrapping_add(1);
        self.current_track = Some(track.clone());
        self.audio_loading = !audio_cache::contains(&track.id);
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
        self.fetch_lyrics_for(&track, cx);
        cx.notify();
        track
    }

    /// A new queue has no known origin, unless it is the one already there.
    fn take_queue(&mut self, queue: Vec<ApiTrack>) {
        if !queue.iter().map(|t| &t.id).eq(self.queue.iter().map(|t| &t.id)) {
            self.mixing.source = None;
        }
        self.queue = queue;
    }

    /// The sound of a song has started.
    pub(super) fn track_started(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        self.failed_in_a_row = 0;
        self.sync_cached(cx);
        self.load_next_ahead(cx);
        self.save_home(cx);
        self.last_tick = Instant::now();
        self.sync_system_media();
        self.broadcast_connect_state();
        if !track.id.starts_with("yt:") {
            let token = self.token.clone();
            cx.background_executor().spawn(async move { api::record_history(&token, &track, 15_000) }).detach();
        }
    }

    /// One missing song must not stop the music. Three in a row mean the connection is down.
    fn skip_unavailable(&mut self, req_id: u64, cx: &mut Context<Self>) {
        self.failed_in_a_row += 1;
        if self.failed_in_a_row > 3 || self.queue.len() < 2 || self.repeat {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(1500)).await;
            let _ = this.update(cx, |view, cx| {
                if view.play_request_id == req_id {
                    view.play_next(cx);
                }
            });
        })
        .detach();
    }

    /// Detects NetEase/QQ Music/metadata credit lines prepended to synced lyrics
    /// (e.g. "作词 : ...", "作曲 : ...", "制作人 : ...", "Producer: ...").
    pub(super) fn is_lyrics_credit_line(text: &str) -> bool {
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

    pub(super) fn fetch_lyrics_for(&mut self, track: &ApiTrack, cx: &mut Context<Self>) {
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

    /// The song that follows. With shuffle on, the draw holds until the current song changes.
    pub(super) fn next_track(&mut self) -> Option<ApiTrack> {
        let n = self.queue.len();
        let cur = self.current_track.as_ref().map(|t| t.id.clone()).unwrap_or_default();
        let at = self.queue.iter().position(|t| t.id == cur);
        if !self.shuffle || n < 2 {
            return self.queue.get(at.map_or(0, |i| (i + 1) % n.max(1))).cloned();
        }
        if let Some((after, next)) = &self.shuffle_next {
            if *after == cur && self.queue.iter().any(|t| t.id == next.id) {
                return Some(next.clone());
            }
        }
        let salt = self.last_tick.elapsed().subsec_nanos() as usize;
        let next = self.queue[(at.unwrap_or(0) + 1 + salt % (n - 1)) % n].clone();
        self.shuffle_next = Some((cur, next.clone()));
        Some(next)
    }

    pub(super) fn play_next(&mut self, cx: &mut Context<Self>) {
        if let Some(target_id) = self.remote_target_id.clone() {
            self.send_connect_command(&target_id, "next", serde_json::json!({}));
            return;
        }
        let Some(next) = self.next_track() else { return };
        self.play_track(next, None, cx);
        self.extend_queue(cx);
    }

    pub(super) fn play_prev(&mut self, cx: &mut Context<Self>) {
        if let Some(target_id) = self.remote_target_id.clone() {
            self.send_connect_command(&target_id, "prev", serde_json::json!({}));
            return;
        }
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

    pub(super) fn toggle_play_pause(&mut self, cx: &mut Context<Self>) {
        if let Some(target_id) = self.remote_target_id.clone() {
            let cmd = if self.is_playing { "pause" } else { "play" };
            self.is_playing = !self.is_playing;
            self.last_tick = Instant::now();
            self.send_connect_command(&target_id, cmd, serde_json::json!({}));
            cx.notify();
            return;
        }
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
                self.broadcast_connect_state();
                cx.notify();
            } else {
                self.audio.play();
                self.is_playing = true;
                self.last_tick = Instant::now();
                self.sync_system_media();
                self.broadcast_connect_state();
                cx.notify();
            }
        }
    }

    pub(super) fn toggle_like(&mut self, track: ApiTrack, cx: &mut Context<Self>) {
        let token = self.token.clone();
        let was_liked = self.liked_ids.contains(&track.id);
        if was_liked {
            self.liked_ids.remove(&track.id);
            self.liked_tracks.retain(|t| t.id != track.id);
            // Liked again, it comes back at the top.
            if self.mixing.settings.liked_order.contains(&track.id) {
                self.mixing.settings.liked_order.retain(|id| *id != track.id);
                self.save_mixing(cx);
            }
            let tid = track.id.clone();
            cx.background_executor()
                .spawn(async move {
                    let _ = api::unlike_track(&token, &tid);
                })
                .detach();
        } else {
            self.liked_ids.insert(track.id.clone());
            self.like_pop = Some(track.id.clone());
            self.liked_tracks.insert(0, track.clone());
            cx.background_executor()
                .spawn(async move {
                    let _ = api::like_track(&token, &track);
                })
                .detach();
        }
        cx.notify();
    }

    pub(super) fn seek_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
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
            if let Some(target_id) = self.remote_target_id.clone() {
                self.send_connect_command(
                    &target_id,
                    "seek",
                    serde_json::json!({ "positionMs": target_ms }),
                );
            } else {
                self.audio.seek(target_ms);
                self.broadcast_connect_state();
            }
            self.last_tick = Instant::now();
            cx.notify();
        }
    }

    pub(super) fn volume_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
        let Some(bounds) = self.volume_bounds else {
            return;
        };
        let width: f32 = bounds.size.width.into();
        if width <= 1.0 {
            return;
        }
        let left: f32 = bounds.origin.x.into();
        let mx: f32 = mouse_x.into();
        self.set_volume((mx - left) / width, cx);
    }

    /// Mouse wheel over the volume control: about 5% per notch, up is louder.
    pub(super) fn volume_from_scroll(&mut self, ev: &gpui::ScrollEvent, cx: &mut Context<Self>) {
        let step: f32 = match ev.delta {
            // Windows sends three lines per notch by default.
            gpui::ScrollDelta::Lines(l) => l.y * 0.05 / 3.0,
            gpui::ScrollDelta::Pixels(p) => f32::from(p.y) / 600.0,
        };
        if step != 0.0 {
            self.set_volume(self.volume + step, cx);
        }
        cx.stop_propagation();
    }

    fn set_volume(&mut self, volume: f32, cx: &mut Context<Self>) {
        let frac = volume.clamp(0.0, 1.0);
        self.volume = frac;
        self.muted = frac <= 0.005;
        if frac > 0.02 {
            self.last_volume = frac;
        }
        if let Some(target_id) = self.remote_target_id.clone() {
            self.send_connect_command(
                &target_id,
                "volume",
                serde_json::json!({ "volume": if self.muted { 0.0 } else { self.volume } }),
            );
        } else {
            self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        }
        cx.notify();
    }

    pub(super) fn toggle_mute(&mut self, cx: &mut Context<Self>) {
        if self.muted || self.volume <= 0.005 {
            self.muted = false;
            self.volume = self.last_volume.max(0.25);
        } else {
            self.last_volume = self.volume;
            self.muted = true;
            self.volume = 0.0;
        }
        if let Some(target_id) = self.remote_target_id.clone() {
            self.send_connect_command(
                &target_id,
                "volume",
                serde_json::json!({ "volume": if self.muted { 0.0 } else { self.volume } }),
            );
        } else {
            self.audio.set_volume(if self.muted { 0.0 } else { self.volume });
        }
        cx.notify();
    }

    // ─── Audio FX (Speed, Pitch, Vinyl Link, Stereo Reverb) & Tools Tray ────────

    pub(super) fn has_active_fx(&self) -> bool {
        (self.fx_speed - 1.0).abs() > 0.005
            || self.fx_pitch_st.abs() > 0.05
            || self.fx_reverb
            || self.eq_enabled
            || self.visual_open
            || self.has_active_sleep_timer()
    }

    pub(super) fn has_active_speed_fx(&self) -> bool {
        (self.fx_speed - 1.0).abs() > 0.005 || self.fx_pitch_st.abs() > 0.05 || self.fx_reverb
    }

    pub(super) fn sync_eq(&self) {
        self.audio.set_eq(self.eq_enabled, self.eq_bands);
    }

    pub(super) fn apply_eq_preset(&mut self, name: &'static str, bands: [f32; 10], cx: &mut Context<Self>) {
        self.eq_preset_name = name;
        self.eq_bands = bands;
        self.eq_enabled = name != "Flat" || bands.iter().any(|b| b.abs() > 0.05);
        self.sync_eq();
        cx.notify();
    }

    pub(super) fn set_eq_band(&mut self, idx: usize, db: f32, cx: &mut Context<Self>) {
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

    pub(super) fn eq_band_from_mouse_y(&mut self, idx: usize, mouse_y: Pixels, cx: &mut Context<Self>) {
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

    pub(super) fn reset_eq(&mut self, cx: &mut Context<Self>) {
        self.eq_bands = [0.0; 10];
        self.eq_preset_name = "Flat";
        self.eq_enabled = false;
        self.sync_eq();
        cx.notify();
    }

    pub(super) fn sync_audio_fx(&self) {
        self.audio.set_fx(
            self.fx_speed,
            self.fx_pitch_st,
            self.fx_link_speed_pitch,
            self.fx_reverb,
        );
    }

    pub(super) fn set_fx_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        let clamped = (speed.clamp(0.50, 2.00) * 100.0).round() / 100.0;
        self.fx_speed = clamped;
        if self.fx_link_speed_pitch {
            let st = (12.0 * clamped.log2()).clamp(-12.0, 12.0);
            self.fx_pitch_st = (st * 10.0).round() / 10.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    pub(super) fn set_fx_pitch(&mut self, st: f32, cx: &mut Context<Self>) {
        let clamped = (st.clamp(-12.0, 12.0) * 10.0).round() / 10.0;
        self.fx_pitch_st = clamped;
        if self.fx_link_speed_pitch {
            let spd = 2.0f32.powf(clamped / 12.0).clamp(0.50, 2.00);
            self.fx_speed = (spd * 100.0).round() / 100.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    pub(super) fn toggle_fx_link(&mut self, cx: &mut Context<Self>) {
        self.fx_link_speed_pitch = !self.fx_link_speed_pitch;
        if self.fx_link_speed_pitch {
            let st = (12.0 * self.fx_speed.log2()).clamp(-12.0, 12.0);
            self.fx_pitch_st = (st * 10.0).round() / 10.0;
        }
        self.sync_audio_fx();
        cx.notify();
    }

    pub(super) fn reset_fx(&mut self, cx: &mut Context<Self>) {
        self.fx_speed = 1.0;
        self.fx_pitch_st = 0.0;
        self.fx_reverb = false;
        self.sync_audio_fx();
        cx.notify();
    }

    pub(super) fn toggle_tray(&mut self, cx: &mut Context<Self>) {
        self.tray_open = !self.tray_open;
        if self.tray_open {
            self.tray_view = TrayView::Menu;
            self.tray_anim_rev = self.tray_anim_rev.wrapping_add(1);
            self.tray_view_rev = self.tray_view_rev.wrapping_add(1);
        }
        cx.notify();
    }

    pub(super) fn set_tray_view(&mut self, view: TrayView, cx: &mut Context<Self>) {
        if self.tray_view != view {
            self.tray_view = view;
            self.tray_view_rev = self.tray_view_rev.wrapping_add(1);
            cx.notify();
        }
    }

    pub(super) fn apply_fx_vibe(&mut self, speed: f32, reverb: bool, cx: &mut Context<Self>) {
        self.fx_link_speed_pitch = true;
        self.fx_reverb = reverb;
        self.set_fx_speed(speed, cx);
    }

    pub(super) fn speed_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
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

    pub(super) fn pitch_from_mouse_x(&mut self, mouse_x: Pixels, cx: &mut Context<Self>) {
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
}
