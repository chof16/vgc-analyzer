use gpui::{
    AssetSource, Div, ImageSource, Resource, SharedString, StyledImage, Window, div, img,
    prelude::*, px, rgb,
};

use gpui_component::StyledExt;
use std::borrow::Cow;

/// Trusted, checksum-verified build assets only. Imported strings select an
/// embedded image key; they can never become a URL or a filesystem image source.
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        if let Some(path) = path.strip_prefix("showdown/") {
            return Ok(bundled_png(path));
        }
        let geometry = match path {
            "icons/chevron-down.svg" => "<path d='m6 9 6 6 6-6'/>",
            "icons/chevron-left.svg" => "<path d='m15 18-6-6 6-6'/>",
            "icons/chevron-right.svg" => "<path d='m9 18 6-6-6-6'/>",
            "icons/restart.svg" => "<path d='M3 10a9 9 0 1 1 2.6 8.4M3 4v6h6'/>",
            "icons/play.svg" => "<path d='m8 5 11 7-11 7Z'/>",
            "icons/home.svg" => "<path d='m3 10 9-7 9 7M5 9v12h5v-7h4v7h5V9'/>",
            "icons/pokeball.svg" => {
                "<circle cx='12' cy='12' r='9'/><path d='M3 12h6m6 0h6'/><circle cx='12' cy='12' r='3'/>"
            }
            "icons/sets.svg" => {
                "<rect x='7' y='7' width='14' height='14' rx='2'/><path d='M17 7V3H3v14h4M11 12h6M11 16h6'/>"
            }
            "icons/plug.svg" => "<path d='M9 3v5M15 3v5M6 8h12v3a6 6 0 0 1-12 0ZM12 17v4'/>",
            "icons/pause.svg" => "<path d='M8 5v14M16 5v14'/>",
            "icons/step-back.svg" => "<path d='M5 5v14m14-14-9 7 9 7Z'/>",
            "icons/step-forward.svg" => "<path d='M19 5v14M5 5l9 7-9 7Z'/>",
            "icons/calendar.svg" => {
                "<rect x='3' y='5' width='18' height='16' rx='2'/><path d='M16 3v4M8 3v4M3 11h18'/>"
            }
            "icons/arrow-left.svg" => "<path d='M19 12H5m7 7-7-7 7-7'/>",
            "icons/arrow-right.svg" => "<path d='M5 12h14m-7-7 7 7-7 7'/>",
            "icons/check.svg" => "<path d='m5 12 4 4L19 6'/>",
            "icons/plus.svg" => "<path d='M12 5v14M5 12h14'/>",
            "icons/edit.svg" => "<path d='m16 3 5 5-12 12H4v-5ZM14 5l5 5'/>",
            "icons/remove.svg" => "<path d='M3 6h18M9 6V3h6v3M5 6l1 15h12l1-15M10 10v7M14 10v7'/>",
            "icons/save.svg" => "<path d='M4 3h13l4 4v14H3V3ZM7 3v6h10V3M7 21v-8h10v8'/>",
            "icons/notes.svg" => "<path d='M4 3h16v18H4ZM8 7h8M8 11h8M8 15h5'/>",
            "icons/import.svg" => "<path d='M12 3v12m-5-5 5 5 5-5M4 15v6h16v-6'/>",
            "icons/link.svg" => {
                "<path d='M10 13a5 5 0 0 0 7.54 0.54l3-3a5 5 0 0 0-7.07-7.07l-1.72 1.71M14 11a5 5 0 0 0-7.54-0.54l-3 3a5 5 0 0 0 7.07 7.07l1.71-1.71'/>"
            }
            "icons/unlink.svg" => {
                "<path d='m9 15-2 2a3 3 0 0 1-4-4l3-3M15 9l2-2a3 3 0 0 1 4 4l-3 3M3 3l18 18M9 3v3M3 9h3M15 21v-3M21 15h-3'/>"
            }
            "icons/archive.svg" => "<path d='M3 3h18v5H3ZM5 8v13h14V8M9 12h6'/>",
            "icons/settings.svg" => "<path d='M4 7h16M4 17h16M8 4v6M16 14v6'/>",
            "icons/close.svg" => "<path d='m6 6 12 12M6 18 18 6'/>",
            "icons/copy.svg" => {
                "<rect x='8' y='8' width='13' height='13' rx='2'/><path d='M16 8V3H3v13h5'/>"
            }
            "icons/eye.svg" => {
                "<path d='M2 12s4-7 10-7 10 7 10 7-4 7-10 7-10-7-10-7Z'/><circle cx='12' cy='12' r='3'/>"
            }
            "icons/eye-off.svg" => {
                "<path d='m3 3 18 18M10 5h2c6 0 10 7 10 7s-1 2-3 4M6 6c-3 2-4 6-4 6s4 7 10 7c2 0 4-1 5-2'/>"
            }
            "icons/circle-x.svg" => "<circle cx='12' cy='12' r='9'/><path d='m9 9 6 6m0-6-6 6'/>",
            "icons/inbox.svg" => "<path d='M4 4h16v16H4zM4 13h5l1 3h4l1-3h5'/>",
            "icons/search.svg" => "<circle cx='10' cy='10' r='6'/><path d='m15 15 6 6'/>",
            "icons/loader.svg" | "icons/loader-circle.svg" => "<path d='M12 3a9 9 0 1 1-9 9'/>",
            _ => return Ok(None),
        };
        Ok(Some(Cow::Owned(format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='black' stroke-width='2' stroke-linecap='round' stroke-linejoin='round'>{geometry}</svg>").into_bytes())))
    }
    fn list(&self, _: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(vec![])
    }
}

fn bundled_png(path: &str) -> Option<Cow<'static, [u8]>> {
    if !crate::playback::reviewed_showdown_asset(path) {
        return None;
    }
    if path.len() > 160
        || path.contains("..")
        || !path.ends_with(".png")
        || !path
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_./-".contains(&byte))
        || !(path.starts_with("sprites/gen5/") || path == "sprites/itemicons-sheet.png")
    {
        return None;
    }
    // prepare-player validates PNG structure, CRC, dimensions and bounded pixels;
    // build.rs verifies the reviewed hashes before embedding. Recheck the header
    // and decode budget here before handing these trusted bytes to GPUI.
    let asset = crate::playback::ShowdownAssets::get(path)?;
    let bytes = asset.data.as_ref();
    if bytes.len() < 33
        || bytes.len() > 5 * 1024 * 1024
        || &bytes[..8] != b"\x89PNG\r\n\x1a\n"
        || &bytes[8..16] != b"\0\0\0\rIHDR"
    {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    if width == 0
        || height == 0
        || width > 2048
        || height > 2048
        || u64::from(width) * u64::from(height) > 4_000_000
    {
        return None;
    }
    Some(asset.data)
}

// Rendering only needs to know whether an embedded key exists. In debug builds
// rust-embed reads files, so repeating the full lookup on every field/list paint
// adds synchronous IO. Cache bounded key metadata; AssetSource::load still checks
// actual bytes and decode limits before every new image decode.
fn known_png_key(path: &str) -> bool {
    use std::{
        collections::HashMap,
        sync::{Mutex, OnceLock},
    };
    static KEYS: OnceLock<Mutex<HashMap<String, bool>>> = OnceLock::new();
    let cache = KEYS.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(cache) = cache.lock() {
        if let Some(valid) = cache.get(path) {
            return *valid;
        }
    }
    let valid = bundled_png(path).is_some();
    if path.len() <= 160 {
        if let Ok(mut cache) = cache.lock() {
            if cache.len() >= 2048 {
                cache.clear();
            }
            cache.insert(path.to_string(), valid);
        }
    }
    valid
}

pub(crate) fn species_sprite(species: &str) -> String {
    // Artwork lookup does not establish a canonical species or roster identity.
    let key: String = species
        .chars()
        .flat_map(char::to_lowercase)
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(100)
        .collect();
    let key = match key.as_str() {
        "urshifu-rapid-strike" => "urshifu-rapidstrike",
        "urshifu-single-strike" => "urshifu",
        "chi-yu" => "chiyu",
        "chien-pao" => "chienpao",
        "ting-lu" => "tinglu",
        "wo-chien" => "wochien",
        _ => &key,
    };
    let path = format!("sprites/gen5/{key}.png");
    format!(
        "showdown/{}",
        if known_png_key(&path) {
            &path
        } else {
            "sprites/gen5/0.png"
        }
    )
}

pub(crate) fn pokemon(path: &str, size: f32) -> Div {
    let key = path.trim_start_matches('/');
    let key = key
        .strip_prefix("showdown/")
        .filter(|key| known_png_key(key))
        .map(|_| key.to_string())
        .unwrap_or_else(|| "showdown/sprites/gen5/0.png".into());
    div().size(px(size)).flex_shrink_0().child(
        img(ImageSource::Resource(Resource::Embedded(key.into())))
            .size_full()
            .object_fit(gpui::ObjectFit::Contain),
    )
}

pub(crate) fn item_icon(index: u32, size: f32) -> Div {
    div()
        .relative()
        .size(px(size))
        .overflow_hidden()
        .when(index < 768, |view| {
            view.child(
                img(ImageSource::Resource(Resource::Embedded(
                    "showdown/sprites/itemicons-sheet.png".into(),
                )))
                .absolute()
                .left(px(-((index % 16) as f32 * size)))
                .top(px(-((index / 16) as f32 * size)))
                .w(px(16. * size))
                .h(px(48. * size))
                .object_fit(gpui::ObjectFit::Fill),
            )
        })
}

pub(crate) fn preview(name: &str, species: &[String], window: &Window) -> Div {
    let label_size = if window.viewport_size().width < px(760.) {
        12.
    } else {
        14.
    };
    div()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .min_w_0()
        .w_full()
        .child(
            div()
                .w_full()
                .text_size(px(20.))
                .font_semibold()
                .text_center()
                .text_color(rgb(0x202328))
                .child(name.to_string()),
        )
        .when(species.is_empty(), |view| {
            view.child("Preview not recorded")
        })
        .child(
            div()
                .flex()
                .flex_col()
                .w_full()
                .max_w(px(312.))
                .min_w_0()
                .gap_1()
                .children(species.chunks(3).take(2).map(|row| {
                    div().flex().w_full().gap_1().children((0..3).map(|column| {
                        row.get(column)
                            .map_or_else(div, |name| roster_member(name, Some(label_size)))
                            .flex_1()
                            .min_w_0()
                    }))
                })),
        )
}

pub(crate) fn roster(species: &[String]) -> Div {
    div()
        .w_full()
        .flex()
        .flex_wrap()
        .justify_center()
        .items_start()
        .gap_2()
        .children(species.chunks(3).take(2).map(|row| {
            div()
                .flex()
                .flex_shrink_0()
                .w_full()
                .max_w(px(352.))
                .min_w_0()
                .gap_2()
                .children(row.iter().map(|name| roster_member(name, None).flex_1()))
        }))
}

fn roster_member(name: &str, preview_size: Option<f32>) -> Div {
    let compact = preview_size.is_some();
    let label = if compact && name.chars().count() > 12 {
        name.split_once('-')
            .map(|(species, form)| format!("{species}-\n{form}"))
            .unwrap_or_else(|| name.to_owned())
    } else {
        name.to_owned()
    };
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .when(!compact, |view| view.gap_1())
        .child(pokemon(
            &species_sprite(name),
            if compact { 48. } else { 56. },
        ))
        .child(
            div()
                .w_full()
                .when(!compact, |view| view.min_h(px(40.)))
                .text_size(px(preview_size.unwrap_or(14.)))
                .text_center()
                .child(label),
        )
}

#[cfg(test)]
mod tests;
