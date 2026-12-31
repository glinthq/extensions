//! Remove terminal control sequences while keeping log whitespace intact.

use crate::Error;
use std::iter::Peekable;
use std::str::Chars;

pub(super) fn strip(input: &str) -> Result<String, Error> {
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(ch) = chars.next() {
        // ESC followed by @ through _ is the seven-bit spelling of a C1 control.
        let control = match ch {
            '\x1b' => chars.next().ok_or(Error::Ansi)?,
            '\u{9b}' => '[',
            '\u{9d}' => ']',
            '\u{90}' | '\u{98}' | '\u{9e}' | '\u{9f}' => 'P',
            '\u{80}'..='\u{9f}' | '\x07' => continue,
            other => {
                output.push(other);
                continue;
            }
        };
        match control {
            '[' => {
                while chars.next_if(|c| ('0'..='?').contains(c)).is_some() {}
                while chars.next_if(|c| (' '..='/').contains(c)).is_some() {}
                if !matches!(chars.next(), Some('@'..='~')) {
                    return Err(Error::Ansi);
                }
            }
            ']' | 'P' | 'X' | '^' | '_' => string_control(&mut chars, control == ']')?,
            ' '..='/' => {
                while chars.next_if(|c| (' '..='/').contains(c)).is_some() {}
                if !matches!(chars.next(), Some('0'..='~')) {
                    return Err(Error::Ansi);
                }
            }
            '0'..='~' => {}
            _ => return Err(Error::Ansi),
        }
    }
    Ok(output)
}

// The label of an OSC 8 link comes after the string terminator, outside the control.
fn string_control(chars: &mut Peekable<Chars<'_>>, osc: bool) -> Result<(), Error> {
    while let Some(ch) = chars.next() {
        match ch {
            '\u{9c}' => return Ok(()),
            '\x1b' if chars.next_if_eq(&'\\').is_some() => return Ok(()),
            '\x07' if osc => return Ok(()),
            '\r' | '\n' | '\x1b' => return Err(Error::Ansi),
            _ => {}
        }
    }
    Err(Error::Ansi)
}
