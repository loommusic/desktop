use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

const LOOM_SVG: &[u8] = include_bytes!("../../assets/loomsvg.svg");
const LOOM_WHITE_SVG: &[u8] = include_bytes!("../../assets/loomsvgwhite.svg");
const GRADIENT_JPEG: &[u8] = include_bytes!("../../assets/gradient.jpeg");

// Split layers of loomsvgwhite.svg so the two woven strokes can animate organically
const LOOM_TOP_WHITE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 1000" width="100%" height="100%"><g fill="none" stroke="#FFFFFF" stroke-width="46" stroke-linecap="round" stroke-linejoin="round"><path d="M 412,450 C 375,400 325,380 280,382 C 210,385 178,440 182,505 C 186,565 245,595 280,565 C 305,545 292,495 282,435 C 268,350 282,280 355,280 C 415,280 445,350 500,350 C 555,350 585,280 645,280 C 718,280 732,350 718,435 C 708,495 695,545 720,565 C 755,595 814,565 818,505 C 822,440 790,385 720,382 C 675,380 625,400 588,450" /></g></svg>"##;
const LOOM_BOTTOM_WHITE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1000 1000" width="100%" height="100%"><g fill="none" stroke="#FFFFFF" stroke-width="46" stroke-linecap="round" stroke-linejoin="round"><path d="M 500,440 C 585,440 638,495 655,585 C 665,635 672,665 645,692 C 618,718 582,715 552,690 C 522,665 478,665 448,690 C 418,715 382,718 355,692 C 328,665 335,635 345,585 C 362,495 415,440 500,440 Z" /></g></svg>"##;

const DISCORD_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M20.317 4.37a19.791 19.791 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128 10.2 10.2 0 0 0 .372-.292.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.028zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z"/></svg>"##;

// 4-layer Google G logo for true full-color rendering in GPUI
const GOOGLE_BLUE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M22.56 12.25c0-.78-.07-1.53-.2-2.25H12v4.26h5.92c-.26 1.37-1.04 2.53-2.21 3.31v2.77h3.57c2.08-1.92 3.28-4.74 3.28-8.09z"/></svg>"##;
const GOOGLE_GREEN_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 23c2.97 0 5.46-.98 7.28-2.66l-3.57-2.77c-.98.66-2.23 1.06-3.71 1.06-2.86 0-5.29-1.93-6.16-4.53H2.18v2.84C3.99 20.53 7.7 23 12 23z"/></svg>"##;
const GOOGLE_YELLOW_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M5.84 14.09c-.22-.66-.35-1.36-.35-2.09s.13-1.43.35-2.09V7.07H2.18C1.43 8.55 1 10.22 1 12s.43 3.45 1.18 4.93l2.85-2.22.81-.62z"/></svg>"##;
const GOOGLE_RED_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 5.38c1.62 0 3.06.56 4.21 1.64l3.15-3.15C17.45 2.09 14.97 1 12 1 7.7 1 3.99 3.47 2.18 7.07l3.66 2.84c.87-2.6 3.3-4.53 6.16-4.53z"/></svg>"##;

// Filled vector icons for crisp GPUI mask rendering
const EYE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 5C6.5 5 2 9.5 1 12c1 2.5 5.5 7 11 7s10-4.5 11-7c-1-2.5-5.5-7-11-7zm0 11.5a4.5 4.5 0 1 1 0-9 4.5 4.5 0 0 1 0 9zm0-7a2.5 2.5 0 1 0 0 5 2.5 2.5 0 0 0 0-5z"/></svg>"##;

const EYE_OFF_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M2.7 1.3 1.3 2.7l3.2 3.2C2.6 7.4 1.4 9.5 1 12c1 2.5 5.5 7 11 7 2.1 0 4.1-.6 5.8-1.6l3.5 3.5 1.4-1.4L2.7 1.3zM12 17c-4.2 0-7.7-3.2-8.8-5 .6-1.1 1.6-2.3 2.9-3.3l1.8 1.8a4.5 4.5 0 0 0 5.6 5.6l1.6 1.6c-1 .2-2 .3-3.1.3zm0-12c-1.5 0-3 .3-4.3.9l1.7 1.7A4.5 4.5 0 0 1 16.4 14.6l2.4 2.4c1.7-1.4 3-3.2 4.2-5-1-2.5-5.5-7-11-7z"/></svg>"##;

// Crisp filled Windows 11-style window control icons (─, ▢, ×)
const WIN_MIN_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><rect x="3" y="7.4" width="10" height="1.2" rx="0.6"/></svg>"##;

const WIN_MAX_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path fill-rule="evenodd" clip-rule="evenodd" d="M4.5 3h7A1.5 1.5 0 0 1 13 4.5v7a1.5 1.5 0 0 1-1.5 1.5h-7A1.5 1.5 0 0 1 3 11.5v-7A1.5 1.5 0 0 1 4.5 3zm0 1.2a.3.3 0 0 0-.3.3v7a.3.3 0 0 0 .3.3h7a.3.3 0 0 0 .3-.3v-7a.3.3 0 0 0-.3-.3h-7z"/></svg>"##;

const WIN_CLOSE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16" fill="currentColor"><path d="M3.72 3.72a.75.75 0 0 1 1.06 0L8 6.94l3.22-3.22a.75.75 0 1 1 1.06 1.06L9.06 8l3.22 3.22a.75.75 0 1 1-1.06 1.06L8 9.06l-3.22 3.22a.75.75 0 0 1-1.06-1.06L6.94 8 3.72 4.78a.75.75 0 0 1 0-1.06z"/></svg>"##;

// Navigation & player filled icons
const PLAY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M8 5.14v13.72a1 1 0 0 0 1.53.85l10.86-6.86a1 1 0 0 0 0-1.7L9.53 4.29A1 1 0 0 0 8 5.14z"/></svg>"##;
const PAUSE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4.5" height="16" rx="1.5"/><rect x="13.5" y="4" width="4.5" height="16" rx="1.5"/></svg>"##;
const PREV_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="5" y="5" width="2.2" height="14" rx="1.1"/><path d="M18.2 5.4a1 1 0 0 1 1.5.86v11.48a1 1 0 0 1-1.5.86l-9.3-5.74a1 1 0 0 1 0-1.72l9.3-5.74z"/></svg>"##;
const NEXT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="16.8" y="5" width="2.2" height="14" rx="1.1"/><path d="M5.8 5.4a1 1 0 0 0-1.5.86v11.48a1 1 0 0 0 1.5.86l9.3-5.74a1 1 0 0 0 0-1.72L5.8 5.4z"/></svg>"##;
const HEART_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 21.35l-1.45-1.32C5.4 15.36 2 12.28 2 8.5 2 5.42 4.42 3 7.5 3c1.74 0 3.41.81 4.5 2.09C13.09 3.81 14.76 3 16.5 3 19.58 3 22 5.42 22 8.5c0 3.78-3.4 6.86-8.55 11.54L12 21.35z"/></svg>"##;
const SEARCH_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" clip-rule="evenodd" d="M10.5 3a7.5 7.5 0 1 0 4.65 13.38l4.23 4.24a1 1 0 0 0 1.42-1.42l-4.24-4.23A7.5 7.5 0 0 0 10.5 3zM5 10.5a5.5 5.5 0 1 1 11 0 5.5 5.5 0 0 1-11 0z"/></svg>"##;
const HOME_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M11.3 2.3a1 1 0 0 1 1.4 0l8.5 8a1 1 0 0 1-.68 1.73H19v8a1 1 0 0 1-1 1h-4.5v-6h-3v6H6a1 1 0 0 1-1-1v-8H3.48a1 1 0 0 1-.68-1.73l8.5-8z"/></svg>"##;
const LIBRARY_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><rect x="4" y="4" width="3" height="16" rx="1.2"/><rect x="9.5" y="4" width="3" height="16" rx="1.2"/><path d="M15.2 4.6a1 1 0 0 1 1.28-.6l3.2 1.15a1 1 0 0 1 .6 1.28l-3.7 13.1a1 1 0 0 1-1.28.6l-3.2-1.15a1 1 0 0 1-.6-1.28l3.7-13.1z"/></svg>"##;
const LYRICS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 3v10.55A4 4 0 1 0 14 17V7h5V3h-7z"/></svg>"##;
const WRAPPED_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2l2.4 6.6L21 11l-6.6 2.4L12 20l-2.4-6.6L3 11l6.6-2.4L12 2z"/></svg>"##;
const VOLUME_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M3 9v6h4l5 4V5L7 9H3zm13.5 3a4.5 4.5 0 0 0-2.5-4.03v8.05A4.49 4.49 0 0 0 16.5 12z"/></svg>"##;
const VOLUME_MUTE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M3 9v6h4l5 4V5L7 9H3zm13.3 3 2.85-2.85a1 1 0 1 0-1.4-1.4L14.9 10.6l-2.85-2.85a1 1 0 0 0-1.4 1.4L13.5 12l-2.85 2.85a1 1 0 1 0 1.4 1.4l2.85-2.85 2.85 2.85a1 1 0 0 0 1.4-1.4L16.3 12z"/></svg>"##;
const SETTINGS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path fill-rule="evenodd" clip-rule="evenodd" d="M10.4 2.3a1.7 1.7 0 0 1 3.2 0l.4 1.3a7.6 7.6 0 0 1 1.7.7l1.2-.6a1.7 1.7 0 0 1 2.3 2.3l-.6 1.2c.3.5.5 1.1.7 1.7l1.3.4a1.7 1.7 0 0 1 0 3.2l-1.3.4a7.6 7.6 0 0 1-.7 1.7l.6 1.2a1.7 1.7 0 0 1-2.3 2.3l-1.2-.6a7.6 7.6 0 0 1-1.7.7l-.4 1.3a1.7 1.7 0 0 1-3.2 0l-.4-1.3a7.6 7.6 0 0 1-1.7-.7l-1.2.6a1.7 1.7 0 0 1-2.3-2.3l.6-1.2a7.6 7.6 0 0 1-.7-1.7l-1.3-.4a1.7 1.7 0 0 1 0-3.2l1.3-.4a7.6 7.6 0 0 1 .7-1.7l-.6-1.2a1.7 1.7 0 0 1 2.3-2.3l1.2.6c.5-.3 1.1-.5 1.7-.7l.4-1.3zM12 8.75a3.25 3.25 0 1 0 0 6.5 3.25 3.25 0 0 0 0-6.5z"/></svg>"##;
const SHUFFLE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M17.3 4.3a1 1 0 0 1 1.4 0l2.5 2.5a1 1 0 0 1 0 1.4l-2.5 2.5a1 1 0 1 1-1.4-1.4l.8-.8H16c-1.1 0-2 .6-2.8 1.8l-3.4 5.2C8.7 17.2 7.2 18 5.4 18H3a1 1 0 1 1 0-2h2.4c1.1 0 2-.6 2.8-1.8l3.4-5.2C12.7 7.3 14.2 6.5 16 6.5h2.1l-.8-.8a1 1 0 0 1 0-1.4zM3 6.5h2.4c1.5 0 2.8.6 3.8 1.9l-1.2 1.8c-.6-.9-1.5-1.7-2.6-1.7H3a1 1 0 1 1 0-2zm14.3 6.8a1 1 0 0 1 1.4 0l2.5 2.5a1 1 0 0 1 0 1.4l-2.5 2.5a1 1 0 1 1-1.4-1.4l.8-.8H16c-1.5 0-2.8-.6-3.8-1.9l1.2-1.8c.6.9 1.5 1.7 2.6 1.7h2.1l-.8-.8a1 1 0 0 1 0-1.4z"/></svg>"##;
const REPEAT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M17 2.8a1 1 0 0 1 1.4 0l2.8 2.8a1 1 0 0 1 0 1.4l-2.8 2.8A1 1 0 0 1 17 8.4l1.1-1.1H7a3 3 0 0 0-3 3v1.2a1 1 0 1 1-2 0v-1.2a5 5 0 0 1 5-5h11.1L17 4.2a1 1 0 0 1 0-1.4zm4 9.7a1 1 0 0 1 1 1v1.2a5 5 0 0 1-5 5H5.9L7 20.8a1 1 0 1 1-1.4 1.4l-2.8-2.8a1 1 0 0 1 0-1.4l2.8-2.8a1 1 0 0 1 1.4 1.4l-1.1 1.1H17a3 3 0 0 0 3-3v-1.2a1 1 0 0 1 1-1z"/></svg>"##;
const DEVICES_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M4 5a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v6h-2V5H6v9h6v2H3a1 1 0 0 1-1-1v-1h2V5zm11 7a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-3a2 2 0 0 1-2-2v-7zm2 0v7h3v-7h-3z"/></svg>"##;
const CHEVRON_LEFT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M15.4 5.3a1 1 0 0 1 0 1.4L10.1 12l5.3 5.3a1 1 0 1 1-1.4 1.4l-6-6a1 1 0 0 1 0-1.4l6-6a1 1 0 0 1 1.4 0z"/></svg>"##;
const CHEVRON_RIGHT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M8.6 5.3a1 1 0 0 1 1.4 0l6 6a1 1 0 0 1 0 1.4l-6 6a1 1 0 1 1-1.4-1.4l5.3-5.3-5.3-5.3a1 1 0 0 1 0-1.4z"/></svg>"##;
const SLIDERS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M4 7a1 1 0 0 1 1-1h5a2.5 2.5 0 0 1 4.9 0H19a1 1 0 1 1 0 2h-4.1a2.5 2.5 0 0 1-4.9 0H5a1 1 0 0 1-1-1zm0 10a1 1 0 0 1 1-1h2.1a2.5 2.5 0 0 1 4.9 0H19a1 1 0 1 1 0 2h-7a2.5 2.5 0 0 1-4.9 0H5a1 1 0 0 1-1-1z"/></svg>"##;
const PLUS_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 4a1.2 1.2 0 0 1 1.2 1.2v5.6h5.6a1.2 1.2 0 1 1 0 2.4h-5.6v5.6a1.2 1.2 0 1 1-2.4 0v-5.6H5.2a1.2 1.2 0 1 1 0-2.4h5.6V5.2A1.2 1.2 0 0 1 12 4z"/></svg>"##;
const TRASH_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M9 3.5A1.5 1.5 0 0 1 10.5 2h3A1.5 1.5 0 0 1 15 3.5V5h4a1 1 0 1 1 0 2h-1.1l-.8 12.2A2.5 2.5 0 0 1 14.6 21.5H9.4a2.5 2.5 0 0 1-2.5-2.3L6.1 7H5a1 1 0 1 1 0-2h4V3.5zm2 1.5h2V4h-2v1zm-2.9 2 .78 12a.5.5 0 0 0 .5.5h5.24a.5.5 0 0 0 .5-.5L15.9 7H8.1z"/></svg>"##;
const IMPORT_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 3a1 1 0 0 1 1 1v9.59l2.8-2.8a1 1 0 1 1 1.4 1.42l-4.5 4.5a1 1 0 0 1-1.4 0l-4.5-4.5a1 1 0 1 1 1.4-1.42l2.8 2.8V4a1 1 0 0 1 1-1zM4 17a1 1 0 0 1 1 1v1h14v-1a1 1 0 1 1 2 0v2a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-2a1 1 0 0 1 1-1z"/></svg>"##;
const CHECK_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M20.3 6.3a1 1 0 0 1 0 1.4l-10 10a1 1 0 0 1-1.4 0l-4.5-4.5a1 1 0 1 1 1.4-1.4l3.8 3.8 9.3-9.3a1 1 0 0 1 1.4 0z"/></svg>"##;
const CLOSE_SVG: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M6.3 6.3a1 1 0 0 1 1.4 0L12 10.6l4.3-4.3a1 1 0 1 1 1.4 1.4L13.4 12l4.3 4.3a1 1 0 0 1-1.4 1.4L12 13.4l-4.3 4.3a1 1 0 0 1-1.4-1.4L10.6 12 6.3 7.7a1 1 0 0 1 0-1.4z"/></svg>"##;

pub struct LoomAssets;

impl AssetSource for LoomAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let bytes: Option<&'static [u8]> = match path {
            "icons/loom.svg" => Some(LOOM_SVG),
            "icons/loom-white.svg" => Some(LOOM_WHITE_SVG),
            "icons/loom-top-white.svg" => Some(LOOM_TOP_WHITE_SVG),
            "icons/loom-bottom-white.svg" => Some(LOOM_BOTTOM_WHITE_SVG),
            "images/gradient.jpeg" => Some(GRADIENT_JPEG),
            "icons/discord.svg" => Some(DISCORD_SVG),
            "icons/google-blue.svg" => Some(GOOGLE_BLUE_SVG),
            "icons/google-green.svg" => Some(GOOGLE_GREEN_SVG),
            "icons/google-yellow.svg" => Some(GOOGLE_YELLOW_SVG),
            "icons/google-red.svg" => Some(GOOGLE_RED_SVG),
            "icons/eye.svg" => Some(EYE_SVG),
            "icons/eye-off.svg" => Some(EYE_OFF_SVG),
            "icons/win-min.svg" => Some(WIN_MIN_SVG),
            "icons/win-max.svg" => Some(WIN_MAX_SVG),
            "icons/win-close.svg" => Some(WIN_CLOSE_SVG),
            "icons/play.svg" => Some(PLAY_SVG),
            "icons/pause.svg" => Some(PAUSE_SVG),
            "icons/prev.svg" => Some(PREV_SVG),
            "icons/next.svg" => Some(NEXT_SVG),
            "icons/heart.svg" => Some(HEART_SVG),
            "icons/search.svg" => Some(SEARCH_SVG),
            "icons/home.svg" => Some(HOME_SVG),
            "icons/library.svg" => Some(LIBRARY_SVG),
            "icons/lyrics.svg" => Some(LYRICS_SVG),
            "icons/wrapped.svg" => Some(WRAPPED_SVG),
            "icons/volume.svg" => Some(VOLUME_SVG),
            "icons/volume-mute.svg" => Some(VOLUME_MUTE_SVG),
            "icons/settings.svg" => Some(SETTINGS_SVG),
            "icons/shuffle.svg" => Some(SHUFFLE_SVG),
            "icons/repeat.svg" => Some(REPEAT_SVG),
            "icons/devices.svg" => Some(DEVICES_SVG),
            "icons/chevron-left.svg" => Some(CHEVRON_LEFT_SVG),
            "icons/chevron-right.svg" => Some(CHEVRON_RIGHT_SVG),
            "icons/sliders.svg" => Some(SLIDERS_SVG),
            "icons/plus.svg" => Some(PLUS_SVG),
            "icons/trash.svg" => Some(TRASH_SVG),
            "icons/import.svg" => Some(IMPORT_SVG),
            "icons/check.svg" => Some(CHECK_SVG),
            "icons/close.svg" => Some(CLOSE_SVG),
            _ => None,
        };
        Ok(bytes.map(Cow::Borrowed))
    }

    fn list(&self, _path: &str) -> Result<Vec<SharedString>> {
        Ok(vec![
            "icons/loom.svg".into(),
            "icons/loom-white.svg".into(),
            "icons/loom-top-white.svg".into(),
            "icons/loom-bottom-white.svg".into(),
            "images/gradient.jpeg".into(),
            "icons/discord.svg".into(),
            "icons/google-blue.svg".into(),
            "icons/google-green.svg".into(),
            "icons/google-yellow.svg".into(),
            "icons/google-red.svg".into(),
            "icons/eye.svg".into(),
            "icons/eye-off.svg".into(),
            "icons/win-min.svg".into(),
            "icons/win-max.svg".into(),
            "icons/win-close.svg".into(),
            "icons/play.svg".into(),
            "icons/pause.svg".into(),
            "icons/prev.svg".into(),
            "icons/next.svg".into(),
            "icons/heart.svg".into(),
            "icons/search.svg".into(),
            "icons/home.svg".into(),
            "icons/library.svg".into(),
            "icons/lyrics.svg".into(),
            "icons/wrapped.svg".into(),
            "icons/volume.svg".into(),
            "icons/volume-mute.svg".into(),
            "icons/settings.svg".into(),
            "icons/shuffle.svg".into(),
            "icons/repeat.svg".into(),
            "icons/devices.svg".into(),
            "icons/chevron-left.svg".into(),
            "icons/chevron-right.svg".into(),
            "icons/sliders.svg".into(),
            "icons/plus.svg".into(),
            "icons/trash.svg".into(),
            "icons/import.svg".into(),
            "icons/check.svg".into(),
            "icons/close.svg".into(),
        ])
    }
}
