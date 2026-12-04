//! Chat chrome proportions follow desktop-styles.md and WindowBar/Avatar.
//! Rendering uses NSH native SVGs and controls, without a WebView.
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;

pub fn icon_button(
    glyph: &'static str,
    label: &'static str,
    enabled: bool,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let round = matches!(glyph, "up" | "stop" | "plus");
    let button = view()
        .w(px(28.0))
        .h(px(28.0))
        .flex_shrink_0()
        .rounded(px(if round { 14.0 } else { 6.0 }))
        .items_center()
        .justify_center()
        .disabled(!enabled)
        .style_when(move || !enabled, |style| style.opacity(0.3))
        .hover(move |style| {
            if round {
                style.opacity(0.8)
            } else {
                style.bg(rgb(0xdfdfdf))
            }
        })
        .on_press(move || {
            if enabled {
                action();
            }
        })
        .label(label);
    let button = if matches!(glyph, "up" | "stop") {
        button
            .bg(if enabled {
                rgb(0x1a1c1f)
            } else {
                rgb(0xe5e5e5)
            })
            .text_color(if enabled {
                rgb(0xffffff)
            } else {
                rgb(0x5f6062)
            })
    } else {
        button
    };
    button.child(
        view()
            .w(px(16.0))
            .h(px(16.0))
            .child(svg(ImageSrc::svg_markup(icon_svg(glyph)))),
    )
}

pub fn text_button(
    label: &'static str,
    accessibility: &'static str,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .h(px(22.0))
        .px(px(6.0))
        .rounded(px(5.0))
        .items_center()
        .justify_center()
        .hover(|style| style.bg(rgb(0xe6e6e6)))
        .label(accessibility)
        .on_press(action)
        .child(text(label).text_size(px(11.0)))
}

pub fn preview_size(path: &str) -> (f32, f32) {
    let (width, height) = imagesize::size(path)
        .ok()
        .map(|size| (size.width as f32, size.height as f32))
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or((240.0, 160.0));
    fit_preview(width, height)
}

fn fit_preview(width: f32, height: f32) -> (f32, f32) {
    let scale = (320.0 / width).min(220.0 / height).min(1.0);
    (width * scale, height * scale)
}

fn icon_svg(glyph: &str) -> &'static str {
    match glyph {
        "close" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="m5 5 8 8M13 5l-8 8"/></svg>"#
        }
        "back" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m11 4-5 5 5 5"/></svg>"#
        }
        "forward" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="m7 4 5 5-5 5"/></svg>"#
        }
        "sidebar" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"><rect x="2" y="3" width="14" height="12" rx="2"/><path d="M7 3v12M4 6h1m-1 3h1m-1 3h1"/></svg>"#
        }
        "details" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.3"><rect x="2" y="3" width="14" height="12" rx="2"/><path d="M11 3v12"/></svg>"#
        }
        "search" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><circle cx="7.6" cy="7.6" r="4.6"/><path d="m11.2 11.2 3.8 3.8"/></svg>"#
        }
        "account" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.25"><circle cx="9" cy="9" r="7"/><circle cx="9" cy="6.6" r="2.2"/><path d="M4.5 14c.4-4.8 8.6-4.8 9 0"/></svg>"#
        }
        "up" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M9 14V4m-4 4 4-4 4 4"/></svg>"#
        }
        "stop" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><rect x="4" y="4" width="10" height="10" rx="2" fill="currentColor"/></svg>"#
        }
        _ => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><path d="M9 3v12M3 9h12"/></svg>"#
        }
    }
}

pub fn avatar(color: &str, shape: &str, group: bool, size: f32) -> AnyElement {
    let markup = character_svg(color, shape, group);
    view()
        .w(px(size))
        .h(px(size))
        .flex_shrink_0()
        .child(svg(ImageSrc::svg_markup(&markup)))
        .into_element()
}

// Static native equivalent of Avatar.tsx's dotted character; no initials tiles.
fn character_svg(color: &str, shape: &str, group: bool) -> String {
    let color = match color {
        "orange" => "#cb7c43",
        "green" => "#60966f",
        "violet" | "purple" => "#9270b5",
        "blue" => "#638fb4",
        "pink" => "#bd7e9e",
        "red" | "coral" => "#bf7566",
        "yellow" => "#b49b48",
        "cyan" | "teal" => "#589b9b",
        "gray" => "#8c8c91",
        _ => "#739987",
    };
    let mut svg = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32">"#);
    if group {
        svg.push_str(r#"<g transform="translate(9 2) scale(.7)" opacity=".5">"#);
    }
    let copies = if group { 2 } else { 1 };
    for copy in 0..copies {
        if group && copy == 1 {
            svg.push_str(r#"</g><g transform="translate(0 9) scale(.7)">"#);
        }
        // Official dot-grid.ts uses nine cells at desktop/Retina sizes.
        for row in 0..9 {
            for col in 0..9 {
                let x = (col as f32 + 0.5) / 9.0;
                let y = (row as f32 + 0.5) / 9.0;
                let dx = (x - 0.5).abs();
                let dy = (y - 0.5).abs();
                let inside = match shape {
                    "tablet" => dx < 0.32 && dy < 0.48 && (dx < 0.25 || dy < 0.4),
                    "hex" => dx < 0.45 && dy < 0.48 && dx + dy * 0.55 < 0.57,
                    "cloud" => {
                        (dx < 0.42 && y > 0.4 && y < 0.85)
                            || ((x - 0.5).powi(2) + (y - 0.42).powi(2) < 0.12)
                    }
                    "squircle" => dx.powi(4) + dy.powi(4) < 0.041,
                    _ => dx.powi(2) + (dy * 1.08).powi(2) < 0.22,
                };
                let eyes = (row == 3 || row == 4) && (col == 3 || col == 6);
                if inside && !eyes {
                    let opacity = (0.52 + x * 0.3 + y * 0.12).min(1.0);
                    svg.push_str(&format!(r#"<circle cx="{:.2}" cy="{:.2}" r="1.30" fill="{color}" opacity="{opacity:.2}"/>"#, x * 32.0, y * 32.0));
                }
            }
        }
    }
    if group {
        svg.push_str("</g>");
    }
    svg.push_str("</svg>");
    svg
}

#[cfg(test)]
mod tests {
    use super::fit_preview;

    #[test]
    fn previews_preserve_ratio_and_never_enlarge_thumbnails() {
        assert_eq!(fit_preview(640.0, 400.0), (320.0, 200.0));
        assert_eq!(fit_preview(80.0, 50.0), (80.0, 50.0));
        assert_eq!(fit_preview(1.0, 1.0), (1.0, 1.0));
        assert_eq!(fit_preview(400.0, 800.0), (110.0, 220.0));
    }
}
