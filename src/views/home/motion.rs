//! Motion shared by every page: staggered entrances, hover springs and the playing indicator.

use super::*;
use gpui::{AnimationElement, PathBuilder, Rgba, SpringAnimationElement, canvas, point};

const STAGGER_MS: f32 = 34.0;
const RISE_MS: f32 = 380.0;
/// Past this rank everything enters together, so long lists never feel slow.
const MAX_RANK: usize = 14;

/// Fades in while settling upwards, a little later for each `rank`. Keeps the layout still.
pub(super) fn rise<E: IntoElement + Styled + 'static>(id: impl Into<String>, rank: usize, el: E) -> AnimationElement<E> {
    let delay = rank.min(MAX_RANK) as f32 * STAGGER_MS;
    let total = RISE_MS + delay;
    el.with_animation(
        ElementId::Name(format!("rise-{}", id.into()).into()),
        Animation::new(Duration::from_millis(total as u64)),
        move |el, delta| {
            let t = ((delta * total - delay) / RISE_MS).clamp(0.0, 1.0);
            let ease = 1.0 - (1.0 - t).powi(4);
            el.opacity(ease).top(px((1.0 - ease) * 18.0))
        },
    )
}

/// Quick spring with a hint of bounce, for hover and selection.
pub(super) fn lively(target: f32) -> SpringAnimation<f32> {
    SpringAnimation::new(SpringConfig::new(420.0, 30.0, 1.0)).to(target)
}

/// Very stiff spring without bounce: smooths wheel steps yet stays under a dragged pointer.
pub(super) fn tight(target: f32) -> SpringAnimation<f32> {
    SpringAnimation::new(SpringConfig::new(1400.0, 75.0, 1.0)).to(target)
}

/// Icon that pops in, overshooting slightly, each time `id` changes.
pub(super) fn pop_icon(id: impl Into<String>, icon: &'static str, size: f32, ink: Rgba) -> AnimationElement<gpui::Svg> {
    svg().path(icon).size(px(size)).text_color(ink).with_animation(
        ElementId::Name(format!("pop-{}", id.into()).into()),
        Animation::new(Duration::from_millis(260)),
        move |el, t| {
            // Ease-out-back.
            let u = t - 1.0;
            let back = 1.0 + 2.9 * u * u * u + 1.9 * u * u;
            el.size(px(size * (0.45 + 0.55 * back))).opacity((t * 2.5).min(1.0))
        },
    )
}

/// Three bars that dance while the track plays and rest when it is paused.
pub(super) fn playing_bars(time: f32, playing: bool, size: f32, ink: Rgba) -> SpringAnimationElement<gpui::Div> {
    div().size(px(size)).flex_shrink_0().with_spring("bars", lively(if playing { 1.0 } else { 0.0 }), move |el, on| {
        let on = on.clamp(0.0, 1.0);
        el.child(
            canvas(
                |_, _, _| (),
                move |b, _, window, _| {
                    let (x0, y1) = (f32::from(b.left()), f32::from(b.bottom()));
                    let step = size / 3.0;
                    for (i, (speed, shift)) in [(7.1, 0.0), (9.3, 1.9), (6.2, 4.1)].into_iter().enumerate() {
                        let wave = (time * speed + shift).sin() * 0.6 + (time * speed * 1.7 + shift).sin() * 0.4;
                        let h = size * (0.24 + on * (0.33 + 0.33 * wave));
                        let x = x0 + step * (i as f32 + 0.5);
                        let mut p = PathBuilder::stroke(px(size * 0.2));
                        p.move_to(point(px(x), px(y1)));
                        p.line_to(point(px(x), px(y1 - h)));
                        if let Ok(path) = p.build() {
                            window.paint_path(path, ink);
                        }
                    }
                },
            )
            .size_full(),
        )
    })
}

/// Soft breathing block standing in for content that is on its way.
pub(super) fn placeholder(id: String, rank: usize, w: f32, h: f32, radius: f32) -> impl IntoElement {
    div()
        .w(px(w))
        .h(px(h))
        .flex_shrink_0()
        .rounded(px(radius))
        .bg(color(BG_SUBTLE))
        .with_animation(
            ElementId::Name(id.into()),
            Animation::new(Duration::from_millis(1500)).repeat(),
            move |el, t| {
                let wave = ((t - rank as f32 * 0.09) * std::f32::consts::TAU).sin();
                el.opacity(0.72 + 0.28 * wave)
            },
        )
}
