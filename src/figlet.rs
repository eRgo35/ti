//! Reads FIGlet fonts (`.flf`) and draws text with them.
//!
//! Adapted from figlet-rs 1.0.0 (<https://github.com/yuanbohan/rs-figlet>),
//! licensed under Apache-2.0 (see `LICENSE-APACHE`). Changed for `ti`: only the
//! FIGlet part is kept, without TOIlet and zipped fonts, because figlet-rs
//! depends on a `zip` version with known vulnerabilities.

use std::collections::HashMap;
use std::str::FromStr;

const SM_EQUAL: i32 = 1;
const SM_LOWLINE: i32 = 2;
const SM_HIERARCHY: i32 = 4;
const SM_PAIR: i32 = 8;
const SM_BIGX: i32 = 16;
const SM_HARDBLANK: i32 = 32;
const SM_KERN: i32 = 64;
const SM_SMUSH: i32 = 128;

/// A FIGlet font: its layout and a glyph per character code.
#[derive(Debug, Clone)]
pub struct FIGlet {
    header_line: HeaderLine,
    fonts: HashMap<u32, FIGcharacter>,
}

impl FIGlet {
    /// Parses the text of a `.flf` file.
    pub fn from_content(contents: &str) -> Result<FIGlet, String> {
        let lines: Vec<&str> = contents.lines().collect();
        let first = lines
            .first()
            .ok_or("can not generate FIGlet font from empty string")?;
        let header_line = HeaderLine::from_str(first)?;
        if (lines.len() as i32) < header_line.comment_lines + 1 {
            return Err("can't get comments from font".to_string());
        }
        let fonts = read_fonts(&lines, &header_line)?;

        Ok(FIGlet { header_line, fonts })
    }

    pub fn has_glyph(&self, c: char) -> bool {
        self.fonts.contains_key(&u32::from(c))
    }

    /// The lines of `message` drawn with this font. Characters without a glyph
    /// are skipped; empty if nothing can be drawn.
    pub fn render(&self, message: &str) -> Vec<String> {
        let characters: Vec<&FIGcharacter> = message
            .chars()
            .filter_map(|c| self.fonts.get(&u32::from(c)))
            .collect();
        if characters.is_empty() {
            return Vec::new();
        }
        Renderer::new(&self.header_line).render(&characters)
    }
}

fn extract_one_line(
    lines: &[&str],
    index: usize,
    height: usize,
    is_last_index: bool,
) -> Result<String, String> {
    let line = lines
        .get(index)
        .ok_or_else(|| format!("can't get line at specified index:{index}"))?;

    let trimmed = line.trim_end_matches(' ');
    let mut chars: Vec<char> = trimmed.chars().collect();
    let endmark = chars
        .pop()
        .ok_or_else(|| format!("can't parse endmark at specified index:{index}"))?;
    if is_last_index && height != 1 && chars.last().copied() == Some(endmark) {
        chars.pop();
    }

    Ok(chars.into_iter().collect())
}

fn extract_one_font(
    lines: &[&str],
    start_index: usize,
    height: usize,
) -> Result<FIGcharacter, String> {
    let mut characters = vec![];
    for i in 0..height {
        let index = start_index + i;
        let is_last_index = i == height - 1;
        characters.push(extract_one_line(lines, index, height, is_last_index)?);
    }

    Ok(FIGcharacter {
        width: characters[0].chars().count() as u32,
        characters,
    })
}

fn read_required_font(
    lines: &[&str],
    headerline: &HeaderLine,
    map: &mut HashMap<u32, FIGcharacter>,
) -> Result<(), String> {
    let offset = (1 + headerline.comment_lines) as usize;
    let height = headerline.height as usize;
    let size = lines.len();

    for i in 0..=94 {
        let code = (i + 32) as u32;
        let start_index = offset + i * height;
        if start_index >= size {
            break;
        }

        let font = extract_one_font(lines, start_index, height)?;
        map.insert(code, font);
    }

    let offset = offset + 95 * height;
    let required_deutsch_characters_codes: [u32; 7] = [196, 214, 220, 228, 246, 252, 223];
    for (i, code) in required_deutsch_characters_codes.iter().enumerate() {
        let start_index = offset + i * height;
        if start_index >= size {
            break;
        }

        let font = extract_one_font(lines, start_index, height)?;
        map.insert(*code, font);
    }

    Ok(())
}

fn extract_codetag_font_code(lines: &[&str], index: usize) -> Result<Option<u32>, String> {
    let line = lines
        .get(index)
        .ok_or_else(|| "get codetag line error".to_string())?;

    let infos: Vec<&str> = line.split_whitespace().collect();
    if infos.is_empty() {
        return Err("extract code for codetag font error".to_string());
    }

    let code = infos[0].trim();
    let is_negative = code.starts_with('-');
    let unsigned = code.trim_start_matches(['-', '+']);

    let parsed = if let Some(s) = unsigned.strip_prefix("0x") {
        i64::from_str_radix(s, 16)
    } else if let Some(s) = unsigned.strip_prefix("0X") {
        i64::from_str_radix(s, 16)
    } else if unsigned.len() > 1 && unsigned.starts_with('0') {
        i64::from_str_radix(&unsigned[1..], 8)
    } else {
        unsigned.parse()
    }
    .map_err(|e| format!("{e:?}"))?;

    if is_negative {
        Ok(None)
    } else {
        u32::try_from(parsed)
            .map(Some)
            .map_err(|e| format!("{e:?}"))
    }
}

fn read_codetag_font(
    lines: &[&str],
    headerline: &HeaderLine,
    map: &mut HashMap<u32, FIGcharacter>,
) -> Result<(), String> {
    let offset = (1 + headerline.comment_lines + 102 * headerline.height) as usize;
    if offset >= lines.len() {
        return Ok(());
    }

    let codetag_height = (headerline.height + 1) as usize;
    let codetag_lines = lines.len() - offset;

    if !codetag_lines.is_multiple_of(codetag_height) {
        return Err("codetag font is illegal.".to_string());
    }

    let size = codetag_lines / codetag_height;

    for i in 0..size {
        let start_index = offset + i * codetag_height;
        if start_index >= lines.len() {
            break;
        }

        let Some(code) = extract_codetag_font_code(lines, start_index)? else {
            continue;
        };
        let font = extract_one_font(lines, start_index + 1, headerline.height as usize)?;
        map.insert(code, font);
    }

    Ok(())
}

fn read_fonts(
    lines: &[&str],
    headerline: &HeaderLine,
) -> Result<HashMap<u32, FIGcharacter>, String> {
    let mut map = HashMap::new();
    read_required_font(lines, headerline, &mut map)?;
    read_codetag_font(lines, headerline, &mut map)?;
    Ok(map)
}

#[derive(Debug, Clone)]
struct HeaderLine {
    hardblank: char,
    height: i32,
    old_layout: i32,
    comment_lines: i32,
    print_direction: Option<i32>,
    full_layout: Option<i32>,
}

impl HeaderLine {
    fn extract_required_info(infos: &[&str], index: usize, field: &str) -> Result<i32, String> {
        let val = infos.get(index).ok_or_else(|| {
            format!(
                "can't get field:{field} index:{index} from {}",
                infos.join(",")
            )
        })?;

        val.parse()
            .map_err(|_| format!("can't parse required field:{field} of {val} to i32"))
    }

    fn extract_optional_info(infos: &[&str], index: usize) -> Option<i32> {
        infos.get(index).and_then(|val| val.parse().ok())
    }

    fn effective_layout(&self) -> i32 {
        match self.full_layout {
            Some(layout) => layout,
            None if self.old_layout == 0 => SM_KERN,
            None if self.old_layout < 0 => 0,
            None => (self.old_layout & 31) | SM_SMUSH,
        }
    }

    fn is_right_to_left(&self) -> bool {
        self.print_direction == Some(1)
    }
}

impl FromStr for HeaderLine {
    type Err = String;

    fn from_str(header_line: &str) -> Result<Self, Self::Err> {
        let infos: Vec<&str> = header_line.split_whitespace().collect();

        if infos.len() < 6 {
            return Err("headerline is illegal".to_string());
        }

        // The first word is the "flf2a" signature followed by the hardblank.
        let hardblank = infos[0]
            .chars()
            .next_back()
            .filter(|_| infos[0].len() >= 6)
            .ok_or("can't get signature with hardblank from first line of font")?;
        HeaderLine::extract_required_info(&infos, 2, "baseline")?;
        HeaderLine::extract_required_info(&infos, 3, "max length")?;

        Ok(HeaderLine {
            hardblank,
            height: HeaderLine::extract_required_info(&infos, 1, "height")?,
            old_layout: HeaderLine::extract_required_info(&infos, 4, "old layout")?,
            comment_lines: HeaderLine::extract_required_info(&infos, 5, "comment lines")?,
            print_direction: HeaderLine::extract_optional_info(&infos, 6),
            full_layout: HeaderLine::extract_optional_info(&infos, 7),
        })
    }
}

#[derive(Debug, Clone)]
struct FIGcharacter {
    characters: Vec<String>,
    width: u32,
}

struct Renderer<'a> {
    header_line: &'a HeaderLine,
    prev_char_width: usize,
    cur_char_width: usize,
    max_smush: usize,
}

impl<'a> Renderer<'a> {
    fn new(header_line: &'a HeaderLine) -> Self {
        Self {
            header_line,
            prev_char_width: 0,
            cur_char_width: 0,
            max_smush: 0,
        }
    }

    fn render(mut self, characters: &[&FIGcharacter]) -> Vec<String> {
        let mut buffer = vec![String::new(); self.header_line.height as usize];
        for character in characters {
            self.cur_char_width = character.width as usize;
            self.max_smush = self.smush_amount(&buffer, character);

            for (row, buffer_row) in buffer.iter_mut().enumerate() {
                self.add_char_row_to_buffer_row(buffer_row, &character.characters[row]);
            }

            self.prev_char_width = self.cur_char_width;
        }

        buffer
            .into_iter()
            .map(|line| line.replace(self.header_line.hardblank, " "))
            .collect()
    }

    fn add_char_row_to_buffer_row(&self, buffer_row: &mut String, char_row: &str) {
        let (mut left, right) = if self.header_line.is_right_to_left() {
            (
                char_row.chars().collect::<Vec<_>>(),
                buffer_row.chars().collect::<Vec<_>>(),
            )
        } else {
            (
                buffer_row.chars().collect::<Vec<_>>(),
                char_row.chars().collect::<Vec<_>>(),
            )
        };

        for i in 0..self.max_smush {
            let idx = left.len() as isize - self.max_smush as isize + i as isize;
            let left_ch = if idx >= 0 {
                left.get(idx as usize).copied().unwrap_or('\0')
            } else {
                '\0'
            };
            let right_ch = right.get(i).copied().unwrap_or('\0');
            if let Some(smushed) = self.smush_chars(left_ch, right_ch) {
                if idx >= 0 {
                    left[idx as usize] = smushed;
                }
            }
        }

        left.extend(right.into_iter().skip(self.max_smush));
        *buffer_row = left.into_iter().collect();
    }

    fn smush_amount(&self, buffer: &[String], character: &FIGcharacter) -> usize {
        let layout = self.header_line.effective_layout();
        if (layout & (SM_SMUSH | SM_KERN)) == 0 {
            return 0;
        }

        let mut max_smush = self.cur_char_width;
        for (row, buffer_row) in buffer
            .iter()
            .enumerate()
            .take(self.header_line.height as usize)
        {
            let (line_left, line_right) = if self.header_line.is_right_to_left() {
                (&character.characters[row], buffer_row)
            } else {
                (buffer_row, &character.characters[row])
            };

            let left_chars: Vec<char> = line_left.chars().collect();
            let right_chars: Vec<char> = line_right.chars().collect();

            let trimmed_left_len = left_chars
                .iter()
                .rposition(|ch| *ch != ' ')
                .map_or(0, |idx| idx + 1);
            let linebd = trimmed_left_len.saturating_sub(1);
            let ch1 = if trimmed_left_len == 0 {
                '\0'
            } else {
                left_chars[linebd]
            };

            let charbd = right_chars
                .iter()
                .position(|ch| *ch != ' ')
                .unwrap_or(right_chars.len());
            let ch2 = if charbd < right_chars.len() {
                right_chars[charbd]
            } else {
                '\0'
            };

            let mut amount = charbd as isize + left_chars.len() as isize - 1 - linebd as isize;
            if ch1 == '\0' || ch1 == ' ' || (ch2 != '\0' && self.smush_chars(ch1, ch2).is_some()) {
                amount += 1;
            }

            max_smush = max_smush.min(amount.max(0) as usize);
        }

        max_smush
    }

    fn smush_chars(&self, left: char, right: char) -> Option<char> {
        if left == ' ' {
            return Some(right);
        }
        if right == ' ' {
            return Some(left);
        }
        if left == '\0' || right == '\0' {
            return None;
        }
        if self.prev_char_width < 2 || self.cur_char_width < 2 {
            return None;
        }

        let layout = self.header_line.effective_layout();
        if (layout & SM_SMUSH) == 0 {
            return None;
        }

        if (layout & 63) == 0 {
            if left == self.header_line.hardblank {
                return Some(right);
            }
            if right == self.header_line.hardblank {
                return Some(left);
            }

            return if self.header_line.is_right_to_left() {
                Some(left)
            } else {
                Some(right)
            };
        }

        if (layout & SM_HARDBLANK) != 0
            && left == self.header_line.hardblank
            && right == self.header_line.hardblank
        {
            return Some(left);
        }
        if left == self.header_line.hardblank || right == self.header_line.hardblank {
            return None;
        }
        if (layout & SM_EQUAL) != 0 && left == right {
            return Some(left);
        }
        if (layout & SM_LOWLINE) != 0 {
            if left == '_' && "|/\\[]{}()<>".contains(right) {
                return Some(right);
            }
            if right == '_' && "|/\\[]{}()<>".contains(left) {
                return Some(left);
            }
        }
        if (layout & SM_HIERARCHY) != 0 {
            for (a, b) in [
                ("|", "/\\[]{}()<>"),
                ("/\\", "[]{}()<>"),
                ("[]", "{}()<>"),
                ("{}", "()<>"),
                ("()", "<>"),
            ] {
                if a.contains(left) && b.contains(right) {
                    return Some(right);
                }
                if a.contains(right) && b.contains(left) {
                    return Some(left);
                }
            }
        }
        if (layout & SM_PAIR) != 0 {
            let pair = [left, right];
            let reversed = [right, left];
            if pair == ['[', ']']
                || pair == ['{', '}']
                || pair == ['(', ')']
                || reversed == ['[', ']']
                || reversed == ['{', '}']
                || reversed == ['(', ')']
            {
                return Some('|');
            }
        }
        if (layout & SM_BIGX) != 0 {
            if left == '/' && right == '\\' {
                return Some('|');
            }
            if left == '\\' && right == '/' {
                return Some('Y');
            }
            if left == '>' && right == '<' {
                return Some('X');
            }
        }

        None
    }
}
