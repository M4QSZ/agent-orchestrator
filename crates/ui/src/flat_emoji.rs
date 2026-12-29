// cockpit-size: Self-contained flat 2D vector emoji catalog, scanner, SVG rasterizer, and Markdown block renderer.
//! Custom Flat 2D Emoji engine for Cockpit — full Unicode / getemoji.com coverage with zero OS
//! native emoji rendering.
//!
//! Visual style: strictly 2D flat vector geometry (zero gradients, zero 3D shading) using solid
//! pastel & vibrant fills on a 32×32 viewBox, rasterized HiDPI via GPUI's built-in `SvgRenderer`
//! behind a bounded 256-entry LRU cache.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use gpui::{
    AnyElement, App, FontWeight, Hsla, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div, hsla,
    prelude::FluentBuilder as _, px,
};
use gpui_kit::component::{
    ActiveTheme as _, h_flex,
    text::{MarkdownNode, MarkdownParseContext, markdown_ast},
    v_flex,
};

use crate::readability::ui_px;

/// Maximum number of rasterized emoji bitmaps retained in the thread-local LRU cache.
pub(crate) const MAX_CACHE_ENTRIES: usize = 256;

/// Custom `TextView` block name for paragraphs/headings that contain inline flat 2D emojis.
pub(crate) const EMOJI_MARKDOWN_BLOCK_NAME: &str = "cockpit-flat-emoji-block";

/// A contiguous run of either plain text or a single Unicode emoji (including ZWJ, flags,
/// keycaps, variation selectors, and skin-tone modifiers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EmojiSegment<'a> {
    Text(&'a str),
    Emoji(&'a str),
}

#[inline]
fn is_regional_indicator(c: char) -> bool {
    matches!(c as u32, 0x1F1E6..=0x1F1FF)
}

#[inline]
fn is_skin_tone_modifier(c: char) -> bool {
    matches!(c as u32, 0x1F3FB..=0x1F3FF)
}

#[inline]
fn is_keycap_base(c: char) -> bool {
    c.is_ascii_digit() || c == '#' || c == '*'
}

#[inline]
fn is_tag_char(c: char) -> bool {
    matches!(c as u32, 0xE0020..=0xE007E)
}

/// Returns `true` for codepoints that default to Emoji presentation (UTS #51) or are universal
/// pictographic emojis even without trailing `U+FE0F`.
///
/// Deliberately excludes plain text UI punctuation such as `✓` (`2713`), `✗` (`2717`), `★` (`2605`),
/// `☆` (`2606`), `○` (`25CB`), and plain arrows (`2190..=2193`) unless explicitly paired with
/// `U+FE0F` (handled separately in `scan_emoji_at`).
#[inline]
fn is_default_emoji_codepoint(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        // Astral emoji blocks
        0x1F004
            | 0x1F0CF
            | 0x1F170..=0x1F171
            | 0x1F17E..=0x1F17F
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F201..=0x1F202
            | 0x1F21A
            | 0x1F22F
            | 0x1F232..=0x1F23A
            | 0x1F250..=0x1F251
            | 0x1F300..=0x1F5FF
            | 0x1F600..=0x1F64F
            | 0x1F680..=0x1F6FF
            | 0x1F7E0..=0x1F7EB
            | 0x1F7F0
            | 0x1F900..=0x1F9FF
            | 0x1FA00..=0x1FAFF
            // BMP emoji-presentation symbols & pictographs
            | 0x203C
            | 0x2049
            | 0x231A..=0x231B
            | 0x2328
            | 0x23CF
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x25FD..=0x25FE
            | 0x2600..=0x2604
            | 0x260E
            | 0x2611
            | 0x2614..=0x2615
            | 0x2618
            | 0x261D
            | 0x2620
            | 0x2622..=0x2623
            | 0x2626
            | 0x262A
            | 0x262E..=0x262F
            | 0x2638..=0x263A
            | 0x2640
            | 0x2642
            | 0x2648..=0x2653
            | 0x265F..=0x2660
            | 0x2663
            | 0x2665..=0x2666
            | 0x2668
            | 0x267B
            | 0x267E..=0x267F
            | 0x2692..=0x2697
            | 0x2699
            | 0x269B..=0x269C
            | 0x26A0..=0x26A1
            | 0x26A7
            | 0x26AA..=0x26AB
            | 0x26B0..=0x26B1
            | 0x26BD..=0x26BE
            | 0x26C4..=0x26C5
            | 0x26C8
            | 0x26CE..=0x26CF
            | 0x26D1
            | 0x26D3..=0x26D4
            | 0x26E9..=0x26EA
            | 0x26F0..=0x26F5
            | 0x26F7..=0x26FA
            | 0x26FD
            | 0x2702
            | 0x2705
            | 0x2708..=0x270D
            | 0x270F
            | 0x2712
            | 0x2714
            | 0x2716
            | 0x271D
            | 0x2721
            | 0x2728
            | 0x2733..=0x2734
            | 0x2744
            | 0x2747
            | 0x274C
            | 0x274E
            | 0x2753..=0x2755
            | 0x2757
            | 0x2763..=0x2764
            | 0x2795..=0x2797
            | 0x27A1
            | 0x27B0
            | 0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B07
            | 0x2B1B..=0x2B1C
            | 0x2B50
            | 0x2B55
            | 0x3030
            | 0x303D
            | 0x3297
            | 0x3299
    )
}

/// Returns `true` for BMP symbols that become emojis when explicitly followed by `U+FE0F`.
#[inline]
fn is_fe0f_emoji_candidate(c: char) -> bool {
    let cp = c as u32;
    matches!(
        cp,
        0x00A9
            | 0x00AE
            | 0x2122
            | 0x2139
            | 0x2194..=0x21AA
            | 0x25AA..=0x25FE
            | 0x2600..=0x27BF
            | 0x2934..=0x2935
            | 0x2B05..=0x2B55
    )
}

/// Attempts to consume one complete Unicode emoji sequence starting at byte offset `start` in `text`.
/// Returns `Some(end_byte_offset)` if an emoji sequence starts here.
fn scan_emoji_at(text: &str, start: usize) -> Option<usize> {
    let slice = &text[start..];
    let mut chars = slice.char_indices().peekable();
    let (_, first) = chars.next()?;
    let mut end = first.len_utf8();

    // 1. Keycap sequence: [0-9#*] + optional FE0F + U+20E3
    if is_keycap_base(first) {
        let mut look = chars.clone();
        if let Some((_, next_c)) = look.next() {
            if next_c == '\u{FE0F}' {
                if let Some((i3, c3)) = look.next()
                    && c3 == '\u{20E3}'
                {
                    return Some(start + i3 + c3.len_utf8());
                }
            } else if next_c == '\u{20E3}' {
                return Some(start + end + next_c.len_utf8());
            }
        }
        return None;
    }

    // 2. Regional Indicator flag pair: two consecutive U+1F1E6..=U+1F1FF
    if is_regional_indicator(first) {
        if let Some((i2, c2)) = chars.peek().copied()
            && is_regional_indicator(c2)
        {
            return Some(start + i2 + c2.len_utf8());
        }
        return None;
    }

    // 3. Subdivision flag tag sequence: U+1F3F4 + tag chars + U+E007F
    if first == '\u{1F3F4}' {
        let mut look = chars.clone();
        let mut tag_end = None;
        let mut saw_tag = false;
        for (idx, ch) in look.by_ref() {
            if is_tag_char(ch) {
                saw_tag = true;
            } else if saw_tag && ch == '\u{E007F}' {
                tag_end = Some(start + idx + ch.len_utf8());
                break;
            } else {
                break;
            }
        }
        if let Some(te) = tag_end {
            return Some(te);
        }
    }

    // 4. Standard emoji base (or BMP symbol explicitly upgraded by U+FE0F)
    let is_base = if is_default_emoji_codepoint(first) {
        // Respect explicit text presentation selector U+FE0E on BMP symbols.
        if (first as u32) < 0x1F000
            && chars.peek().is_some_and(|&(_, next_c)| next_c == '\u{FE0E}')
        {
            return None;
        }
        true
    } else if is_fe0f_emoji_candidate(first) {
        chars.peek().is_some_and(|&(_, next_c)| next_c == '\u{FE0F}')
    } else {
        false
    };

    if !is_base {
        return None;
    }

    // Consume trailing variation selector, skin tone modifier, keycap combiner, and ZWJ chains.
    loop {
        if let Some(&(idx, ch)) = chars.peek() {
            if ch == '\u{FE0F}' || is_skin_tone_modifier(ch) || ch == '\u{20E3}' {
                end = idx + ch.len_utf8();
                chars.next();
                continue;
            }
            if ch == '\u{200D}' {
                // Only consume ZWJ if another emoji-like base follows it.
                let mut look = chars.clone();
                look.next(); // skip ZWJ
                if let Some((next_idx, next_ch)) = look.next()
                    && (is_default_emoji_codepoint(next_ch)
                        || is_fe0f_emoji_candidate(next_ch)
                        || is_regional_indicator(next_ch))
                {
                    chars.next(); // consume ZWJ
                    chars.next(); // consume joined base
                    end = next_idx + next_ch.len_utf8();
                    continue;
                }
            }
        }
        break;
    }

    Some(start + end)
}

/// Fast-path check for whether `text` contains any Unicode emoji sequence.
pub(crate) fn contains_emoji(text: &str) -> bool {
    if text.is_ascii() {
        return false;
    }
    let mut i = 0;
    while i < text.len() {
        if scan_emoji_at(text, i).is_some() {
            return true;
        }
        let ch = text[i..].chars().next().unwrap();
        i += ch.len_utf8();
    }
    false
}

/// Splits `text` into alternating `Text` and `Emoji` runs, preserving every byte losslessly.
pub(crate) fn split_emoji_runs(text: &str) -> Vec<EmojiSegment<'_>> {
    if text.is_empty() {
        return Vec::new();
    }
    if text.is_ascii() {
        return vec![EmojiSegment::Text(text)];
    }
    let mut out = Vec::new();
    let mut text_start = 0usize;
    let mut i = 0usize;
    while i < text.len() {
        if let Some(emoji_end) = scan_emoji_at(text, i) {
            if i > text_start {
                out.push(EmojiSegment::Text(&text[text_start..i]));
            }
            out.push(EmojiSegment::Emoji(&text[i..emoji_end]));
            i = emoji_end;
            text_start = emoji_end;
        } else {
            let ch = text[i..].chars().next().unwrap();
            i += ch.len_utf8();
        }
    }
    if text_start < text.len() {
        out.push(EmojiSegment::Text(&text[text_start..]));
    }
    out
}

/// Flat 2D skin tone color replacement for Fitzpatrick modifiers U+1F3FB..=U+1F3FF.
fn extract_skin_tone_hex(emoji: &str) -> Option<&'static str> {
    for c in emoji.chars() {
        match c {
            '\u{1F3FB}' => return Some("#FFE1C9"),
            '\u{1F3FC}' => return Some("#F3C49B"),
            '\u{1F3FD}' => return Some("#D69B6C"),
            '\u{1F3FE}' => return Some("#A86B43"),
            '\u{1F3FF}' => return Some("#6E4228"),
            _ => {}
        }
    }
    None
}

/// Strips `U+FE0F` and skin tone modifiers to obtain the canonical lookup key for our hand-crafted
/// flat 2D SVG catalog.
fn canonical_emoji_key(emoji: &str) -> String {
    emoji
        .chars()
        .filter(|&c| c != '\u{FE0F}' && !is_skin_tone_modifier(c))
        .collect()
}

/// Wraps inner flat 2D SVG shapes in a standard 32×32 `<svg>` container.
fn wrap_svg(inner: &str) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none">{inner}</svg>"##
    )
}

/// Hand-crafted catalog of 95+ crisp, strictly flat 2D vector emojis (no gradients, no 3D shading).
fn lookup_handcrafted_svg(key: &str) -> Option<&'static str> {
    Some(match key {
        // ── Expressive Faces (Sakura / Sunny / Pastel Flat 2D style) ──────────────────────────
        "😀" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11" cy="13" r="1.8" fill="#22242E"/><circle cx="21" cy="13" r="1.8" fill="#22242E"/><path d="M9.5 18.5C10.5 23 13 24.8 16 24.8C19 24.8 21.5 23 22.5 18.5H9.5Z" fill="#22242E"/><path d="M11 18.5H21V20.5H11V18.5Z" fill="#FFFFFF"/><path d="M12.5 22.8C13.5 21.8 18.5 21.8 19.5 22.8C18.5 24.2 13.5 24.2 12.5 22.8Z" fill="#FF7A96"/></svg>"##,
        "😃" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><ellipse cx="11" cy="12.5" rx="1.7" ry="2.4" fill="#22242E"/><ellipse cx="21" cy="12.5" rx="1.7" ry="2.4" fill="#22242E"/><path d="M9.5 18C10.6 22.8 13.2 24.8 16 24.8C18.8 24.8 21.4 22.8 22.5 18H9.5Z" fill="#22242E"/><path d="M11 18H21V20H11V18Z" fill="#FFFFFF"/><ellipse cx="16" cy="23.2" rx="3.2" ry="1.4" fill="#FF7A96"/></svg>"##,
        "😄" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 13.5C9.5 10.8 12.5 10.8 13.5 13.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M18.5 13.5C19.5 10.8 22.5 10.8 23.5 13.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><circle cx="8" cy="17" r="2.2" fill="#FF7A96" fill-opacity="0.55"/><circle cx="24" cy="17" r="2.2" fill="#FF7A96" fill-opacity="0.55"/><path d="M10 18.2C11 22.8 13.4 24.5 16 24.5C18.6 24.5 21 22.8 22 18.2H10Z" fill="#22242E"/><path d="M11.3 18.2H20.7V20H11.3V18.2Z" fill="#FFFFFF"/><ellipse cx="16" cy="23" rx="3" ry="1.3" fill="#FF7A96"/></svg>"##,
        "😁" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 13.2C9.5 10.5 12.5 10.5 13.5 13.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M18.5 13.2C19.5 10.5 22.5 10.5 23.5 13.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><rect x="9" y="17.5" width="14" height="5.5" rx="2.75" fill="#FFFFFF" stroke="#22242E" stroke-width="1.8"/><path d="M9.5 20.2H22.5" stroke="#22242E" stroke-width="1.4"/></svg>"##,
        "😆" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 10.5L13 13L8.5 15.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/><path d="M23.5 10.5L19 13L23.5 15.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"/><path d="M9.5 18.5C10.8 23.2 13.3 25 16 25C18.7 25 21.2 23.2 22.5 18.5H9.5Z" fill="#22242E"/><ellipse cx="16" cy="23.2" rx="3.4" ry="1.5" fill="#FF7A96"/></svg>"##,
        "😅" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 13.5C9.5 11 12.5 11 13.5 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M18.5 13.5C19.5 11 22.5 11 23.5 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M10 18.5C11 22.6 13.4 24.4 16 24.4C18.6 24.4 21 22.6 22 18.5H10Z" fill="#22242E"/><path d="M11.3 18.5H20.7V20.2H11.3V18.5Z" fill="#FFFFFF"/><path d="M26 5.5C26 5.5 29.5 9.8 29.5 12C29.5 13.9 27.9 15.5 26 15.5C24.1 15.5 22.5 13.9 22.5 12C22.5 9.8 26 5.5 26 5.5Z" fill="#4CC2FF"/></svg>"##,
        "😂" | "🤣" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 13.2C9.8 10.6 12.4 10.6 13.7 13.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M18.3 13.2C19.6 10.6 22.2 10.6 23.5 13.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M9.5 18C10.8 23.2 13.4 25 16 25C18.6 25 21.2 23.2 22.5 18H9.5Z" fill="#22242E"/><path d="M11 18H21V20H11V18Z" fill="#FFFFFF"/><ellipse cx="16" cy="23.2" rx="3.2" ry="1.4" fill="#FF7A96"/><path d="M5.5 14C3 16 2 18.5 3.4 20C4.8 21.4 7.3 20.4 8.2 18.2C8.7 16.8 7.4 14.5 5.5 14Z" fill="#4CC2FF"/><path d="M26.5 14C29 16 30 18.5 28.6 20C27.2 21.4 24.7 20.4 23.8 18.2C23.3 16.8 24.6 14.5 26.5 14Z" fill="#4CC2FF"/></svg>"##,
        "😊" | "☺" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="7.8" cy="18" r="2.6" fill="#FF7A96" fill-opacity="0.65"/><circle cx="24.2" cy="18" r="2.6" fill="#FF7A96" fill-opacity="0.65"/><path d="M8.8 14C9.8 11.4 12.6 11.4 13.6 14" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M18.4 14C19.4 11.4 22.2 11.4 23.2 14" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M11.5 19.5C13 22 19 22 20.5 19.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "🙂" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><path d="M11 19.5C12.8 22 19.2 22 21 19.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "🙃" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11.2" cy="18.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="18.5" r="1.8" fill="#22242E"/><path d="M11 12.5C12.8 10 19.2 10 21 12.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "😉" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11" cy="13.5" r="1.9" fill="#22242E"/><path d="M18.2 13.8C19.3 11.4 22.1 11.4 23.2 13.8" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><circle cx="8" cy="17.8" r="2.2" fill="#FF7A96" fill-opacity="0.5"/><path d="M11 19.5C13 22.4 19.2 22.4 21.2 19.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "😘" | "😗" | "😙" | "😚" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="10.8" cy="13.2" r="1.8" fill="#22242E"/><path d="M18.2 13.5C19.3 11.2 22 11.2 23 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M14.2 18.8C15.5 18 17 18.8 15.8 20.1C17.2 21.2 15.5 22.4 14.2 21.5" stroke="#22242E" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/><path d="M24 19.5C22.4 18 20 19.2 20.2 21.2C20.4 23 24 25.2 24 25.2C24 25.2 27.6 23 27.8 21.2C28 19.2 25.6 18 24 19.5Z" fill="#F2443A"/></svg>"##,
        "😍" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M10.5 11.2C9.2 9.6 6.8 10.6 7 12.6C7.2 14.4 10.5 16.4 10.5 16.4C10.5 16.4 13.8 14.4 14 12.6C14.2 10.6 11.8 9.6 10.5 11.2Z" fill="#F2443A"/><path d="M21.5 11.2C20.2 9.6 17.8 10.6 18 12.6C18.2 14.4 21.5 16.4 21.5 16.4C21.5 16.4 24.8 14.4 25 12.6C25.2 10.6 22.8 9.6 21.5 11.2Z" fill="#F2443A"/><path d="M10.5 19.5C11.5 23.2 13.8 24.6 16 24.6C18.2 24.6 20.5 23.2 21.5 19.5H10.5Z" fill="#22242E"/><ellipse cx="16" cy="23.2" rx="2.8" ry="1.2" fill="#FF7A96"/></svg>"##,
        "🥰" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13.5" fill="#FFDC4A"/><circle cx="8.2" cy="18.2" r="2.5" fill="#FF7A96" fill-opacity="0.65"/><circle cx="23.8" cy="18.2" r="2.5" fill="#FF7A96" fill-opacity="0.65"/><path d="M9.2 14.2C10.2 11.8 12.8 11.8 13.8 14.2" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M18.2 14.2C19.2 11.8 21.8 11.8 22.8 14.2" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M12 19.5C13.5 21.8 18.5 21.8 20 19.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M6.5 7.5C5.5 6.3 3.5 7.2 3.8 8.8C4 10 6.5 11.5 6.5 11.5C6.5 11.5 9 10 9.2 8.8C9.5 7.2 7.5 6.3 6.5 7.5Z" fill="#F2443A"/><path d="M25.8 7C24.8 5.8 22.8 6.7 23.1 8.3C23.3 9.5 25.8 11 25.8 11C25.8 11 28.3 9.5 28.5 8.3C28.8 6.7 26.8 5.8 25.8 7Z" fill="#FF7A96"/><path d="M16 25C15 23.8 13 24.7 13.3 26.3C13.5 27.5 16 29 16 29C16 29 18.5 27.5 18.7 26.3C19 24.7 17 23.8 16 25Z" fill="#F2443A"/></svg>"##,
        "🤩" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M10.2 8.2L11.4 11L14.4 11.3L12.1 13.3L12.8 16.2L10.2 14.6L7.6 16.2L8.3 13.3L6 11.3L9 11L10.2 8.2Z" fill="#F2443A"/><path d="M21.8 8.2L23 11L26 11.3L23.7 13.3L24.4 16.2L21.8 14.6L19.2 16.2L19.9 13.3L17.6 11.3L20.6 11L21.8 8.2Z" fill="#F2443A"/><path d="M10 19.2C11 23.5 13.5 25 16 25C18.5 25 21 23.5 22 19.2H10Z" fill="#22242E"/><path d="M11.4 19.2H20.6V21H11.4V19.2Z" fill="#FFFFFF"/></svg>"##,
        "🤔" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="15.5" r="13.5" fill="#FFDC4A"/><path d="M8.5 10.5C9.8 9.2 12 9 13.5 10" stroke="#22242E" stroke-width="1.9" stroke-linecap="round"/><path d="M18.5 11.5C20 11 22 11.2 23.5 12" stroke="#22242E" stroke-width="1.9" stroke-linecap="round"/><circle cx="11.2" cy="13.5" r="1.7" fill="#22242E"/><circle cx="20.8" cy="14" r="1.7" fill="#22242E"/><path d="M13 19.8C15 19.2 17.8 19.2 19.5 19.8" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M9.5 23.5C9.5 21.8 11 20.8 12.8 21.2L15.8 22C16.8 22.3 17.2 23.4 16.6 24.3L14.8 27.5C13.8 29 11.2 29.2 10 27.8L9.5 23.5Z" fill="#FFB83D"/></svg>"##,
        "😮" | "😲" | "😱" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11" cy="12.5" r="2.2" fill="#22242E"/><circle cx="21" cy="12.5" r="2.2" fill="#22242E"/><circle cx="10.4" cy="11.8" r="0.7" fill="#FFFFFF"/><circle cx="20.4" cy="11.8" r="0.7" fill="#FFFFFF"/><ellipse cx="16" cy="21.2" rx="3.4" ry="4.4" fill="#22242E"/></svg>"##,
        "😌" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="8" cy="18" r="2.3" fill="#FF7A96" fill-opacity="0.55"/><circle cx="24" cy="18" r="2.3" fill="#FF7A96" fill-opacity="0.55"/><path d="M8.8 13.5C9.8 15.8 12.6 15.8 13.6 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M18.4 13.5C19.4 15.8 22.2 15.8 23.2 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M12.2 20C13.8 21.8 18.2 21.8 19.8 20" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/></svg>"##,
        "😢" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><path d="M11.5 22C13 19.6 19 19.6 20.5 22" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M22.5 16.2C22.5 16.2 25.2 19.5 25.2 21.2C25.2 22.7 24 23.9 22.5 23.9C21 23.9 19.8 22.7 19.8 21.2C19.8 19.5 22.5 16.2 22.5 16.2Z" fill="#4CC2FF"/></svg>"##,
        "😭" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><rect x="8.6" y="14" width="3.8" height="14.2" rx="1.9" fill="#4CC2FF"/><rect x="19.6" y="14" width="3.8" height="14.2" rx="1.9" fill="#4CC2FF"/><path d="M8.5 13.8H13.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M18.5 13.8H23.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><ellipse cx="16" cy="21.5" rx="3.2" ry="3.8" fill="#22242E"/><ellipse cx="16" cy="23.4" rx="2" ry="1.1" fill="#FF7A96"/></svg>"##,
        "😠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFB83D"/><path d="M8.5 10.5L13.8 12.8" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M23.5 10.5L18.2 12.8" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><circle cx="11.2" cy="14.8" r="1.7" fill="#22242E"/><circle cx="20.8" cy="14.8" r="1.7" fill="#22242E"/><path d="M11.5 22.2C13.2 19.6 18.8 19.6 20.5 22.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "😡" | "🤬" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#F2443A"/><path d="M8.5 10.5L13.8 13" stroke="#22242E" stroke-width="2.3" stroke-linecap="round"/><path d="M23.5 10.5L18.2 13" stroke="#22242E" stroke-width="2.3" stroke-linecap="round"/><circle cx="11.2" cy="15" r="1.8" fill="#22242E"/><circle cx="20.8" cy="15" r="1.8" fill="#22242E"/><path d="M11 22.5C13 19.5 19 19.5 21 22.5" stroke="#22242E" stroke-width="2.3" stroke-linecap="round"/></svg>"##,
        "😈" | "👿" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M7 9.5L4.5 3.5L11.5 6.8Z" fill="#AC72F5"/><path d="M25 9.5L27.5 3.5L20.5 6.8Z" fill="#AC72F5"/><circle cx="16" cy="16.5" r="13.2" fill="#AC72F5"/><path d="M9.5 12L13.8 13.8" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M22.5 12L18.2 13.8" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><circle cx="11.5" cy="15.5" r="1.6" fill="#22242E"/><circle cx="20.5" cy="15.5" r="1.6" fill="#22242E"/><path d="M10.8 20.2C13 23 19 23 21.2 20.2" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/></svg>"##,
        "🥺" | "😳" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="7.6" cy="18.2" r="2.7" fill="#FF7A96" fill-opacity="0.72"/><circle cx="24.4" cy="18.2" r="2.7" fill="#FF7A96" fill-opacity="0.72"/><circle cx="11" cy="13.5" r="3" fill="#22242E"/><circle cx="21" cy="13.5" r="3" fill="#22242E"/><circle cx="10" cy="12.4" r="1.1" fill="#FFFFFF"/><circle cx="20" cy="12.4" r="1.1" fill="#FFFFFF"/><circle cx="12.2" cy="14.6" r="0.6" fill="#FFFFFF"/><circle cx="22.2" cy="14.6" r="0.6" fill="#FFFFFF"/><path d="M13 21.8C14.5 20.2 17.5 20.2 19 21.8" stroke="#22242E" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "😎" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><rect x="4.5" y="10.2" width="10.2" height="6.6" rx="2.4" fill="#22242E"/><rect x="17.3" y="10.2" width="10.2" height="6.6" rx="2.4" fill="#22242E"/><path d="M14.5 12.2H17.5" stroke="#22242E" stroke-width="2.2"/><path d="M7 12.2L9.5 14.5" stroke="#4CC2FF" stroke-width="1.4" stroke-linecap="round"/><path d="M19.8 12.2L22.3 14.5" stroke="#4CC2FF" stroke-width="1.4" stroke-linecap="round"/><path d="M11.5 20.5C13.5 22.8 18.8 22.8 20.8 20" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "🤓" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="10.5" cy="13.5" r="4.2" fill="#FFFFFF" stroke="#22242E" stroke-width="2"/><circle cx="21.5" cy="13.5" r="4.2" fill="#FFFFFF" stroke="#22242E" stroke-width="2"/><path d="M14.7 13.5H17.3" stroke="#22242E" stroke-width="2"/><circle cx="10.8" cy="13.5" r="1.4" fill="#22242E"/><circle cx="21.2" cy="13.5" r="1.4" fill="#22242E"/><path d="M11 20C13 22.4 19 22.4 21 20" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><rect x="13.8" y="20.8" width="2.1" height="2.6" rx="0.5" fill="#FFFFFF" stroke="#22242E" stroke-width="1.1"/><rect x="16.1" y="20.8" width="2.1" height="2.6" rx="0.5" fill="#FFFFFF" stroke="#22242E" stroke-width="1.1"/></svg>"##,
        "😴" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="15" cy="17" r="13" fill="#FFDC4A"/><path d="M8.5 16.5C9.5 18.5 12 18.5 13 16.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M17 16.5C18 18.5 20.5 18.5 21.5 16.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><circle cx="15" cy="22.5" r="2.2" fill="#22242E"/><path d="M21 5H27L21 10.5H27" stroke="#4CC2FF" stroke-width="2.1" stroke-linecap="round" stroke-linejoin="round"/><path d="M25.5 12H29.5L25.5 15.5H29.5" stroke="#4CC2FF" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        "🥳" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="17.5" r="12.5" fill="#FFDC4A"/><path d="M10 9.5L16 2.5L22 9.5Z" fill="#AC72F5"/><circle cx="16" cy="2.6" r="1.8" fill="#FF7A96"/><path d="M10 16.5C10.8 14.5 13 14.5 13.8 16.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.2 16.5C19 14.5 21.2 14.5 22 16.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M15.5 22L26 25.5L24.8 28.2L14.5 23.6Z" fill="#4CC2FF"/><circle cx="5.5" cy="8" r="1.5" fill="#0EC7B0"/><circle cx="27" cy="9.5" r="1.5" fill="#F2443A"/><circle cx="5" cy="22" r="1.4" fill="#FFB3CC"/></svg>"##,
        "😐" | "😑" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><path d="M11 20.8H21" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "😏" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="12" cy="13.5" r="1.8" fill="#22242E"/><circle cx="21.5" cy="13.5" r="1.8" fill="#22242E"/><path d="M12.5 21C16 21.6 19.8 20.6 21.8 18.6" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/></svg>"##,
        "😵" | "😵\u{200D}💫" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.8 11L13.2 15.4M13.2 11L8.8 15.4" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M18.8 11L23.2 15.4M23.2 11L18.8 15.4" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><ellipse cx="16" cy="21.5" rx="3" ry="3.2" fill="#22242E"/></svg>"##,
        "🫠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 4C9.5 4 4.5 9.2 4.5 15.5C4.5 19.5 3 22 3 24C3 26.8 8.8 28.5 16 28.5C23.2 28.5 29 26.8 29 24C29 22 27.5 19.5 27.5 15.5C27.5 9.2 22.5 4 16 4Z" fill="#FFDC4A"/><circle cx="11.5" cy="14" r="1.7" fill="#22242E"/><circle cx="20.5" cy="15.5" r="1.7" fill="#22242E"/><path d="M11 20.5C13.5 22.5 18.8 22.5 21 21" stroke="#22242E" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "🤯" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="18.5" r="11.5" fill="#FFDC4A"/><circle cx="10.5" cy="8.5" r="5" fill="#FFB3CC"/><circle cx="21.5" cy="8.5" r="5" fill="#FFB3CC"/><circle cx="16" cy="6.5" r="5.5" fill="#F2443A"/><circle cx="12" cy="18" r="1.7" fill="#22242E"/><circle cx="20" cy="18" r="1.7" fill="#22242E"/><ellipse cx="16" cy="23.5" rx="2.6" ry="3.2" fill="#22242E"/></svg>"##,
        "🫡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="15" cy="16.5" r="13" fill="#FFDC4A"/><circle cx="10.8" cy="14.8" r="1.7" fill="#22242E"/><circle cx="19.2" cy="14.8" r="1.7" fill="#22242E"/><path d="M11.5 20.8C13.2 22.2 17 22.2 18.8 20.8" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.5 9.5L28 7.5L29.5 11.2L20 13.5Z" fill="#FFB83D"/></svg>"##,
        "🤗" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="15.5" r="13.2" fill="#FFDC4A"/><path d="M9.5 13C10.5 10.8 12.8 10.8 13.8 13" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.2 13C19.2 10.8 21.5 10.8 22.5 13" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M11.8 18.2C13.5 20.6 18.5 20.6 20.2 18.2" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><circle cx="7.5" cy="23.5" r="4.2" fill="#FFB83D"/><circle cx="24.5" cy="23.5" r="4.2" fill="#FFB83D"/></svg>"##,
        "🤭" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="8" cy="17.5" r="2.3" fill="#FF7A96" fill-opacity="0.6"/><circle cx="24" cy="17.5" r="2.3" fill="#FF7A96" fill-opacity="0.6"/><path d="M9 13.5C10 11.2 12.5 11.2 13.5 13.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.5 13.5C19.5 11.2 22 11.2 23 13.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><rect x="11.5" y="19.5" width="9" height="7" rx="3.5" fill="#FFB83D"/></svg>"##,
        "😇" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="17.5" r="12.5" fill="#FFDC4A"/><ellipse cx="16" cy="5.5" rx="9.5" ry="2.8" stroke="#4CC2FF" stroke-width="2.4"/><path d="M9.5 16.2C10.5 14 12.8 14 13.8 16.2" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.2 16.2C19.2 14 21.5 14 22.5 16.2" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M11.8 21.2C13.5 23.4 18.5 23.4 20.2 21.2" stroke="#22242E" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "😋" | "😜" | "😝" | "😛" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><circle cx="11" cy="13.2" r="1.9" fill="#22242E"/><path d="M18.5 13.5C19.5 11.2 22 11.2 23 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M10.5 19.2C12.5 22 19.5 22 21.5 19.2" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M13 20.8H19V24.5C19 26.2 17.7 27.5 16 27.5C14.3 27.5 13 26.2 13 24.5V20.8Z" fill="#FF7A96"/></svg>"##,
        "🤨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.5 11.8H13.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M18.2 10.5C19.8 8.8 22.2 8.8 23.8 10.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><circle cx="11" cy="14.8" r="1.7" fill="#22242E"/><circle cx="21" cy="14.5" r="1.7" fill="#22242E"/><path d="M12 21.5C14 20.5 18 20.5 20 21.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/></svg>"##,
        "😔" | "😞" | "☹" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.8 14C9.8 16.2 12.6 16.2 13.6 14" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M18.4 14C19.4 16.2 22.2 16.2 23.2 14" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M12 22C13.8 20 18.2 20 20 22" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/></svg>"##,
        "😤" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#FFDC4A"/><path d="M8.8 11.5L13.5 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M23.2 11.5L18.5 13.5" stroke="#22242E" stroke-width="2.1" stroke-linecap="round"/><path d="M12.5 20C14 18.6 18 18.6 19.5 20" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M12.5 18L7.5 23.5C6.5 24.5 7.5 26 9 25.2L13.5 20Z" fill="#E6ECF8"/><path d="M19.5 18L24.5 23.5C25.5 24.5 24.5 26 23 25.2L18.5 20Z" fill="#E6ECF8"/></svg>"##,
        "🥶" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#4CC2FF"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><rect x="10" y="19" width="12" height="4.5" rx="2" fill="#FFFFFF" stroke="#22242E" stroke-width="1.6"/><path d="M13 19V23.5M16 19V23.5M19 19V23.5" stroke="#22242E" stroke-width="1.2"/></svg>"##,
        "🥵" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="14" fill="#F2443A"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><path d="M11 20.5H21" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M13.5 20.5H18.5V24.5C18.5 25.9 17.4 27 16 27C14.6 27 13.5 25.9 13.5 24.5V20.5Z" fill="#FFB3CC"/><path d="M25.5 7C25.5 7 28 10.2 28 11.8C28 13.1 26.9 14.2 25.5 14.2C24.1 14.2 23 13.1 23 11.8C23 10.2 25.5 7 25.5 7Z" fill="#4CC2FF"/></svg>"##,
        "😮\u{200D}💨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="14" cy="16" r="12.5" fill="#FFDC4A"/><path d="M8.5 14C9.5 15.8 11.8 15.8 12.8 14" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><path d="M15.8 14C16.8 15.8 19.1 15.8 20.1 14" stroke="#22242E" stroke-width="2" stroke-linecap="round"/><circle cx="15.5" cy="20.5" r="2.2" fill="#22242E"/><circle cx="23.5" cy="21" r="3.6" fill="#E6ECF8"/><circle cx="27.5" cy="19.5" r="3" fill="#E6ECF8"/><circle cx="26.5" cy="23.5" r="2.5" fill="#E6ECF8"/></svg>"##,

        // ── Gestures & Hands (use #FFD5C2 as replaceable skin fill) ───────────────────────────
        "👍" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="14" width="6" height="13" rx="2.5" fill="#4CC2FF"/><path d="M11 14L14.5 6C15.2 4.5 17.5 4.8 17.8 6.5L18.2 12H24.2C26.2 12 27.6 13.8 27.2 15.8L25.4 24C25 25.8 23.4 27 21.6 27H11V14Z" fill="#FFD5C2"/></svg>"##,
        "👎" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="5" width="6" height="13" rx="2.5" fill="#4CC2FF"/><path d="M11 18L14.5 26C15.2 27.5 17.5 27.2 17.8 25.5L18.2 20H24.2C26.2 20 27.6 18.2 27.2 16.2L25.4 8C25 6.2 23.4 5 21.6 5H11V18Z" fill="#FFD5C2"/></svg>"##,
        "👏" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M10 15L15 7C16 5.6 18.2 6.5 17.6 8.2L14.5 14L20.5 9C21.8 8 23.5 9.5 22.4 10.8L16.5 18L22.2 14.5C23.5 13.8 24.8 15.5 23.5 16.6L16.2 24.5C13.5 27.2 9.2 26.8 7.5 23.8C6 21 7.5 17.8 10 15Z" fill="#FFD5C2"/><path d="M8 5L9.5 8.5M14 3.5L14.2 7M5 9.5L8.2 11.2" stroke="#FFB83D" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "👋" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M9 15V9.5C9 8.2 11 8.2 11 9.5V14.5V7.5C11 6.2 13.4 6.2 13.4 7.5V14.5V6.8C13.4 5.5 15.8 5.5 15.8 6.8V14.5V8.5C15.8 7.2 18.2 7.2 18.2 8.5V16.5L21 13.5C22.2 12.4 24 13.8 23 15.4L19.5 22.8C18.2 25.6 15.5 27.2 12.6 27.2C8.8 27.2 6.5 24.2 6.5 20.5V15H9Z" fill="#FFD5C2"/><path d="M23.5 7.5C25.5 8.5 27 10.5 27.5 12.5M26 5C28 6.2 29.5 8 30 10" stroke="#4CC2FF" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "👌" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M13 6C13 4.8 15.2 4.8 15.2 6V14.5M16.2 5C16.2 3.8 18.5 3.8 18.5 5V14.5M19.5 7C19.5 5.8 21.8 5.8 21.8 7V18C21.8 23.2 18.2 27 13.5 27C9 27 6.5 23.6 6.5 19.5C6.5 15.8 9.2 13.5 12.5 13.5H15.5" fill="#FFD5C2"/><circle cx="12" cy="19" r="3.4" fill="#FFFFFF" stroke="#22242E" stroke-width="2"/></svg>"##,
        "🙏" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M15.4 6.5L10.2 18.5C9.5 20.2 10.5 22.2 12.2 22.8L15.4 24V6.5Z" fill="#FFD5C2"/><path d="M16.6 6.5L21.8 18.5C22.5 20.2 21.5 22.2 19.8 22.8L16.6 24V6.5Z" fill="#FFB83D"/><path d="M8 22.5L13.5 24.5L11.5 28.5L6 26.5Z" fill="#4CC2FF"/><path d="M24 22.5L18.5 24.5L20.5 28.5L26 26.5Z" fill="#4CC2FF"/><path d="M16 3V5.5M10 4.5L11.5 6.5M22 4.5L20.5 6.5" stroke="#FFDC4A" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "💪" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M8 10C6.5 10 5.5 11.2 5.5 12.8V21.5C5.5 24.8 8.2 27.2 11.8 27.2H22.5C25.5 27.2 27.8 24.8 27.8 21.8C27.8 18.5 25.2 16 21.5 16C19 16 16.8 17 15.5 18.5L12.5 12.5C11.8 11 10 10 8 10Z" fill="#FFD5C2"/><path d="M16.5 19.5C18 17.8 21 17.5 23 19" stroke="#22242E" stroke-width="1.8" stroke-linecap="round"/></svg>"##,
        "✌" | "🤞" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M11 6.5C10.5 5.2 12.8 4.4 13.4 5.8L16 13.5L18.6 5.8C19.2 4.4 21.5 5.2 21 6.5L18.5 15.2H21.2C22.6 15.2 23.5 16.5 23.2 18L22 23.8C21.4 26 19.4 27.5 16.8 27.5H13.8C10.5 27.5 8.5 25 8.5 21.8V16.5C8.5 15 9.8 14 11.2 14L11 6.5Z" fill="#FFD5C2"/></svg>"##,
        "👉" | "👈" | "👆" | "👇" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="11" width="16" height="12" rx="4.5" fill="#FFD5C2"/><rect x="14" y="11" width="14" height="5" rx="2.5" fill="#FFD5C2"/><path d="M15 17.5H20M15 20.5H19" stroke="#22242E" stroke-width="1.5" stroke-linecap="round"/></svg>"##,
        "🫶" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 11.2C13 7.5 7 9.2 7.2 14C7.5 18.5 16 24.5 16 24.5C16 24.5 24.5 18.5 24.8 14C25 9.2 19 7.5 16 11.2Z" fill="#FF7A96"/><path d="M5 17C5 11.5 9.5 8 14.5 9.5L12 12.5C9.5 12 8 14 8.2 17L11 23H7.5L5 17Z" fill="#FFD5C2"/><path d="M27 17C27 11.5 22.5 8 17.5 9.5L20 12.5C22.5 12 24 14 23.8 17L21 23H24.5L27 17Z" fill="#FFD5C2"/></svg>"##,
        "🙌" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5 15.5V9.5C5 8.2 7 8.2 7 9.5V14V8C7 6.8 9 6.8 9 8V14V9C9 7.8 11 7.8 11 9V16L13 14.5C14 13.8 15 15 14.2 16.2L11.5 22.8C10.5 25 8.5 26 6.8 25.5C5.2 25 4.2 23.2 4.5 21L5 15.5Z" fill="#FFD5C2"/><path d="M27 15.5V9.5C27 8.2 25 8.2 25 9.5V14V8C25 6.8 23 6.8 23 8V14V9C23 7.8 21 7.8 21 9V16L19 14.5C18 13.8 17 15 17.8 16.2L20.5 22.8C21.5 25 23.5 26 25.2 25.5C26.8 25 27.8 23.2 27.5 21L27 15.5Z" fill="#FFD5C2"/><path d="M16 4V8M12.5 5.5L14 8M19.5 5.5L18 8" stroke="#FFDC4A" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "🤝" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M3 12L9 10L15 15L10 22L3 18Z" fill="#FFD5C2"/><path d="M29 12L23 10L17 15L22 22L29 18Z" fill="#FFB83D"/><rect x="10" y="14" width="12" height="9" rx="4" fill="#FFD5C2"/><path d="M12.5 18.5H19.5M13.5 21H18.5" stroke="#22242E" stroke-width="1.6" stroke-linecap="round"/></svg>"##,
        "✍" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M6 25L8 19L21 6L26 11L13 24L6 25Z" fill="#FFDC4A"/><path d="M21 6L26 11L23.5 13.5L18.5 8.5Z" fill="#FF7A96"/><path d="M6 25L9.5 23.8L7.2 21.5Z" fill="#22242E"/><path d="M5 27.5H27" stroke="#4CC2FF" stroke-width="2" stroke-linecap="round"/></svg>"##,

        // ── Hearts ────────────────────────────────────────────────────────────────────────────
        "❤" | "♥" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#F2443A"/></svg>"##,
        "🩷" | "💗" | "💓" | "💞" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#FFB3CC"/></svg>"##,
        "💕" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M12.5 24C12.5 24 4.5 19.2 4.5 13.8C4.5 11.1 6.6 9 9.2 9C10.8 9 12 9.8 12.5 10.9C13 9.8 14.2 9 15.8 9C18.4 9 20.5 11.1 20.5 13.8C20.5 19.2 12.5 24 12.5 24Z" fill="#FF7A96"/><path d="M22.2 17C22.2 17 16.5 13.5 16.5 9.8C16.5 7.9 18 6.4 19.8 6.4C20.9 6.4 21.8 7 22.2 7.8C22.6 7 23.5 6.4 24.6 6.4C26.4 6.4 27.9 7.9 27.9 9.8C27.9 13.5 22.2 17 22.2 17Z" fill="#FFB3CC"/></svg>"##,
        "💜" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#AC72F5"/></svg>"##,
        "💙" | "🩵" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#4CC2FF"/></svg>"##,
        "💚" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#5FD68E"/></svg>"##,
        "💛" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#FFDC4A"/></svg>"##,
        "🧡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#FFB83D"/></svg>"##,
        "🤍" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#E6ECF8" stroke="#9AA6C0" stroke-width="1.5"/></svg>"##,
        "🖤" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#22242E"/></svg>"##,
        "💖" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#FF7A96"/><path d="M9 6L10 8.5L12.5 9.5L10 10.5L9 13L8 10.5L5.5 9.5L8 8.5L9 6Z" fill="#FFDC4A"/><path d="M24 18L24.8 20L26.8 20.8L24.8 21.6L24 23.6L23.2 21.6L21.2 20.8L23.2 20L24 18Z" fill="#FFDC4A"/></svg>"##,
        "💔" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M15.2 27.2C15.2 27.2 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.1 5 14.8 6 15.7 7.4L13.5 12.2L16.5 15.5L13.8 20L15.2 27.2Z" fill="#F2443A"/><path d="M17.2 27.2C17.2 27.2 28 20.2 28 12.2C28 8.1 24.8 5 21 5C19 5 17.5 5.9 16.6 7.2L15.2 11.8L18.2 15.2L15.5 20L17.2 27.2Z" fill="#F2443A"/></svg>"##,
        "❤\u{200D}🔥" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27.5C16 27.5 4 20.2 4 12.2C4 8.1 7.2 5 11 5C13.3 5 15.1 6.2 16 7.8C16.9 6.2 18.7 5 21 5C24.8 5 28 8.1 28 12.2C28 20.2 16 27.5 16 27.5Z" fill="#F2443A"/><path d="M16 9C17.8 12 20.8 14.2 20.8 17.8C20.8 20.6 18.6 22.8 16 22.8C13.4 22.8 11.2 20.6 11.2 17.8C11.2 15.6 12.6 14 13.8 13C13.8 14.8 14.8 15.5 15.5 14.8C16.2 14 16 11.2 16 9Z" fill="#FFDC4A"/></svg>"##,

        // ── Tech, Dev, UI & Objects ───────────────────────────────────────────────────────────
        "🚀" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M8.5 23.5C6.2 24 5.2 25.8 5 27.2C6.4 27 8.2 26 8.7 23.7Z" fill="#FFDC4A"/><path d="M7.5 21.5L10.5 24.5C8.5 27 6 27.5 4.5 27.5C4.5 26 5 23.5 7.5 21.5Z" fill="#F2443A"/><path d="M9 17.5L5.5 18.8L10.2 22.2L13.5 26.8L14.8 23.2Z" fill="#F2443A"/><path d="M10.5 21.5C14.5 21.5 22.5 17 26.5 5.5C15 9.5 10.5 17.5 10.5 21.5Z" fill="#E6ECF8"/><path d="M21 7.8L24.2 11C25.2 9.2 26 7.4 26.5 5.5C24.6 6 22.8 6.8 21 7.8Z" fill="#F2443A"/><circle cx="18.2" cy="13.8" r="2.6" fill="#4CC2FF"/></svg>"##,
        "✨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M13 4L15.4 10.6L22 13L15.4 15.4L13 22L10.6 15.4L4 13L10.6 10.6L13 4Z" fill="#FFDC4A"/><path d="M23.5 16L25 20L29 21.5L25 23L23.5 27L22 23L18 21.5L22 20L23.5 16Z" fill="#FFB83D"/><path d="M24 5L25 7.5L27.5 8.5L25 9.5L24 12L23 9.5L20.5 8.5L23 7.5L24 5Z" fill="#4CC2FF"/></svg>"##,
        "🔥" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16.5 3.5C17 9 24.5 11.5 24.5 19C24.5 24.2 20.6 28.5 15.8 28.5C10.8 28.5 7.5 24.6 7.5 19.6C7.5 16 9.5 13 11.5 11.5C11.2 14.5 12.8 15.5 14 14.5C15.5 13.2 15.2 7.5 16.5 3.5Z" fill="#F2443A"/><path d="M16 14C17.2 17 20.8 18.8 20.8 22.2C20.8 25.2 18.6 27.5 16 27.5C13.4 27.5 11.2 25.2 11.2 22.2C11.2 19.8 12.8 18 14 17.2C14 19 15 19.6 15.6 18.8C16.2 18 16 15.8 16 14Z" fill="#FFDC4A"/></svg>"##,
        "⚡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M18.5 3L7 17.5H15L13.5 29L25 14.5H17L18.5 3Z" fill="#FFDC4A"/></svg>"##,
        "✅" | "✔" | "☑" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="3" y="3" width="26" height="26" rx="8" fill="#5FD68E"/><path d="M9.5 16.5L14 21L22.8 11.5" stroke="#FFFFFF" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        "❌" | "❎" | "✖" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="3" y="3" width="26" height="26" rx="8" fill="#F2443A"/><path d="M11 11L21 21M21 11L11 21" stroke="#FFFFFF" stroke-width="3.2" stroke-linecap="round"/></svg>"##,
        "⚠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M14.2 5.2C15 3.7 17 3.7 17.8 5.2L28.5 24.5C29.3 25.9 28.3 27.6 26.7 27.6H5.3C3.7 27.6 2.7 25.9 3.5 24.5L14.2 5.2Z" fill="#FFDC4A"/><path d="M16 11.5V18.5" stroke="#22242E" stroke-width="2.8" stroke-linecap="round"/><circle cx="16" cy="23" r="1.7" fill="#22242E"/></svg>"##,
        "💡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 4C10.5 4 6.5 8.2 6.5 13.4C6.5 16.8 8.4 19.6 11 21.2V23.2H21V21.2C23.6 19.6 25.5 16.8 25.5 13.4C25.5 8.2 21.5 4 16 4Z" fill="#FFDC4A"/><rect x="11.5" y="23.2" width="9" height="3.2" rx="1.2" fill="#9AA6C0"/><rect x="13" y="26.4" width="6" height="2.2" rx="1.1" fill="#22242E"/><path d="M14 14L16 16.5L18 14" stroke="#FFB83D" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        "⚙" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="10.5" fill="#9AA6C0"/><rect x="13.8" y="2.5" width="4.4" height="27" rx="2" fill="#9AA6C0"/><rect x="2.5" y="13.8" width="27" height="4.4" rx="2" fill="#9AA6C0"/><circle cx="16" cy="16" r="5" fill="#E6ECF8"/></svg>"##,
        "🔧" | "🛠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M23.5 5.2C20.2 4 16.4 5.5 15.2 8.8C14.8 9.9 14.8 11 15 12L6.2 20.8C4.8 22.2 4.8 24.4 6.2 25.8C7.6 27.2 9.8 27.2 11.2 25.8L20 17C21 17.2 22.1 17.2 23.2 16.8C26.5 15.6 28 11.8 26.8 8.5L23.2 12.1L19.9 8.8L23.5 5.2Z" fill="#9AA6C0"/><circle cx="8.8" cy="23.2" r="1.4" fill="#E6ECF8"/></svg>"##,
        "💻" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="5" y="6" width="22" height="15.5" rx="2.5" fill="#22242E"/><rect x="7" y="8" width="18" height="11.5" rx="1.2" fill="#4CC2FF"/><path d="M2.5 22.5H29.5L27.5 26H4.5L2.5 22.5Z" fill="#E6ECF8"/></svg>"##,
        "📱" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="8.5" y="3" width="15" height="26" rx="3.5" fill="#22242E"/><rect x="10.5" y="6" width="11" height="19" rx="1.5" fill="#4CC2FF"/><rect x="14" y="26.2" width="4" height="1.4" rx="0.7" fill="#E6ECF8"/></svg>"##,
        "🔒" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M10.5 14V10.5C10.5 7.5 13 5 16 5C19 5 21.5 7.5 21.5 10.5V14" stroke="#9AA6C0" stroke-width="3" stroke-linecap="round"/><rect x="6.5" y="13.5" width="19" height="14.5" rx="3.5" fill="#FFDC4A"/><circle cx="16" cy="20" r="2.2" fill="#22242E"/><rect x="15" y="20.5" width="2" height="4" rx="1" fill="#22242E"/></svg>"##,
        "🔓" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M10.5 14V10.5C10.5 7.5 13 5 16 5C18.5 5 20.6 6.6 21.2 9" stroke="#9AA6C0" stroke-width="3" stroke-linecap="round"/><rect x="6.5" y="13.5" width="19" height="14.5" rx="3.5" fill="#5FD68E"/><circle cx="16" cy="20" r="2.2" fill="#22242E"/><rect x="15" y="20.5" width="2" height="4" rx="1" fill="#22242E"/></svg>"##,
        "🔑" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="11" cy="16" r="6.5" fill="#FFB83D"/><circle cx="10.2" cy="16" r="2.4" fill="#FFFFFF"/><rect x="16.5" y="14" width="12" height="4" rx="1.8" fill="#FFB83D"/><rect x="23" y="17.5" width="3.2" height="4" rx="1" fill="#FFB83D"/><rect x="19" y="17.5" width="2.8" height="3" rx="1" fill="#FFB83D"/></svg>"##,
        "📁" | "📂" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M4 9.5C4 7.5 5.5 6 7.5 6H12.5L15 9H24.5C26.5 9 28 10.5 28 12.5V23.5C28 25.5 26.5 27 24.5 27H7.5C5.5 27 4 25.5 4 23.5V9.5Z" fill="#FFB83D"/><rect x="4" y="12" width="24" height="15" rx="3" fill="#FFDC4A"/></svg>"##,
        "📄" | "📝" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M7 4.5H19L25 10.5V27.5H7V4.5Z" fill="#E6ECF8"/><path d="M19 4.5L25 10.5H19V4.5Z" fill="#9AA6C0"/><path d="M10.5 14H21.5M10.5 18.5H21.5M10.5 23H17.5" stroke="#4CC2FF" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "📊" | "📈" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="4" fill="#E6ECF8"/><rect x="7.5" y="16" width="4.2" height="8.5" rx="1.5" fill="#4CC2FF"/><rect x="13.9" y="11" width="4.2" height="13.5" rx="1.5" fill="#5FD68E"/><rect x="20.3" y="7.5" width="4.2" height="17" rx="1.5" fill="#F2443A"/></svg>"##,
        "🔍" | "🔎" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="14" cy="14" r="8.5" fill="#4CC2FF" fill-opacity="0.35" stroke="#22242E" stroke-width="2.8"/><path d="M20.5 20.5L27.5 27.5" stroke="#22242E" stroke-width="3.4" stroke-linecap="round"/></svg>"##,
        "🔔" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="25.5" r="3" fill="#FFB83D"/><path d="M16 5C11 5 8 9 8 14.5V19.5L5.5 22.5H26.5L24 19.5V14.5C24 9 21 5 16 5Z" fill="#FFDC4A"/></svg>"##,
        "📅" | "📆" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="6" width="24" height="22" rx="4" fill="#E6ECF8"/><path d="M4 10C4 7.8 5.8 6 8 6H24C26.2 6 28 7.8 28 10V12.5H4V10Z" fill="#F2443A"/><rect x="9.5" y="3.5" width="3" height="5" rx="1.5" fill="#22242E"/><rect x="19.5" y="3.5" width="3" height="5" rx="1.5" fill="#22242E"/><rect x="8.5" y="16" width="4" height="3.5" rx="1" fill="#4CC2FF"/><rect x="14" y="16" width="4" height="3.5" rx="1" fill="#4CC2FF"/><rect x="19.5" y="16" width="4" height="3.5" rx="1" fill="#4CC2FF"/><rect x="8.5" y="21.5" width="4" height="3.5" rx="1" fill="#9AA6C0"/><rect x="14" y="21.5" width="4" height="3.5" rx="1" fill="#9AA6C0"/></svg>"##,
        "⏰" | "⏱" | "⏳" | "🕒" | "🕐" | "🕑" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#F2443A"/><circle cx="16" cy="16" r="10" fill="#FFFFFF"/><path d="M16 9.5V16L20.5 18.5" stroke="#22242E" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round"/></svg>"##,
        "📌" | "📍" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M14.5 17.5L6.5 25.5" stroke="#9AA6C0" stroke-width="2.8" stroke-linecap="round"/><path d="M18 5.5L26.5 14L23.5 17L21.5 15L16.5 20L18.5 22L16.5 24L8 15.5L10 13.5L12 15.5L17 10.5L15 8.5L18 5.5Z" fill="#F2443A"/></svg>"##,
        "🔗" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4.5" y="11" width="13.5" height="9" rx="4.5" stroke="#4CC2FF" stroke-width="3"/><rect x="14" y="11" width="13.5" height="9" rx="4.5" stroke="#0EC7B0" stroke-width="3"/></svg>"##,
        "🌐" | "🌍" | "🌎" | "🌏" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13.5" fill="#4CC2FF"/><path d="M10 7.5C12.5 8.5 14 11.5 12 14.5C10.5 16.5 13 18.5 11.5 21.5C10 24 7 22.5 6 19.5C5 16 7 9.5 10 7.5Z" fill="#5FD68E"/><path d="M21 9.5C24.5 11 26.5 15.5 24.5 19.5C23 22.5 19.5 22 19 19C18.5 16.5 20.5 14.5 19 12.5C18 11 19 9 21 9.5Z" fill="#5FD68E"/></svg>"##,
        "📦" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 4L28 10V22L16 28L4 22V10L16 4Z" fill="#FFB83D"/><path d="M16 4L28 10L16 16L4 10L16 4Z" fill="#FFD5C2"/><path d="M16 16V28L28 22V10L16 16Z" fill="#D69B6C"/><path d="M10 7L22 13" stroke="#E6ECF8" stroke-width="2.4"/></svg>"##,
        "🐛" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="8" cy="21" r="4.5" fill="#5FD68E"/><circle cx="13.5" cy="21.5" r="4.8" fill="#0EC7B0"/><circle cx="19" cy="19.5" r="5" fill="#5FD68E"/><circle cx="23.5" cy="14.5" r="5.2" fill="#0EC7B0"/><circle cx="25" cy="13.5" r="1.2" fill="#22242E"/><path d="M23 9.5L21 6.5M26 10L28 7" stroke="#22242E" stroke-width="1.8" stroke-linecap="round"/></svg>"##,
        "🤖" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 4V8" stroke="#9AA6C0" stroke-width="2.4" stroke-linecap="round"/><circle cx="16" cy="4" r="2.2" fill="#F2443A"/><rect x="5" y="8" width="22" height="19" rx="5" fill="#E6ECF8"/><rect x="8.5" y="12.5" width="15" height="6" rx="3" fill="#22242E"/><circle cx="12.5" cy="15.5" r="1.8" fill="#4CC2FF"/><circle cx="19.5" cy="15.5" r="1.8" fill="#4CC2FF"/><rect x="11" y="21.5" width="10" height="2.4" rx="1.2" fill="#9AA6C0"/></svg>"##,
        "🧠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="11.5" cy="12" r="6" fill="#FFB3CC"/><circle cx="20.5" cy="12" r="6" fill="#FFB3CC"/><circle cx="10.5" cy="19" r="5.5" fill="#FFB3CC"/><circle cx="21.5" cy="19" r="5.5" fill="#FFB3CC"/><circle cx="16" cy="15.5" r="6.5" fill="#FFB3CC"/><path d="M16 7.5V24.5M11 12.5C13 12.5 13 15 11 15M21 12.5C19 12.5 19 15 21 15M11.5 19.5C13.5 19.5 13.5 17.5 12 17.5M20.5 19.5C18.5 19.5 18.5 17.5 20 17.5" stroke="#FF7A96" stroke-width="1.8" stroke-linecap="round"/></svg>"##,
        "🪄" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5 27L21 11" stroke="#22242E" stroke-width="4" stroke-linecap="round"/><path d="M17.5 14.5L21 11" stroke="#FFFFFF" stroke-width="4" stroke-linecap="round"/><path d="M23 4L24.2 7.2L27.5 8.5L24.2 9.8L23 13L21.8 9.8L18.5 8.5L21.8 7.2L23 4Z" fill="#FFDC4A"/><circle cx="15" cy="7" r="1.6" fill="#4CC2FF"/><circle cx="26.5" cy="16" r="1.5" fill="#FFB3CC"/></svg>"##,
        "🏆" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M9 6H23V14C23 18 20 21 16 21C12 21 9 18 9 14V6Z" fill="#FFDC4A"/><path d="M9 8H5.5C5.5 13 7 15.5 9.8 15.5" stroke="#FFB83D" stroke-width="2.4" stroke-linecap="round"/><path d="M23 8H26.5C26.5 13 25 15.5 22.2 15.5" stroke="#FFB83D" stroke-width="2.4" stroke-linecap="round"/><rect x="14" y="20.5" width="4" height="4.5" fill="#FFB83D"/><rect x="10" y="24.5" width="12" height="3.5" rx="1.5" fill="#22242E"/></svg>"##,
        "👑" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M4.5 23L6.5 10L12.5 15.5L16 8L19.5 15.5L25.5 10L27.5 23H4.5Z" fill="#FFDC4A"/><rect x="5" y="23" width="22" height="3.5" rx="1.5" fill="#FFB83D"/><circle cx="16" cy="18.5" r="2" fill="#F2443A"/><circle cx="10" cy="19.2" r="1.5" fill="#4CC2FF"/><circle cx="22" cy="19.2" r="1.5" fill="#4CC2FF"/></svg>"##,
        "🎯" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#F2443A"/><circle cx="16" cy="16" r="9" fill="#FFFFFF"/><circle cx="16" cy="16" r="5" fill="#F2443A"/><circle cx="16" cy="16" r="2" fill="#FFFFFF"/><path d="M16 16L26 6" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/><path d="M23.5 5.5L27 5L26.5 8.5Z" fill="#4CC2FF"/></svg>"##,
        "🚩" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M8 5V28" stroke="#9AA6C0" stroke-width="2.8" stroke-linecap="round"/><path d="M9.5 6L26.5 11.5L9.5 17.5V6Z" fill="#F2443A"/></svg>"##,
        "🏁" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M7 5V28" stroke="#9AA6C0" stroke-width="2.6" stroke-linecap="round"/><rect x="8.5" y="6" width="18" height="12" rx="1.5" fill="#FFFFFF" stroke="#22242E" stroke-width="1.4"/><rect x="8.5" y="6" width="6" height="6" fill="#22242E"/><rect x="20.5" y="6" width="6" height="6" fill="#22242E"/><rect x="14.5" y="12" width="6" height="6" fill="#22242E"/></svg>"##,
        "🎨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 4C9.4 4 4 9.2 4 15.8C4 22.4 9.4 27.6 16 27.6C18.2 27.6 19.6 26.2 19.6 24.4C19.6 23.4 19.2 22.6 18.8 21.8C18.4 21 18.8 19.8 20.2 19.8H23C26 19.8 28 17.6 28 14.8C28 8.8 22.6 4 16 4Z" fill="#FFD5C2"/><circle cx="10.5" cy="14" r="2.2" fill="#F2443A"/><circle cx="14.5" cy="9.5" r="2.2" fill="#FFDC4A"/><circle cx="20.5" cy="10" r="2.2" fill="#5FD68E"/><circle cx="23.5" cy="14.8" r="2" fill="#4CC2FF"/><circle cx="11.5" cy="20.5" r="2" fill="#AC72F5"/></svg>"##,
        "🎵" | "🎶" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M12 22V8L25 5V19" stroke="#AC72F5" stroke-width="3" stroke-linecap="round" stroke-linejoin="round"/><circle cx="9.5" cy="22.5" r="3.8" fill="#AC72F5"/><circle cx="22.5" cy="19.5" r="3.8" fill="#FF7A96"/></svg>"##,
        "📷" | "📸" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M11 7H21L23 10H27C28.1 10 29 10.9 29 12V24C29 25.1 28.1 26 27 26H5C3.9 26 3 25.1 3 24V12C3 10.9 3.9 10 5 10H9L11 7Z" fill="#22242E"/><circle cx="16" cy="18" r="5.2" fill="#4CC2FF"/><circle cx="16" cy="18" r="2.5" fill="#E6ECF8"/><circle cx="24" cy="13.5" r="1.4" fill="#FFDC4A"/></svg>"##,
        "🎬" | "📹" | "🎥" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="11" width="24" height="16" rx="3" fill="#22242E"/><rect x="4" y="6" width="24" height="5.5" rx="2" fill="#4CC2FF"/><path d="M9 6L12 11.5M15 6L18 11.5M21 6L24 11.5" stroke="#FFFFFF" stroke-width="2"/><path d="M13.5 15.5L20.5 19.2L13.5 23V15.5Z" fill="#FFFFFF"/></svg>"##,
        "🎤" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="11" y="4" width="10" height="15" rx="5" fill="#4CC2FF"/><path d="M7.5 14.5C7.5 19.2 11.3 23 16 23C20.7 23 24.5 19.2 24.5 14.5" stroke="#22242E" stroke-width="2.5" stroke-linecap="round"/><path d="M16 23V27.5M11.5 27.5H20.5" stroke="#22242E" stroke-width="2.5" stroke-linecap="round"/></svg>"##,
        "🎧" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M6 17V15C6 9.5 10.5 5 16 5C21.5 5 26 9.5 26 15V17" stroke="#22242E" stroke-width="3.2" stroke-linecap="round"/><rect x="4" y="16" width="6" height="10" rx="3" fill="#AC72F5"/><rect x="22" y="16" width="6" height="10" rx="3" fill="#AC72F5"/></svg>"##,
        "☕" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M6 12H22V20C22 23.8 18.8 26.8 14 26.8C9.2 26.8 6 23.8 6 20V12Z" fill="#E6ECF8"/><path d="M22 14H24.5C26.4 14 27.8 15.4 27.8 17.2C27.8 19 26.4 20.5 24.5 20.5H22" stroke="#9AA6C0" stroke-width="2.6"/><ellipse cx="14" cy="12" rx="8" ry="2.2" fill="#A86B43"/><path d="M11 7.5C11 6 12.2 5.2 12.2 4M16 7.5C16 6 17.2 5.2 17.2 4" stroke="#9AA6C0" stroke-width="1.8" stroke-linecap="round"/></svg>"##,
        "🍕" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5 7C12 4.5 20 4.5 27 7L16 28L5 7Z" fill="#FFDC4A"/><path d="M5 7C12 4.5 20 4.5 27 7L25.5 10.2C19.5 8 12.5 8 6.5 10.2L5 7Z" fill="#FFB83D"/><circle cx="13" cy="13.5" r="2.2" fill="#F2443A"/><circle cx="19" cy="14.5" r="2" fill="#F2443A"/><circle cx="16" cy="20.5" r="2.1" fill="#F2443A"/></svg>"##,
        "🎉" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5 27L11 11L21 21L5 27Z" fill="#FFDC4A"/><path d="M11 11L21 21L18.5 22L10 13.5Z" fill="#F2443A"/><circle cx="21" cy="7.5" r="2.2" fill="#4CC2FF"/><circle cx="26" cy="13" r="2" fill="#FF7A96"/><circle cx="16" cy="5.5" r="1.8" fill="#5FD68E"/><circle cx="25.5" cy="19.5" r="1.8" fill="#AC72F5"/></svg>"##,
        "💎" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M9 6H23L29 13L16 27L3 13L9 6Z" fill="#4CC2FF"/><path d="M9 6H23L16 13L9 6Z" fill="#E6ECF8"/><path d="M3 13H29L16 27L3 13Z" fill="#0EC7B0" fill-opacity="0.45"/></svg>"##,
        "🛡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 3.5L5.5 7.5V15.5C5.5 22 10 26.8 16 28.8C22 26.8 26.5 22 26.5 15.5V7.5L16 3.5Z" fill="#4CC2FF"/><path d="M16 3.5V28.8C22 26.8 26.5 22 26.5 15.5V7.5L16 3.5Z" fill="#0EC7B0"/></svg>"##,
        "🧪" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M19.5 4.5L27.5 12.5L13.5 26.5C11.5 28.5 8.2 28.5 6.2 26.5C4.2 24.5 4.2 21.2 6.2 19.2L19.5 4.5Z" fill="#E6ECF8"/><path d="M11 14.5L17.5 21L13.5 25C11.5 27 8.2 27 6.2 25C4.2 23 4.2 19.8 6.2 17.8L11 14.5Z" fill="#5FD68E"/><path d="M18 3.5L28.5 14" stroke="#9AA6C0" stroke-width="2.6" stroke-linecap="round"/></svg>"##,
        "💬" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 5C9.2 5 4 9.5 4 15.2C4 18.3 5.5 21 8 22.8L6.5 27.5L12 25C13.3 25.3 14.6 25.5 16 25.5C22.8 25.5 28 21 28 15.2C28 9.5 22.8 5 16 5Z" fill="#4CC2FF"/><circle cx="11" cy="15.2" r="1.8" fill="#FFFFFF"/><circle cx="16" cy="15.2" r="1.8" fill="#FFFFFF"/><circle cx="21" cy="15.2" r="1.8" fill="#FFFFFF"/></svg>"##,
        "🏳\u{200D}🌈" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="3" y="6" width="26" height="3.4" rx="1" fill="#F2443A"/><rect x="3" y="9.4" width="26" height="3.3" fill="#FFB83D"/><rect x="3" y="12.7" width="26" height="3.3" fill="#FFDC4A"/><rect x="3" y="16" width="26" height="3.3" fill="#5FD68E"/><rect x="3" y="19.3" width="26" height="3.3" fill="#4CC2FF"/><rect x="3" y="22.6" width="26" height="3.4" rx="1" fill="#AC72F5"/></svg>"##,

        // ── Animals & Nature ──────────────────────────────────────────────────────────────────
        "🐸" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="9.5" cy="9.5" r="4.8" fill="#5FD68E"/><circle cx="22.5" cy="9.5" r="4.8" fill="#5FD68E"/><ellipse cx="16" cy="18.5" rx="13" ry="10.2" fill="#5FD68E"/><circle cx="9.5" cy="9.5" r="2.7" fill="#FFFFFF"/><circle cx="22.5" cy="9.5" r="2.7" fill="#FFFFFF"/><circle cx="9.8" cy="9.5" r="1.5" fill="#22242E"/><circle cx="22.2" cy="9.5" r="1.5" fill="#22242E"/><circle cx="7.5" cy="19" r="2.3" fill="#FFB3CC"/><circle cx="24.5" cy="19" r="2.3" fill="#FFB3CC"/><path d="M11 20.5C13.2 23 18.8 23 21 20.5" stroke="#22242E" stroke-width="2" stroke-linecap="round"/></svg>"##,
        "🐱" | "😺" | "😸" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5.5 14L6.5 4.5L13.5 9.5Z" fill="#FFB83D"/><path d="M26.5 14L25.5 4.5L18.5 9.5Z" fill="#FFB83D"/><path d="M7.5 11.5L8 6.8L11.8 9.8Z" fill="#FFB3CC"/><path d="M24.5 11.5L24 6.8L20.2 9.8Z" fill="#FFB3CC"/><ellipse cx="16" cy="18" rx="12" ry="10.5" fill="#FFDC4A"/><circle cx="11.2" cy="16.2" r="1.8" fill="#22242E"/><circle cx="20.8" cy="16.2" r="1.8" fill="#22242E"/><path d="M14.5 19.2H17.5L16 21Z" fill="#FF7A96"/><path d="M12.8 22.2C14.2 23.6 15.8 22.8 16 21.5C16.2 22.8 17.8 23.6 19.2 22.2" stroke="#22242E" stroke-width="1.6" stroke-linecap="round"/></svg>"##,
        "🐶" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><ellipse cx="7" cy="15.5" rx="4" ry="8.5" fill="#A86B43"/><ellipse cx="25" cy="15.5" rx="4" ry="8.5" fill="#A86B43"/><circle cx="16" cy="17" r="11" fill="#FFD5C2"/><circle cx="11.8" cy="15" r="1.8" fill="#22242E"/><circle cx="20.2" cy="15" r="1.8" fill="#22242E"/><ellipse cx="16" cy="19.2" rx="2.8" ry="2" fill="#22242E"/><path d="M14 23H18V25.5C18 26.6 17.1 27.5 16 27.5C14.9 27.5 14 26.6 14 25.5V23Z" fill="#FF7A96"/></svg>"##,
        "🦊" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M5 13L7 4.5L14 10Z" fill="#F2443A"/><path d="M27 13L25 4.5L18 10Z" fill="#F2443A"/><path d="M5 14C5 10 9.5 8 16 8C22.5 8 27 10 27 14C27 21 21 26.5 16 28C11 26.5 5 21 5 14Z" fill="#FFB83D"/><path d="M5.5 17C8 22.5 12 26.5 16 28C20 26.5 24 22.5 26.5 17L20 19L16 22L12 19L5.5 17Z" fill="#FFFFFF"/><circle cx="11.5" cy="16" r="1.7" fill="#22242E"/><circle cx="20.5" cy="16" r="1.7" fill="#22242E"/><circle cx="16" cy="23.5" r="2.2" fill="#22242E"/></svg>"##,
        "🐻" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="8" cy="8.5" r="4.5" fill="#A86B43"/><circle cx="24" cy="8.5" r="4.5" fill="#A86B43"/><circle cx="8" cy="8.5" r="2.2" fill="#FFD5C2"/><circle cx="24" cy="8.5" r="2.2" fill="#FFD5C2"/><circle cx="16" cy="17.5" r="11.5" fill="#A86B43"/><ellipse cx="16" cy="20.5" rx="5.5" ry="4.2" fill="#FFD5C2"/><circle cx="11.5" cy="15" r="1.7" fill="#22242E"/><circle cx="20.5" cy="15" r="1.7" fill="#22242E"/><ellipse cx="16" cy="19.2" rx="2.4" ry="1.7" fill="#22242E"/></svg>"##,
        "🐼" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="8" cy="8.5" r="4.5" fill="#22242E"/><circle cx="24" cy="8.5" r="4.5" fill="#22242E"/><circle cx="16" cy="17.5" r="11.5" fill="#FFFFFF" stroke="#E6ECF8" stroke-width="1.4"/><ellipse cx="11" cy="16" rx="3.4" ry="4.2" fill="#22242E"/><ellipse cx="21" cy="16" rx="3.4" ry="4.2" fill="#22242E"/><circle cx="11.4" cy="15.2" r="1.2" fill="#FFFFFF"/><circle cx="20.6" cy="15.2" r="1.2" fill="#FFFFFF"/><ellipse cx="16" cy="20.5" rx="2.4" ry="1.6" fill="#22242E"/></svg>"##,
        "⭐" | "🌟" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 3L19.8 10.8L28.5 12L22.2 18.1L23.7 26.8L16 22.7L8.3 26.8L9.8 18.1L3.5 12L12.2 10.8L16 3Z" fill="#FFDC4A"/></svg>"##,
        "☀" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="7.5" fill="#FFDC4A"/><path d="M16 3.5V6.5M16 25.5V28.5M3.5 16H6.5M25.5 16H28.5M7.2 7.2L9.3 9.3M22.7 22.7L24.8 24.8M24.8 7.2L22.7 9.3M9.3 22.7L7.2 24.8" stroke="#FFB83D" stroke-width="2.6" stroke-linecap="round"/></svg>"##,
        "🌙" | "🌛" | "🌜" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M23.5 20.5C17.2 20.5 12.2 15.5 12.2 9.2C12.2 7.4 12.6 5.7 13.4 4.2C8.2 5.4 4.5 10.1 4.5 15.8C4.5 22.4 9.9 27.8 16.5 27.8C21.6 27.8 25.9 24.5 27.5 20C26.2 20.3 24.9 20.5 23.5 20.5Z" fill="#FFDC4A"/></svg>"##,
        "☁" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="11.5" cy="17.5" r="6" fill="#E6ECF8"/><circle cx="18" cy="14" r="7.2" fill="#E6ECF8"/><circle cx="23.5" cy="18.2" r="5" fill="#E6ECF8"/><rect x="9.5" y="17.5" width="15" height="6" rx="3" fill="#E6ECF8"/></svg>"##,
        "🌈" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M4 25C4 14 10 8 16 8C22 8 28 14 28 25" stroke="#F2443A" stroke-width="3.2" stroke-linecap="round"/><path d="M7.5 25C7.5 16 11.5 11.5 16 11.5C20.5 11.5 24.5 16 24.5 25" stroke="#FFDC4A" stroke-width="3.2" stroke-linecap="round"/><path d="M11 25C11 18.2 13.2 15 16 15C18.8 15 21 18.2 21 25" stroke="#5FD68E" stroke-width="3.2" stroke-linecap="round"/><path d="M14.2 25C14.2 20.8 15 18.5 16 18.5C17 18.5 17.8 20.8 17.8 25" stroke="#4CC2FF" stroke-width="2.6" stroke-linecap="round"/></svg>"##,
        "🍃" | "🍀" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M6 26C6 13 13 6 26 6C26 19 19 26 6 26Z" fill="#5FD68E"/><path d="M6 26L20 12" stroke="#0EC7B0" stroke-width="2.4" stroke-linecap="round"/></svg>"##,
        "🌱" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 27V14" stroke="#0EC7B0" stroke-width="2.8" stroke-linecap="round"/><path d="M16 16C16 10 21 6 27 6C27 12 22 16 16 16Z" fill="#5FD68E"/><path d="M16 19C16 13 11 9 5 9C5 15 10 19 16 19Z" fill="#5FD68E"/></svg>"##,
        "🍄" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="11.5" y="17" width="9" height="11" rx="3.5" fill="#FFD5C2"/><path d="M4 18C4 10.5 9.4 5 16 5C22.6 5 28 10.5 28 18H4Z" fill="#F2443A"/><circle cx="11.5" cy="11.5" r="2.4" fill="#FFFFFF"/><circle cx="20.5" cy="12.5" r="2" fill="#FFFFFF"/><circle cx="16.5" cy="8.5" r="1.5" fill="#FFFFFF"/></svg>"##,
        "👻" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M6 15C6 8.8 10.5 4.5 16 4.5C21.5 4.5 26 8.8 26 15V26.5L22.5 24L19.2 26.8L16 24L12.8 26.8L9.5 24L6 26.5V15Z" fill="#E6ECF8"/><circle cx="12.5" cy="14" r="2" fill="#22242E"/><circle cx="19.5" cy="14" r="2" fill="#22242E"/><circle cx="16" cy="19" r="2.2" fill="#FF7A96"/></svg>"##,
        "🐙" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="13.5" r="9.5" fill="#FF7A96"/><circle cx="8" cy="24.5" r="3" fill="#FF7A96"/><circle cx="13.2" cy="26" r="3" fill="#FF7A96"/><circle cx="18.8" cy="26" r="3" fill="#FF7A96"/><circle cx="24" cy="24.5" r="3" fill="#FF7A96"/><circle cx="12.5" cy="13.5" r="1.8" fill="#22242E"/><circle cx="19.5" cy="13.5" r="1.8" fill="#22242E"/><path d="M13.5 17.8C14.8 19.2 17.2 19.2 18.5 17.8" stroke="#22242E" stroke-width="1.8" stroke-linecap="round"/></svg>"##,
        "🐧" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><ellipse cx="16" cy="17" rx="11.5" ry="12" fill="#22242E"/><ellipse cx="16" cy="19.5" rx="7.5" ry="8.5" fill="#FFFFFF"/><circle cx="12" cy="13.5" r="1.7" fill="#FFFFFF"/><circle cx="20" cy="13.5" r="1.7" fill="#FFFFFF"/><circle cx="12.2" cy="13.5" r="0.9" fill="#22242E"/><circle cx="19.8" cy="13.5" r="0.9" fill="#22242E"/><path d="M13 17H19L16 20.5Z" fill="#FFB83D"/></svg>"##,
        "🦆" | "🐥" | "🐣" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="17" r="11.5" fill="#FFDC4A"/><circle cx="11.5" cy="14.5" r="1.8" fill="#22242E"/><circle cx="20.5" cy="14.5" r="1.8" fill="#22242E"/><ellipse cx="16" cy="18.8" rx="3.8" ry="2.2" fill="#FFB83D"/><circle cx="8" cy="18.5" r="2" fill="#FF7A96" fill-opacity="0.55"/><circle cx="24" cy="18.5" r="2" fill="#FF7A96" fill-opacity="0.55"/></svg>"##,
        "🦭" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><ellipse cx="16" cy="18" rx="12.5" ry="10.5" fill="#9AA6C0"/><ellipse cx="16" cy="21" rx="6" ry="3.5" fill="#E6ECF8"/><circle cx="11.2" cy="15.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="15.5" r="1.8" fill="#22242E"/><ellipse cx="16" cy="19.2" rx="2.2" ry="1.4" fill="#22242E"/></svg>"##,
        "🌸" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="8.5" r="5.2" fill="#FFB3CC"/><circle cx="23.2" cy="13.8" r="5.2" fill="#FFB3CC"/><circle cx="20.5" cy="22.2" r="5.2" fill="#FFB3CC"/><circle cx="11.5" cy="22.2" r="5.2" fill="#FFB3CC"/><circle cx="8.8" cy="13.8" r="5.2" fill="#FFB3CC"/><circle cx="16" cy="16" r="4" fill="#FFDC4A"/></svg>"##,
        "🌵" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="12.5" y="5" width="7" height="23" rx="3.5" fill="#5FD68E"/><path d="M12.5 18H8.5C6.8 18 5.5 16.7 5.5 15V11.5" stroke="#5FD68E" stroke-width="4.5" stroke-linecap="round"/><path d="M19.5 15H23.5C25.2 15 26.5 13.7 26.5 12V9.5" stroke="#5FD68E" stroke-width="4.5" stroke-linecap="round"/></svg>"##,
        "🦋" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="9.5" cy="12" r="6.2" fill="#4CC2FF"/><circle cx="22.5" cy="12" r="6.2" fill="#4CC2FF"/><circle cx="10.5" cy="21" r="4.8" fill="#AC72F5"/><circle cx="21.5" cy="21" r="4.8" fill="#AC72F5"/><rect x="14.6" y="7" width="2.8" height="18" rx="1.4" fill="#22242E"/></svg>"##,
        "🪐" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="8.5" fill="#FFB83D"/><path d="M9.5 12.8C13.5 11.2 18.5 11.2 22.5 12.8" stroke="#F47A4C" stroke-width="2" stroke-linecap="round"/><ellipse cx="16" cy="16.5" rx="13.5" ry="4.4" transform="rotate(-22 16 16.5)" stroke="#E6ECF8" stroke-width="2.6"/><path d="M10.2 11.2C13 9.2 19 9.2 21.8 11.2C23.5 12.5 24.4 14.2 24.5 16" stroke="#FFB83D" stroke-width="3" stroke-linecap="round"/></svg>"##,
        "🫧" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="13.5" cy="17.5" r="8.5" fill="#4CC2FF" fill-opacity="0.28" stroke="#4CC2FF" stroke-width="2"/><circle cx="10.8" cy="14.2" r="2.1" fill="#FFFFFF"/><circle cx="23" cy="10.5" r="5" fill="#AC72F5" fill-opacity="0.28" stroke="#AC72F5" stroke-width="1.8"/><circle cx="21.4" cy="8.8" r="1.2" fill="#FFFFFF"/><circle cx="23.5" cy="22.5" r="3.4" fill="#0EC7B0" fill-opacity="0.32" stroke="#0EC7B0" stroke-width="1.6"/></svg>"##,
        "🌙" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M21.5 22.8C15.5 22.8 11 18.2 11 12.2C11 9.5 12 7 13.7 5.2C8.4 6.2 4.5 10.8 4.5 16.4C4.5 22.7 9.6 27.8 15.9 27.8C20.9 27.8 25.1 24.6 26.6 20.2C25.1 21.8 23.4 22.8 21.5 22.8Z" fill="#FFDC4A"/></svg>"##,
        "🌈" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M4 23C4 16.4 9.4 11 16 11C22.6 11 28 16.4 28 23" stroke="#F2443A" stroke-width="3" stroke-linecap="round"/><path d="M7 23C7 18 11 14 16 14C21 14 25 18 25 23" stroke="#FFDC4A" stroke-width="3" stroke-linecap="round"/><path d="M10 23C10 19.7 12.7 17 16 17C19.3 17 22 19.7 22 23" stroke="#4CC2FF" stroke-width="3" stroke-linecap="round"/></svg>"##,
        "💎" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M9 6H23L28 13L16 27L4 13L9 6Z" fill="#4CC2FF"/><path d="M9 6L12 13L16 27L20 13L23 6" fill="#8AE0FF" fill-opacity="0.5"/><path d="M4 13H28" stroke="#FFFFFF" stroke-width="1.4" stroke-opacity="0.7"/></svg>"##,
        "🍀" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="12" cy="11.5" r="5" fill="#5FD68E"/><circle cx="20" cy="11.5" r="5" fill="#5FD68E"/><circle cx="12" cy="19.5" r="5" fill="#5FD68E"/><circle cx="20" cy="19.5" r="5" fill="#5FD68E"/><path d="M16 18V27.5" stroke="#0EC7B0" stroke-width="2.6" stroke-linecap="round"/></svg>"##,
        "🎨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M16 5C9.4 5 4 9.8 4 15.8C4 21.8 9.2 26.5 15.5 26.5C18.2 26.5 19.8 25 19.8 23.2C19.8 22.1 19.2 21.3 19.2 20.5C19.2 19.3 20.1 18.6 21.5 18.6H23.2C26 18.6 28 16.6 28 13.8C28 8.8 22.6 5 16 5Z" fill="#FFD5C2"/><circle cx="10.5" cy="14" r="2.2" fill="#F2443A"/><circle cx="14.5" cy="10" r="2.2" fill="#FFDC4A"/><circle cx="20" cy="10.5" r="2.2" fill="#4CC2FF"/><circle cx="23.2" cy="14.5" r="2" fill="#5FD68E"/></svg>"##,
        "🎵" | "🎶" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><path d="M12 22V9L24 7V20" stroke="#AC72F5" stroke-width="2.8" stroke-linecap="round" stroke-linejoin="round"/><circle cx="9.5" cy="22.5" r="3.5" fill="#AC72F5"/><circle cx="21.5" cy="20.5" r="3.5" fill="#4CC2FF"/></svg>"##,
        "🧠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="12" cy="12" r="5.5" fill="#FFB3CC"/><circle cx="20" cy="12" r="5.5" fill="#FFB3CC"/><circle cx="11" cy="19" r="5" fill="#FFB3CC"/><circle cx="21" cy="19" r="5" fill="#FFB3CC"/><path d="M16 7.5V24.5" stroke="#FF7A96" stroke-width="1.8" stroke-linecap="round"/></svg>"##,

        // ── Flat color circles & squares ──────────────────────────────────────────────────────
        "🔴" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#F2443A"/></svg>"##,
        "🟠" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#FFB83D"/></svg>"##,
        "🟡" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#FFDC4A"/></svg>"##,
        "🟢" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#5FD68E"/></svg>"##,
        "🔵" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#4CC2FF"/></svg>"##,
        "🟣" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#AC72F5"/></svg>"##,
        "🟤" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#A86B43"/></svg>"##,
        "⚫" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#22242E"/></svg>"##,
        "⚪" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><circle cx="16" cy="16" r="13" fill="#E6ECF8" stroke="#9AA6C0" stroke-width="1.5"/></svg>"##,
        "🟥" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#F2443A"/></svg>"##,
        "🟧" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#FFB83D"/></svg>"##,
        "🟨" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#FFDC4A"/></svg>"##,
        "🟩" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#5FD68E"/></svg>"##,
        "🟦" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#4CC2FF"/></svg>"##,
        "🟪" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#AC72F5"/></svg>"##,
        "🟫" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#A86B43"/></svg>"##,
        "⬛" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#22242E"/></svg>"##,
        "⬜" => r##"<svg xmlns="http://www.w3.org/2000/svg" width="32" height="32" viewBox="0 0 32 32" fill="none"><rect x="4" y="4" width="24" height="24" rx="6" fill="#E6ECF8" stroke="#9AA6C0" stroke-width="1.5"/></svg>"##,

        _ => return None,
    })
}

/// Synthesizes a clean flat 2D rounded-rect flag emblem for any 2-letter regional indicator pair.
fn synthesize_flag_svg(a: char, b: char) -> String {
    let ca = ((a as u32) - 0x1F1E6) as u8 + b'A';
    let cb = ((b as u32) - 0x1F1E6) as u8 + b'A';
    let code = [ca, cb];
    let inner = match &code {
        b"US" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="28" height="4" rx="2" fill="#F2443A"/><rect x="2" y="14" width="28" height="4" fill="#F2443A"/><rect x="2" y="22" width="28" height="4" rx="2" fill="#F2443A"/><rect x="2" y="6" width="13" height="11" rx="2" fill="#2A5BD7"/><circle cx="6.2" cy="9.5" r="1.1" fill="#FFFFFF"/><circle cx="10.8" cy="9.5" r="1.1" fill="#FFFFFF"/><circle cx="8.5" cy="13.2" r="1.1" fill="#FFFFFF"/>"##.to_string(),
        b"ES" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFDC4A"/><rect x="2" y="6" width="28" height="5" rx="2" fill="#F2443A"/><rect x="2" y="21" width="28" height="5" rx="2" fill="#F2443A"/><circle cx="11" cy="16" r="2.6" fill="#F2443A"/>"##.to_string(),
        b"MX" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="9.5" height="20" rx="2" fill="#0EC7B0"/><rect x="20.5" y="6" width="9.5" height="20" rx="2" fill="#F2443A"/><circle cx="16" cy="16" r="2.8" fill="#A86B43"/>"##.to_string(),
        b"FR" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="9.5" height="20" rx="2" fill="#2A5BD7"/><rect x="20.5" y="6" width="9.5" height="20" rx="2" fill="#F2443A"/>"##.to_string(),
        b"DE" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#F2443A"/><rect x="2" y="6" width="28" height="6.8" rx="2" fill="#22242E"/><rect x="2" y="19.2" width="28" height="6.8" rx="2" fill="#FFDC4A"/>"##.to_string(),
        b"IT" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="9.5" height="20" rx="2" fill="#5FD68E"/><rect x="20.5" y="6" width="9.5" height="20" rx="2" fill="#F2443A"/>"##.to_string(),
        b"JP" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF" stroke="#E6ECF8" stroke-width="1.2"/><circle cx="16" cy="16" r="5.5" fill="#F2443A"/>"##.to_string(),
        b"GB" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#2A5BD7"/><path d="M2 16H30M16 6V26" stroke="#FFFFFF" stroke-width="5"/><path d="M2 16H30M16 6V26" stroke="#F2443A" stroke-width="2.6"/>"##.to_string(),
        b"BR" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#5FD68E"/><path d="M16 9L25.5 16L16 23L6.5 16L16 9Z" fill="#FFDC4A"/><circle cx="16" cy="16" r="3.6" fill="#2A5BD7"/>"##.to_string(),
        b"AR" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="28" height="6.5" rx="2" fill="#4CC2FF"/><rect x="2" y="19.5" width="28" height="6.5" rx="2" fill="#4CC2FF"/><circle cx="16" cy="16" r="2.6" fill="#FFDC4A"/>"##.to_string(),
        b"CO" => r##"<rect x="2" y="6" width="28" height="10" rx="2" fill="#FFDC4A"/><rect x="2" y="16" width="28" height="5" fill="#2A5BD7"/><rect x="2" y="21" width="28" height="5" rx="2" fill="#F2443A"/>"##.to_string(),
        b"CA" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF"/><rect x="2" y="6" width="7.5" height="20" rx="2" fill="#F2443A"/><rect x="22.5" y="6" width="7.5" height="20" rx="2" fill="#F2443A"/><circle cx="16" cy="16" r="3.5" fill="#F2443A"/>"##.to_string(),
        b"UA" => r##"<rect x="2" y="6" width="28" height="10" rx="2" fill="#4CC2FF"/><rect x="2" y="16" width="28" height="10" rx="2" fill="#FFDC4A"/>"##.to_string(),
        b"KR" => r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="#FFFFFF" stroke="#E6ECF8" stroke-width="1.2"/><circle cx="16" cy="16" r="5" fill="#4CC2FF"/><path d="M11 16C11 13.2 13.2 11 16 11C18.8 11 21 13.2 21 16H11Z" fill="#F2443A"/>"##.to_string(),
        b"CH" => r##"<rect x="6" y="6" width="20" height="20" rx="4" fill="#F2443A"/><path d="M16 10.5V21.5M10.5 16H21.5" stroke="#FFFFFF" stroke-width="3.4" stroke-linecap="round"/>"##.to_string(),
        _ => {
            const PALETTE: &[&str] = &[
                "#4CC2FF", "#5FD68E", "#FFDC4A", "#F2443A", "#AC72F5", "#0EC7B0", "#FFB83D",
                "#FFB3CC",
            ];
            let h = (ca as usize).wrapping_mul(31).wrapping_add(cb as usize);
            let c1 = PALETTE[h % PALETTE.len()];
            let c2 = PALETTE[(h / 7 + 3) % PALETTE.len()];
            let c3 = PALETTE[(h / 13 + 5) % PALETTE.len()];
            if h % 2 == 0 {
                format!(
                    r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="{c2}"/><rect x="2" y="6" width="28" height="6.8" rx="2" fill="{c1}"/><rect x="2" y="19.2" width="28" height="6.8" rx="2" fill="{c3}"/>"##
                )
            } else {
                format!(
                    r##"<rect x="2" y="6" width="28" height="20" rx="4" fill="{c2}"/><rect x="2" y="6" width="9.5" height="20" rx="2" fill="{c1}"/><rect x="20.5" y="6" width="9.5" height="20" rx="2" fill="{c3}"/>"##
                )
            }
        }
    };
    wrap_svg(&inner)
}

/// Synthesizes a flat 2D rounded keycap SVG with crisp vector paths (zero `<text>`).
fn synthesize_keycap_svg(base: char) -> String {
    let glyph = match base {
        '0' => r##"<rect x="12" y="10" width="8" height="12" rx="4" stroke="#FFFFFF" stroke-width="2.6"/>"##,
        '1' => r##"<path d="M13.5 12.5L16.5 10V22M13 22H20" stroke="#FFFFFF" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
        '2' => r##"<path d="M12 12.8C12 10.8 13.8 10 16 10C18.2 10 20 11.2 20 13C20 15.5 15 17.5 12 22H20" stroke="#FFFFFF" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
        '3' => r##"<path d="M12.5 11.2C13.8 10 19.5 9.8 19.5 13C19.5 14.8 17.8 15.8 15.5 15.8C18.2 15.8 20 17 20 19C20 22 14.2 22.5 12.2 20.8" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round"/>"##,
        '4' => r##"<path d="M18.5 22V10L11.5 18H20.5" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>"##,
        '5' => r##"<path d="M19.5 10.5H12.5V15.2C14 14.4 20 14.5 20 18.5C20 21.8 14.5 22.5 12.2 20.8" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>"##,
        '6' => r##"<path d="M19 10.5C15 10.2 12 13 12 17.5C12 20.5 13.8 22 16.2 22C18.6 22 20 20.5 20 18.5C20 16.5 18.4 15.2 16 15.2C14 15.2 12.5 16.2 12 17.5" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round"/>"##,
        '7' => r##"<path d="M12 10.5H20L14.5 22" stroke="#FFFFFF" stroke-width="2.6" stroke-linecap="round" stroke-linejoin="round"/>"##,
        '8' => r##"<circle cx="16" cy="13" r="3" stroke="#FFFFFF" stroke-width="2.4"/><circle cx="16" cy="19" r="3.4" stroke="#FFFFFF" stroke-width="2.4"/>"##,
        '9' => r##"<path d="M13 21.5C17 21.8 20 19 20 14.5C20 11.5 18.2 10 15.8 10C13.4 10 12 11.5 12 13.5C12 15.5 13.6 16.8 16 16.8C18 16.8 19.5 15.8 20 14.5" stroke="#FFFFFF" stroke-width="2.5" stroke-linecap="round"/>"##,
        '#' => r##"<path d="M13 10L11.5 22M20.5 10L19 22M10 14H22M9.5 18.5H21.5" stroke="#FFFFFF" stroke-width="2.3" stroke-linecap="round"/>"##,
        _ => r##"<path d="M16 10V22M11 13L21 19M21 13L11 19" stroke="#FFFFFF" stroke-width="2.3" stroke-linecap="round"/>"##,
    };
    wrap_svg(&format!(
        r##"<rect x="3" y="3" width="26" height="26" rx="7" fill="#4CC2FF"/>{glyph}"##
    ))
}

/// Deterministic category-themed flat 2D SVG synthesizer for every remaining Unicode emoji so
/// Cockpit NEVER falls back to native OS emoji fonts.
fn synthesize_category_svg(emoji: &str) -> String {
    let mut chars = emoji.chars();
    let first = chars.next().unwrap_or('⭐');
    let second = chars.next();

    if is_regional_indicator(first)
        && let Some(c2) = second
        && is_regional_indicator(c2)
    {
        return synthesize_flag_svg(first, c2);
    }

    if is_keycap_base(first) && emoji.contains('\u{20E3}') {
        return synthesize_keycap_svg(first);
    }

    // Deterministic hash across all scalar values of the emoji sequence.
    let mut h: u32 = 2166136261;
    for c in emoji.chars() {
        h ^= c as u32;
        h = h.wrapping_mul(16777619);
    }
    let cp = first as u32;

    let inner = match cp {
        // Faces & Emoticons
        0x1F600..=0x1F64F | 0x1F910..=0x1F92F | 0x1F970..=0x1F97A | 0x1FAE0..=0x1FAE9 => {
            let face_col = match h % 4 {
                0 | 1 | 2 => "#FFDC4A",
                _ => "#FFD5C2",
            };
            let mouth = match h % 3 {
                0 => r##"<path d="M11 19.5C13 22 19 22 21 19.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/>"##,
                1 => r##"<circle cx="16" cy="20.5" r="2.5" fill="#22242E"/>"##,
                _ => r##"<path d="M11.5 20.5H20.5" stroke="#22242E" stroke-width="2.2" stroke-linecap="round"/>"##,
            };
            format!(
                r##"<circle cx="16" cy="16" r="14" fill="{face_col}"/><circle cx="11.2" cy="13.5" r="1.8" fill="#22242E"/><circle cx="20.8" cy="13.5" r="1.8" fill="#22242E"/><circle cx="8" cy="17.8" r="2.1" fill="#FF7A96" fill-opacity="0.5"/>{mouth}"##
            )
        }
        // Animals & Creatures
        0x1F400..=0x1F43F | 0x1F980..=0x1F9AE | 0x1FAB0..=0x1FAB3 | 0x1FABB..=0x1FABF => {
            const BG: &[&str] = &["#FFD5C2", "#5FD68E", "#4CC2FF", "#FFB3CC", "#FFDC4A", "#AC72F5"];
            let c = BG[(h as usize) % BG.len()];
            format!(
                r##"<circle cx="8.5" cy="9" r="4.2" fill="{c}"/><circle cx="23.5" cy="9" r="4.2" fill="{c}"/><circle cx="16" cy="17.5" r="11.5" fill="{c}"/><circle cx="11.5" cy="15.5" r="1.8" fill="#22242E"/><circle cx="20.5" cy="15.5" r="1.8" fill="#22242E"/><ellipse cx="16" cy="19.5" rx="2.6" ry="1.8" fill="#22242E"/>"##
            )
        }
        // Food & Drink
        0x1F32D..=0x1F32F | 0x1F350..=0x1F37F | 0x1F950..=0x1F96F | 0x1FAD0..=0x1FADF => {
            const ACC: &[&str] = &["#F2443A", "#FFB83D", "#5FD68E", "#FF7A96", "#FFDC4A", "#AC72F5"];
            let c = ACC[(h as usize) % ACC.len()];
            format!(
                r##"<circle cx="16" cy="16" r="13.5" fill="#E6ECF8"/><circle cx="16" cy="16" r="9.5" fill="{c}"/><circle cx="13" cy="13.5" r="2" fill="#FFFFFF" fill-opacity="0.7"/>"##
            )
        }
        // Nature, Plants & Weather
        0x1F300..=0x1F32C | 0x1F330..=0x1F34F | 0x1FAB4..=0x1FABA => {
            const NAT: &[&str] = &["#5FD68E", "#0EC7B0", "#4CC2FF", "#FFB3CC", "#FFDC4A"];
            let c = NAT[(h as usize) % NAT.len()];
            format!(
                r##"<circle cx="16" cy="16" r="13" fill="{c}"/><path d="M10 22C10 14 14.5 10 22 10C22 17.5 17.5 22 10 22Z" fill="#FFFFFF" fill-opacity="0.85"/>"##
            )
        }
        // Transport & Places
        0x1F680..=0x1F6FF => {
            const TR: &[&str] = &["#4CC2FF", "#F2443A", "#FFB83D", "#0EC7B0", "#AC72F5"];
            let c = TR[(h as usize) % TR.len()];
            format!(
                r##"<rect x="4" y="10" width="24" height="12.5" rx="4.5" fill="{c}"/><rect x="8" y="13" width="16" height="4.5" rx="1.8" fill="#E6ECF8"/><circle cx="10" cy="23.5" r="3" fill="#22242E"/><circle cx="22" cy="23.5" r="3" fill="#22242E"/>"##
            )
        }
        // Activities, Sports & Celebration
        0x1F380..=0x1F3CF | 0x1F93A..=0x1F94F | 0x1FA80..=0x1FA8F => {
            const ACT: &[&str] = &["#AC72F5", "#F2443A", "#FFDC4A", "#4CC2FF", "#0EC7B0"];
            let c = ACT[(h as usize) % ACT.len()];
            format!(
                r##"<rect x="3.5" y="3.5" width="25" height="25" rx="8" fill="{c}"/><path d="M16 8.5L18.2 13.2L23.2 14L19.6 17.5L20.5 22.5L16 20.1L11.5 22.5L12.4 17.5L8.8 14L13.8 13.2L16 8.5Z" fill="#FFFFFF"/>"##
            )
        }
        // Objects, People & Clothing
        0x1F440..=0x1F5FF | 0x1F930..=0x1F939 | 0x1F9B0..=0x1F9FF | 0x1FA70..=0x1FA7F | 0x1FA90..=0x1FAFF => {
            const OBJ: &[&str] = &["#4CC2FF", "#AC72F5", "#0EC7B0", "#FFB83D", "#FF7A96", "#5FD68E"];
            let c = OBJ[(h as usize) % OBJ.len()];
            format!(
                r##"<rect x="3.5" y="3.5" width="25" height="25" rx="8" fill="{c}"/><circle cx="16" cy="16" r="6" fill="#FFFFFF" fill-opacity="0.9"/><circle cx="16" cy="16" r="2.6" fill="{c}"/>"##
            )
        }
        // Symbols, Dingbats, Enclosed & Arrows
        _ => {
            const SYM: &[&str] = &["#4CC2FF", "#0EC7B0", "#AC72F5", "#FFB83D", "#FF7A96", "#5FD68E"];
            let c = SYM[(h as usize) % SYM.len()];
            format!(
                r##"<rect x="3.5" y="3.5" width="25" height="25" rx="9" fill="{c}"/><path d="M16 9.5L22.5 16L16 22.5L9.5 16L16 9.5Z" fill="#FFFFFF"/>"##
            )
        }
    };

    wrap_svg(&inner)
}

/// Returns a strictly flat 2D vector SVG (`<svg ...>...</svg>`, zero gradients) for ANY Unicode
/// emoji sequence.
pub(crate) fn svg_for_emoji(emoji: &str) -> Cow<'static, str> {
    let key = canonical_emoji_key(emoji);
    if let Some(svg) = lookup_handcrafted_svg(&key) {
        if let Some(skin_hex) = extract_skin_tone_hex(emoji)
            && svg.contains("#FFD5C2")
        {
            return Cow::Owned(svg.replace("#FFD5C2", skin_hex));
        }
        return Cow::Borrowed(svg);
    }

    // For ZWJ sequences whose full sequence isn't in the table, check the leading base emoji.
    if emoji.contains('\u{200D}')
        && let Some(first_part) = emoji.split('\u{200D}').next()
    {
        let first_key = canonical_emoji_key(first_part);
        if let Some(svg) = lookup_handcrafted_svg(&first_key) {
            if let Some(skin_hex) = extract_skin_tone_hex(emoji)
                && svg.contains("#FFD5C2")
            {
                return Cow::Owned(svg.replace("#FFD5C2", skin_hex));
            }
            return Cow::Borrowed(svg);
        }
    }

    Cow::Owned(synthesize_category_svg(emoji))
}

struct EmojiRasterCache {
    tick: u64,
    entries: HashMap<(String, i32), (u64, Arc<gpui::RenderImage>)>,
}

impl EmojiRasterCache {
    fn new() -> Self {
        Self {
            tick: 0,
            entries: HashMap::with_capacity(64),
        }
    }

    fn get_or_insert(
        &mut self,
        renderer: &gpui::SvgRenderer,
        emoji: &str,
        phys_px: i32,
    ) -> Result<Arc<gpui::RenderImage>, gpui::ImageCacheError> {
        let clamped = phys_px.clamp(12, 128);
        let key = (emoji.to_owned(), clamped);
        self.tick = self.tick.wrapping_add(1);
        let now = self.tick;

        if let Some((last_used, img)) = self.entries.get_mut(&key) {
            *last_used = now;
            return Ok(img.clone());
        }

        let svg = svg_for_emoji(emoji);
        let parsed = renderer
            .parse_svg(svg.as_bytes())
            .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;
        let target = gpui::Size::new(gpui::DevicePixels(clamped), gpui::DevicePixels(clamped));
        let rendered = renderer
            .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
            .map_err(|e| gpui::ImageCacheError::Other(Arc::new(anyhow::anyhow!("{e}"))))?;

        if self.entries.len() >= MAX_CACHE_ENTRIES
            && let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, (t, _))| *t)
                .map(|(k, _)| k.clone())
            && let Some((_, evicted)) = self.entries.remove(&oldest_key)
        {
            crate::thumb_cache::queue_gpu_drop(evicted);
        }

        self.entries.insert(key, (now, rendered.clone()));
        Ok(rendered)
    }
}

thread_local! {
    static EMOJI_RASTER_CACHE: RefCell<EmojiRasterCache> = RefCell::new(EmojiRasterCache::new());
}

/// Rasterizes a flat 2D emoji into a cached HiDPI `RenderImage` (bounded to 256 entries).
pub(crate) fn rasterize_emoji(
    renderer: &gpui::SvgRenderer,
    emoji: &str,
    phys_px: i32,
) -> Result<Arc<gpui::RenderImage>, gpui::ImageCacheError> {
    EMOJI_RASTER_CACHE.with(|cell| cell.borrow_mut().get_or_insert(renderer, emoji, phys_px))
}

/// Renders a single flat 2D emoji at `size_px` logical pixels using `window`'s current scale factor.
pub(crate) fn emoji_element(emoji: &str, size_px: f32, window: &Window) -> AnyElement {
    let scale = window.scale_factor();
    let phys_px = (size_px * scale).round().clamp(12.0, 128.0) as i32;
    let owned = emoji.to_owned();
    gpui::img(move |_win: &mut Window, cx: &mut App| {
        Some(rasterize_emoji(&cx.svg_renderer(), &owned, phys_px))
    })
    .flex_shrink_0()
    .size(px(size_px))
    .into_any_element()
}

/// Renders a single flat 2D emoji at `size_px` logical pixels, resolving `window.scale_factor()`
/// dynamically at paint time (usable in render functions that don't carry `&Window`).
pub(crate) fn emoji_element_auto(emoji: &str, size_px: f32) -> AnyElement {
    let owned = emoji.to_owned();
    gpui::img(move |window: &mut Window, cx: &mut App| {
        let phys_px = (size_px * window.scale_factor()).round().clamp(12.0, 128.0) as i32;
        Some(rasterize_emoji(&cx.svg_renderer(), &owned, phys_px))
    })
    .flex_shrink_0()
    .size(px(size_px))
    .into_any_element()
}

/// Splits plain text into word-sized tokens (preserving trailing spaces) so flex-wrap lines break
/// cleanly between words around inline flat 2D emoji elements.
fn split_word_tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i > start {
            out.push(&text[start..i]);
        } else {
            // Fallback safety for non-ASCII whitespace
            let ch = text[i..].chars().next().unwrap();
            i += ch.len_utf8();
            out.push(&text[start..i]);
        }
    }
    out
}

/// Extracts the visible trimmed word and preserves leading/trailing ASCII space advance
/// as explicit pixel margins (GPUI flex children collapse trailing spaces in single-line divs).
fn word_token_margins(tok: &str, size_px: f32) -> (&str, f32, f32) {
    let space_w = (size_px * 0.27).max(3.0);
    let trimmed_start = tok.trim_start_matches(' ');
    let lead_spaces = tok.len() - trimmed_start.len();
    let trimmed = trimmed_start.trim_end_matches(' ');
    let trail_spaces = trimmed_start.len() - trimmed.len();
    (
        trimmed,
        lead_spaces as f32 * space_w,
        trail_spaces as f32 * space_w,
    )
}

/// Renders `text` with every Unicode emoji replaced inline by a crisp flat 2D SVG emoji.
pub(crate) fn render_text_with_flat_emojis(
    text: &str,
    size_px: f32,
    text_color: Hsla,
    window: &Window,
) -> AnyElement {
    if !contains_emoji(text) {
        return div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_size(px(size_px))
            .text_color(text_color)
            .child(text.to_owned())
            .into_any_element();
    }

    let emoji_px = (size_px * 1.12).clamp(13.0, 42.0);
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() == 1 {
        return render_inline_line(text, size_px, emoji_px, text_color, Some(window));
    }

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(2.0))
        .children(
            lines
                .into_iter()
                .map(|line| render_inline_line(line, size_px, emoji_px, text_color, Some(window))),
        )
        .into_any_element()
}

/// Selectable variant of `render_text_with_flat_emojis_auto` for chat bubbles & table cells.
pub(crate) fn render_selectable_text_with_flat_emojis(
    id: impl Into<gpui::ElementId>,
    text: &str,
    size_px: f32,
    text_color: Hsla,
) -> AnyElement {
    let id = id.into();
    if !contains_emoji(text) {
        return div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_size(px(size_px))
            .text_color(text_color)
            .child(
                gpui_kit::base::SelectableText::new(id, text.to_owned())
                    .document_order(crate::chat_clipboard::current_selection_order()),
            )
            .into_any_element();
    }

    let emoji_px = (size_px * 1.12).clamp(13.0, 42.0);
    let collector = crate::selectable_flow::FlowCollector::new();
    let mut seq = 0u64;
    let mut container = v_flex().w_full().min_w_0().gap(px(2.0));

    for (line_ix, line) in text.split('\n').enumerate() {
        if line.is_empty() {
            container = container.child(div().h(px(size_px * 1.35)));
            continue;
        }
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .text_size(px(size_px))
            .line_height(px(size_px * 1.45))
            .text_color(text_color);
        for seg in split_emoji_runs(line) {
            match seg {
                EmojiSegment::Emoji(em) => {
                    seq += 1;
                    let icon = div()
                        .flex_shrink_0()
                        .px(px(1.5))
                        .pb(px(1.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(emoji_element_auto(em, emoji_px))
                        .into_any_element();
                    row = row.child(crate::selectable_flow::SelectableFlowEmoji::new(
                        collector.clone(),
                        seq,
                        line_ix,
                        em.to_owned(),
                        icon,
                    ));
                }
                EmojiSegment::Text(txt) => {
                    for tok in split_word_tokens(txt) {
                        let (word, lead_px, trail_px) = word_token_margins(tok, size_px);
                        if word.is_empty() {
                            let w = lead_px + trail_px;
                            if w > 0.0 {
                                row = row.child(div().w(px(w)).flex_shrink_0());
                            }
                            continue;
                        }
                        seq += 1;
                        row = row.child(
                            div()
                                .when(lead_px > 0.0, |d| d.ml(px(lead_px)))
                                .when(trail_px > 0.0, |d| d.mr(px(trail_px)))
                                .child(crate::selectable_flow::SelectableFlowToken::new(
                                    collector.clone(),
                                    seq,
                                    line_ix,
                                    lead_px > 0.0,
                                    trail_px > 0.0,
                                    word.to_owned(),
                                )),
                        );
                    }
                }
            }
        }
        container = container.child(row);
    }

    crate::selectable_flow::SelectableFlowBlock::new(id, collector, container.into_any_element())
        .into_any_element()
}

/// Same as `render_text_with_flat_emojis`, resolving HiDPI scale dynamically at paint time.
pub(crate) fn render_text_with_flat_emojis_auto(
    text: &str,
    size_px: f32,
    text_color: Hsla,
) -> AnyElement {
    if !contains_emoji(text) {
        return div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_size(px(size_px))
            .text_color(text_color)
            .child(text.to_owned())
            .into_any_element();
    }

    let emoji_px = (size_px * 1.12).clamp(13.0, 42.0);
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.len() == 1 {
        return render_inline_line(text, size_px, emoji_px, text_color, None);
    }

    v_flex()
        .w_full()
        .min_w_0()
        .gap(px(2.0))
        .children(
            lines
                .into_iter()
                .map(|line| render_inline_line(line, size_px, emoji_px, text_color, None)),
        )
        .into_any_element()
}

fn render_inline_line(
    line: &str,
    size_px: f32,
    emoji_px: f32,
    text_color: Hsla,
    window: Option<&Window>,
) -> AnyElement {
    if line.is_empty() {
        return div().h(px(size_px * 1.35)).into_any_element();
    }
    let mut row = h_flex()
        .w_full()
        .min_w_0()
        .flex_wrap()
        .items_center()
        .text_size(px(size_px))
        .line_height(px(size_px * 1.45))
        .text_color(text_color);

    for seg in split_emoji_runs(line) {
        match seg {
            EmojiSegment::Text(txt) => {
                for tok in split_word_tokens(txt) {
                    let (word, lead_px, trail_px) = word_token_margins(tok, size_px);
                    if word.is_empty() {
                        let w = lead_px + trail_px;
                        if w > 0.0 {
                            row = row.child(div().w(px(w)).flex_shrink_0());
                        }
                    } else {
                        let mut el = div().child(word.to_owned());
                        if lead_px > 0.0 {
                            el = el.ml(px(lead_px));
                        }
                        if trail_px > 0.0 {
                            el = el.mr(px(trail_px));
                        }
                        row = row.child(el);
                    }
                }
            }
            EmojiSegment::Emoji(em) => {
                let el = match window {
                    Some(w) => emoji_element(em, emoji_px, w),
                    None => emoji_element_auto(em, emoji_px),
                };
                row = row.child(
                    div()
                        .flex_shrink_0()
                        .px(px(1.5))
                        .pb(px(1.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(el),
                );
            }
        }
    }
    row.into_any_element()
}

// ── Markdown Block Parser & Renderer (for GPUI TextView) ──────────────────────────────────────

#[derive(Clone, Debug)]
struct EmojiMarkdownSpan {
    text: String,
    bold: bool,
    italic: bool,
    strike: bool,
    code: bool,
    link_url: Option<String>,
}

#[derive(Clone, Debug)]
struct EmojiMarkdownBlockData {
    heading_level: Option<u8>,
    lines: Vec<Vec<EmojiMarkdownSpan>>,
}

fn node_contains_emoji(node: &markdown_ast::Node) -> bool {
    match node {
        markdown_ast::Node::Text(t) => contains_emoji(&t.value),
        markdown_ast::Node::InlineCode(_) => false,
        other => other
            .children()
            .is_some_and(|ch| ch.iter().any(node_contains_emoji)),
    }
}

fn node_has_reference_link(node: &markdown_ast::Node) -> bool {
    matches!(node, markdown_ast::Node::LinkReference(_))
        || node
            .children()
            .is_some_and(|ch| ch.iter().any(node_has_reference_link))
}

#[derive(Clone, Default)]
struct InlineStyleCtx {
    bold: bool,
    italic: bool,
    strike: bool,
    link_url: Option<String>,
}

fn collect_markdown_spans(
    node: &markdown_ast::Node,
    style: &InlineStyleCtx,
    lines: &mut Vec<Vec<EmojiMarkdownSpan>>,
    plain_out: &mut String,
) {
    match node {
        markdown_ast::Node::Text(t) => {
            plain_out.push_str(&t.value);
            for (idx, part) in t.value.split('\n').enumerate() {
                if idx > 0 {
                    lines.push(Vec::new());
                }
                if !part.is_empty() {
                    lines.last_mut().unwrap().push(EmojiMarkdownSpan {
                        text: part.to_owned(),
                        bold: style.bold,
                        italic: style.italic,
                        strike: style.strike,
                        code: false,
                        link_url: style.link_url.clone(),
                    });
                }
            }
        }
        markdown_ast::Node::InlineCode(c) => {
            plain_out.push_str(&c.value);
            lines.last_mut().unwrap().push(EmojiMarkdownSpan {
                text: c.value.clone(),
                bold: style.bold,
                italic: false,
                strike: style.strike,
                code: true,
                link_url: style.link_url.clone(),
            });
        }
        markdown_ast::Node::Strong(s) => {
            let mut next = style.clone();
            next.bold = true;
            for ch in &s.children {
                collect_markdown_spans(ch, &next, lines, plain_out);
            }
        }
        markdown_ast::Node::Emphasis(e) => {
            let mut next = style.clone();
            next.italic = true;
            for ch in &e.children {
                collect_markdown_spans(ch, &next, lines, plain_out);
            }
        }
        markdown_ast::Node::Delete(d) => {
            let mut next = style.clone();
            next.strike = true;
            for ch in &d.children {
                collect_markdown_spans(ch, &next, lines, plain_out);
            }
        }
        markdown_ast::Node::Link(l) => {
            let mut next = style.clone();
            next.link_url = Some(l.url.clone());
            for ch in &l.children {
                collect_markdown_spans(ch, &next, lines, plain_out);
            }
        }
        markdown_ast::Node::Break(_) => {
            plain_out.push('\n');
            lines.push(Vec::new());
        }
        other => {
            if let Some(children) = other.children() {
                for ch in children {
                    collect_markdown_spans(ch, style, lines, plain_out);
                }
            }
        }
    }
}

/// Custom `TextView` block parser that intercepts Markdown paragraphs & headings containing
/// Unicode emojis so they render with Cockpit's flat 2D vector emojis instead of OS glyphs.
/// Non-emoji blocks return `None` immediately, preserving the native fast path untouched.
pub(crate) fn parse_emoji_markdown_block(
    node: &markdown_ast::Node,
    ctx: &MarkdownParseContext<'_>,
) -> Option<MarkdownNode> {
    let (heading_level, children, pos) = match node {
        markdown_ast::Node::Paragraph(p) => (None, &p.children, p.position.as_ref()),
        markdown_ast::Node::Heading(h) => (Some(h.depth), &h.children, h.position.as_ref()),
        _ => return None,
    };

    if !node_contains_emoji(node) || node_has_reference_link(node) {
        return None;
    }

    let mut lines: Vec<Vec<EmojiMarkdownSpan>> = vec![Vec::new()];
    let mut plain_text = String::new();
    let style = InlineStyleCtx::default();
    for ch in children {
        collect_markdown_spans(ch, &style, &mut lines, &mut plain_text);
    }

    let raw_markdown = pos
        .and_then(|p| ctx.source().get(p.start.offset..p.end.offset))
        .map(str::to_string)
        .unwrap_or_else(|| plain_text.clone());

    let data = EmojiMarkdownBlockData {
        heading_level,
        lines,
    };

    Some(
        MarkdownNode::new(EMOJI_MARKDOWN_BLOCK_NAME, data)
            .text(plain_text)
            .markdown(raw_markdown),
    )
}

/// Renders an intercepted Markdown paragraph or heading with inline flat 2D vector emojis.
pub(crate) fn render_emoji_markdown_block(
    node: &MarkdownNode,
    window: &mut Window,
    cx: &mut App,
    open_link: Arc<dyn Fn(&str, &mut Window, &mut App) + Send + Sync>,
) -> AnyElement {
    let Some(data) = node.data::<EmojiMarkdownBlockData>() else {
        return div().into_any_element();
    };

    let is_dark = cx.theme().is_dark();
    let fg = cx.theme().foreground;
    let link_color = cx.theme().link;
    let code_bg: Hsla = if is_dark {
        hsla(0.0, 0.0, 1.0, 0.09)
    } else {
        hsla(0.0, 0.0, 0.0, 0.06)
    };
    let code_fg: Hsla = if is_dark {
        hsla(0.60, 0.30, 0.90, 1.0)
    } else {
        hsla(0.60, 0.32, 0.18, 1.0)
    };

    let base_px = match data.heading_level {
        Some(1) => crate::readability::text(22.0),
        Some(2) => crate::readability::text(19.0),
        Some(3) => crate::readability::text(17.0),
        Some(_) => crate::readability::text(15.5),
        None => crate::readability::text(15.0),
    };
    let emoji_px = (base_px * 1.12).clamp(14.0, 32.0);
    let is_heading = data.heading_level.is_some();

    let collector = crate::selectable_flow::FlowCollector::new();
    let mut seq = 0u64;
    let block_id = crate::app::table_copy_key(node.as_text());
    let mut container = v_flex()
        .w_full()
        .min_w_0()
        .gap(ui_px(2.0))
        .when(is_heading, |d| d.pt(ui_px(4.0)).pb(ui_px(2.0)));

    for (line_ix, spans) in data.lines.iter().enumerate() {
        let mut row = h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .items_center()
            .text_size(px(base_px))
            .line_height(px(base_px * 1.5))
            .text_color(fg)
            .when(is_heading, |r| r.font_weight(FontWeight::SEMIBOLD));

        for (span_ix, span) in spans.iter().enumerate() {
            if span.code {
                seq += 1;
                row = row.child(
                    div()
                        .px(ui_px(4.5))
                        .py(ui_px(0.5))
                        .mx(ui_px(1.0))
                        .rounded(ui_px(4.0))
                        .bg(code_bg)
                        .font_family(crate::theme::MONO_FONT)
                        .text_size(px((base_px - 1.5).max(11.0)))
                        .text_color(code_fg)
                        .child(crate::selectable_flow::SelectableFlowToken::new(
                            collector.clone(),
                            seq,
                            line_ix,
                            false,
                            false,
                            span.text.clone(),
                        )),
                );
                continue;
            }

            for (seg_ix, seg) in split_emoji_runs(&span.text).into_iter().enumerate() {
                match seg {
                    EmojiSegment::Emoji(em) => {
                        seq += 1;
                        let icon = div()
                            .flex_shrink_0()
                            .px(px(1.5))
                            .pb(px(1.0))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(emoji_element(em, emoji_px, window))
                            .into_any_element();
                        row = row.child(crate::selectable_flow::SelectableFlowEmoji::new(
                            collector.clone(),
                            seq,
                            line_ix,
                            em.to_owned(),
                            icon,
                        ));
                    }
                    EmojiSegment::Text(txt) => {
                        for (tok_ix, tok) in split_word_tokens(txt).into_iter().enumerate() {
                            let (word, lead_px, trail_px) = word_token_margins(tok, base_px);
                            if word.is_empty() {
                                let w = lead_px + trail_px;
                                if w > 0.0 {
                                    row = row.child(div().w(px(w)).flex_shrink_0());
                                }
                                continue;
                            }
                            seq += 1;
                            let token_el = crate::selectable_flow::SelectableFlowToken::new(
                                collector.clone(),
                                seq,
                                line_ix,
                                lead_px > 0.0,
                                trail_px > 0.0,
                                word.to_owned(),
                            );
                            if let Some(url) = &span.link_url {
                                let url_owned = url.clone();
                                let open = open_link.clone();
                                let key = line_ix
                                    .wrapping_mul(10_000)
                                    .wrapping_add(span_ix.wrapping_mul(100))
                                    .wrapping_add(seg_ix.wrapping_mul(16))
                                    .wrapping_add(tok_ix);
                                row = row.child(
                                    div()
                                        .id(("flat-emoji-md-link", key))
                                        .cursor_pointer()
                                        .text_color(link_color)
                                        .underline()
                                        .when(lead_px > 0.0, |d| d.ml(px(lead_px)))
                                        .when(trail_px > 0.0, |d| d.mr(px(trail_px)))
                                        .when(span.bold, |d| d.font_weight(FontWeight::BOLD))
                                        .when(span.italic, |d| d.italic())
                                        .when(span.strike, |d| d.line_through())
                                        .on_click(move |_, w, cx| open(&url_owned, w, cx))
                                        .child(token_el),
                                );
                            } else {
                                row = row.child(
                                    div()
                                        .when(lead_px > 0.0, |d| d.ml(px(lead_px)))
                                        .when(trail_px > 0.0, |d| d.mr(px(trail_px)))
                                        .when(span.bold, |d| d.font_weight(FontWeight::BOLD))
                                        .when(span.italic, |d| d.italic())
                                        .when(span.strike, |d| d.line_through())
                                        .child(token_el),
                                );
                            }
                        }
                    }
                }
            }
        }
        container = container.child(row);
    }

    crate::selectable_flow::SelectableFlowBlock::new(
        gpui::SharedString::from(format!("flat-emoji-md-{block_id}")),
        collector,
        container.into_any_element(),
    )
    .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_emoji_runs_handles_mixed_zwj_flags_keycaps_and_skin_tones() {
        let sample = "Hi 😀! Ship 🚀 to 🇪🇸 & 🇺🇸 with 👍🏽, 👨‍👩‍👧‍👦, 1️⃣, ❤️‍🔥, and ✓ plain.";
        let segs = split_emoji_runs(sample);
        let emojis: Vec<&str> = segs
            .iter()
            .filter_map(|s| match s {
                EmojiSegment::Emoji(e) => Some(*e),
                EmojiSegment::Text(_) => None,
            })
            .collect();
        assert_eq!(
            emojis,
            vec!["😀", "🚀", "🇪🇸", "🇺🇸", "👍🏽", "👨‍👩‍👧‍👦", "1️⃣", "❤️‍🔥"]
        );

        // Lossless round-trip check.
        let reconstructed: String = segs
            .iter()
            .map(|s| match s {
                EmojiSegment::Text(t) | EmojiSegment::Emoji(t) => *t,
            })
            .collect();
        assert_eq!(reconstructed, sample);
        assert!(contains_emoji(sample));
        assert!(!contains_emoji("Plain ASCII & ✓ ★ → text without emojis"));
    }

    #[test]
    fn svg_for_emoji_is_strictly_flat_2d_with_zero_gradients() {
        let samples = [
            // Faces
            "😀", "😂", "😊", "😉", "😍", "🤩", "🤔", "😱", "😭", "😡", "😈", "🥺", "😎",
            "🤓", "😴", "🥳", "🫠", "🤯", "🫡", "🤗",
            // Gestures & skin tones
            "👍", "👍🏽", "👏", "👋", "🙏", "💪🏿", "🫶",
            // Hearts
            "❤️", "🩷", "💜", "💙", "💚", "💛", "💖", "💔", "❤️‍🔥",
            // Tech & Dev
            "🚀", "✨", "🔥", "⚡", "✅", "❌", "⚠️", "💡", "⚙️", "🔧", "💻", "📱", "🔒",
            "🔑", "📁", "📄", "📊", "🔍", "🔔", "📅", "⏰", "📌", "🔗", "🌐", "📦", "🐛",
            "🤖", "🧠", "🪄", "🏆", "👑", "🎯", "🎨", "🎵", "📷", "🎬", "🎤", "🎧", "☕",
            "🍕", "🐸", "🐱", "🐶", "🦊", "🐻", "🐼", "⭐", "☀️", "🌙", "☁️", "🌈", "🍃",
            "🌱", "🍄", "👻", "🐙", "🐧", "🦆", "🐥", "🦭",
            // Flags & keycaps
            "🇺🇸", "🇪🇸", "🇲🇽", "🇯🇵", "🇦🇶", "1️⃣", "#️⃣",
            // Arbitrary extended Unicode emojis (synthesizer)
            "🥑", "🦕", "🛸", "🧸", "🪬", "🪩", "🪼", "🦚", "🥐", "🎸",
        ];

        let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
        for em in samples {
            let svg = svg_for_emoji(em);
            assert!(
                svg.starts_with("<svg ") && svg.ends_with("</svg>"),
                "invalid SVG wrapper for {em}: {svg}"
            );
            assert!(
                !svg.contains("linearGradient") && !svg.contains("radialGradient"),
                "gradient found in strictly flat 2D emoji {em}"
            );
            assert!(
                !svg.contains("<text"),
                "<text> found in flat 2D emoji {em} (must be pure vector paths)"
            );
            let parsed = renderer
                .parse_svg(svg.as_bytes())
                .unwrap_or_else(|e| panic!("SVG parse failed for {em}: {e}"));
            let target = gpui::Size::new(gpui::DevicePixels(32), gpui::DevicePixels(32));
            let img = renderer
                .render_parsed(&parsed, gpui::SvgSize::ExactSize(target))
                .unwrap_or_else(|e| panic!("SVG rasterize failed for {em}: {e}"));
            let rgba = img.as_bytes(0).expect("frame 0 bytes");
            let visible = rgba.chunks_exact(4).filter(|p| p[3] > 20).count();
            assert!(
                visible > 20,
                "emoji {em} rasterized nearly empty ({visible} visible px)"
            );
        }
    }

    #[test]
    fn raster_cache_stays_strictly_bounded_at_max_capacity() {
        let renderer = gpui::SvgRenderer::new(Arc::new(gpui::AssetRegistry::default()));
        let mut cache = EmojiRasterCache::new();
        // Rasterize 310 distinct emojis (well above MAX_CACHE_ENTRIES = 256).
        for offset in 0u32..310 {
            let cp = 0x1F300 + offset;
            if let Some(ch) = char::from_u32(cp) {
                let mut buf = [0u8; 4];
                let s = ch.encode_utf8(&mut buf);
                cache
                    .get_or_insert(&renderer, s, 32)
                    .expect("rasterize into bounded cache");
                assert!(
                    cache.entries.len() <= MAX_CACHE_ENTRIES,
                    "cache exceeded max capacity: {} > {}",
                    cache.entries.len(),
                    MAX_CACHE_ENTRIES
                );
            }
        }
        assert_eq!(cache.entries.len(), MAX_CACHE_ENTRIES);
    }
}
