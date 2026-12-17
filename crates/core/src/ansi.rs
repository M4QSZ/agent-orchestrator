use serde::{Deserialize, Serialize};

/// Basic ANSI color palette mapped from SGR codes (30..37, 90..97, 256-color, RGB).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnsiColor {
    Default,
    Black,
    Red,
    Green,
    Yellow,
    Blue,
    Magenta,
    Cyan,
    White,
    BrightBlack,
    BrightRed,
    BrightGreen,
    BrightYellow,
    BrightBlue,
    BrightMagenta,
    BrightCyan,
    BrightWhite,
    Rgb(u8, u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AnsiStyle {
    pub fg: Option<AnsiColor>,
    pub bg: Option<AnsiColor>,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StyledSegment {
    pub text: String,
    pub style: AnsiStyle,
}

/// Returns `true` if `s` contains an ANSI escape (`0x1B`) or carriage return (`\r`).
#[inline]
pub fn contains_ansi_or_cr(s: &str) -> bool {
    s.as_bytes().iter().any(|&b| b == 0x1B || b == b'\r')
}

/// Stateful ANSI SGR parser that tracks styling across streamed chunks and strips
/// non-SGR terminal control sequences (CSI cursor moves, OSC titles, etc.).
#[derive(Debug, Default, Clone)]
pub struct AnsiParser {
    current: AnsiStyle,
}

impl AnsiParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn parse_chunk(&mut self, input: &str) -> Vec<StyledSegment> {
        let mut segments = Vec::new();
        let mut plain_buf = String::new();
        let bytes = input.as_bytes();
        let mut i = 0;

        while i < bytes.len() {
            if bytes[i] == 0x1B {
                if !plain_buf.is_empty() {
                    segments.push(StyledSegment {
                        text: std::mem::take(&mut plain_buf),
                        style: self.current,
                    });
                }

                // CSI sequence: ESC [ ... <final byte 0x40..=0x7E>
                if i + 1 < bytes.len() && bytes[i + 1] == b'[' {
                    let mut j = i + 2;
                    while j < bytes.len() && !(0x40..=0x7E).contains(&bytes[j]) {
                        j += 1;
                    }
                    if j < bytes.len() {
                        if bytes[j] == b'm'
                            && let Some(params) = input.get(i + 2..j)
                        {
                            self.apply_sgr(params);
                        }
                        i = j + 1;
                        continue;
                    }
                    break;
                }

                // OSC sequence: ESC ] ... (BEL or ST)
                if i + 1 < bytes.len() && bytes[i + 1] == b']' {
                    let mut j = i + 2;
                    while j < bytes.len() {
                        if bytes[j] == 0x07 {
                            j += 1;
                            break;
                        }
                        if bytes[j] == 0x1B && j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                            j += 2;
                            break;
                        }
                        j += 1;
                    }
                    i = j;
                    continue;
                }

                // Skip other single-char escape sequences without landing mid-UTF-8 char.
                i += 1;
                if let Some(next_ch) = input.get(i..).and_then(|s| s.chars().next()) {
                    i += next_ch.len_utf8();
                }
                continue;
            }

            if bytes[i] == b'\r' {
                i += 1;
                continue;
            }

            // Copy valid UTF-8 scalar at `i` (snap forward safely if a malformed sequence landed off-boundary).
            if let Some(ch) = input.get(i..).and_then(|s| s.chars().next()) {
                plain_buf.push(ch);
                i += ch.len_utf8();
            } else {
                i += 1;
            }
        }

        if !plain_buf.is_empty() {
            segments.push(StyledSegment {
                text: plain_buf,
                style: self.current,
            });
        }

        segments
    }

    /// Returns `true` if `s` contains an ANSI escape (`0x1B`) or carriage return (`\r`).
    #[inline]
    pub fn contains_ansi_or_cr(s: &str) -> bool {
        contains_ansi_or_cr(s)
    }

    pub fn strip_ansi(input: &str) -> String {
        if !contains_ansi_or_cr(input) {
            return input.to_string();
        }
        let mut parser = Self::new();
        parser
            .parse_chunk(input)
            .into_iter()
            .map(|seg| seg.text)
            .collect()
    }

    fn apply_sgr(&mut self, params: &str) {
        if params.is_empty() {
            self.current = AnsiStyle::default();
            return;
        }

        let codes: Vec<u16> = params
            .split(';')
            .filter_map(|p| {
                if p.is_empty() {
                    Some(0)
                } else {
                    p.parse::<u16>().ok()
                }
            })
            .collect();

        let mut idx = 0;
        while idx < codes.len() {
            match codes[idx] {
                0 => self.current = AnsiStyle::default(),
                1 => self.current.bold = true,
                2 => self.current.dim = true,
                3 => self.current.italic = true,
                4 => self.current.underline = true,
                22 => {
                    self.current.bold = false;
                    self.current.dim = false;
                }
                23 => self.current.italic = false,
                24 => self.current.underline = false,
                30 => self.current.fg = Some(AnsiColor::Black),
                31 => self.current.fg = Some(AnsiColor::Red),
                32 => self.current.fg = Some(AnsiColor::Green),
                33 => self.current.fg = Some(AnsiColor::Yellow),
                34 => self.current.fg = Some(AnsiColor::Blue),
                35 => self.current.fg = Some(AnsiColor::Magenta),
                36 => self.current.fg = Some(AnsiColor::Cyan),
                37 => self.current.fg = Some(AnsiColor::White),
                39 => self.current.fg = None,
                90 => self.current.fg = Some(AnsiColor::BrightBlack),
                91 => self.current.fg = Some(AnsiColor::BrightRed),
                92 => self.current.fg = Some(AnsiColor::BrightGreen),
                93 => self.current.fg = Some(AnsiColor::BrightYellow),
                94 => self.current.fg = Some(AnsiColor::BrightBlue),
                95 => self.current.fg = Some(AnsiColor::BrightMagenta),
                96 => self.current.fg = Some(AnsiColor::BrightCyan),
                97 => self.current.fg = Some(AnsiColor::BrightWhite),
                40..=47 | 49 | 100..=107 => {}
                38 if idx + 4 < codes.len() && codes[idx + 1] == 2 => {
                    self.current.fg = Some(AnsiColor::Rgb(
                        codes[idx + 2] as u8,
                        codes[idx + 3] as u8,
                        codes[idx + 4] as u8,
                    ));
                    idx += 4;
                }
                48 if idx + 4 < codes.len() && codes[idx + 1] == 2 => {
                    self.current.bg = Some(AnsiColor::Rgb(
                        codes[idx + 2] as u8,
                        codes[idx + 3] as u8,
                        codes[idx + 4] as u8,
                    ));
                    idx += 4;
                }
                _ => {}
            }
            idx += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_ansi_handles_escape_followed_by_multibyte_utf8_without_panicking() {
        assert_eq!(AnsiParser::strip_ansi("hola\x1bñmundo"), "holamundo");
        assert_eq!(AnsiParser::strip_ansi("A\x1bÁB\x1b🔥C"), "ABC");
        assert_eq!(AnsiParser::strip_ansi("fin\x1b"), "fin");
        assert_eq!(AnsiParser::strip_ansi("\x1b[32mOK\x1b[0m · ÁÉÍÓÚÑ"), "OK · ÁÉÍÓÚÑ");
    }

    #[test]
    fn strip_ansi_fast_path_and_parity() {
        let plain = "plain text line with utf8: café 🚀 and tabs\t!";
        assert!(!contains_ansi_or_cr(plain));
        assert!(!AnsiParser::contains_ansi_or_cr(plain));
        assert_eq!(AnsiParser::strip_ansi(plain), plain);

        let with_cr = "hello\r\nworld";
        assert!(contains_ansi_or_cr(with_cr));
        assert_eq!(AnsiParser::strip_ansi(with_cr), "hello\nworld");

        let with_ansi = "\x1b[1;34mhello\x1b[0m \x1b]0;title\x07world\r";
        assert!(contains_ansi_or_cr(with_ansi));
        let parsed: String = AnsiParser::new()
            .parse_chunk(with_ansi)
            .into_iter()
            .map(|seg| seg.text)
            .collect();
        assert_eq!(AnsiParser::strip_ansi(with_ansi), parsed);
    }
}
