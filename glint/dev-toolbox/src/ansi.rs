//! Remove terminal control sequences while keeping everything else in a log.

/// `input` without its terminal controls. Logs are cut in the middle of a sequence and hold
/// text in broken encodings, so what is not a control for certain stays in the text.
pub(super) fn strip(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(at) = rest.find(['\x1b', '\u{9b}', '\x07']) {
        output.push_str(&rest[..at]);
        rest = &rest[at..];
        let len = control(rest).unwrap_or_else(|| {
            let len = rest.chars().next().map_or(0, char::len_utf8);
            output.push_str(&rest[..len]);
            len
        });
        rest = &rest[len..];
    }
    output + rest
}

/// The length of the control `text` starts with.
fn control(text: &str) -> Option<usize> {
    if let Some(rest) = text.strip_prefix('\u{9b}') {
        // The eight-bit spelling of ESC [ is also half of a letter or a quote in a text that
        // was read in a wrong encoding, so a parameter or the color reset has to follow it.
        let certain = rest.starts_with(|c| matches!(c, '0'..='?' | 'm'));
        return certain.then(|| sequence(text, rest)).flatten();
    }
    let Some(rest) = text.strip_prefix('\x1b') else {
        return Some(1); // The bell.
    };
    match rest.chars().next() {
        Some('[') => sequence(text, &rest[1..]),
        Some(kind @ (']' | 'P' | 'X' | '^' | '_')) => string(text, &rest[1..], kind == ']'),
        Some(' '..='/') => end(
            text,
            rest.trim_start_matches(|c| matches!(c, ' '..='/')),
            '0',
        ),
        _ => end(text, rest, '0'),
    }
}

/// Parameters, intermediate characters and the final one.
fn sequence(text: &str, rest: &str) -> Option<usize> {
    let rest = rest.trim_start_matches(|c| matches!(c, '0'..='?'));
    end(
        text,
        rest.trim_start_matches(|c| matches!(c, ' '..='/')),
        '@',
    )
}

/// The length up to the final character, which is `first` or a later one. A sequence that the
/// end of its line or another control cuts short goes too: no text can be a part of it.
fn end(text: &str, rest: &str, first: char) -> Option<usize> {
    let before = text.len() - rest.len();
    match rest.chars().next() {
        Some(c) if (first..='~').contains(&c) => Some(before + 1),
        Some(c) if !c.is_control() => None,
        _ => Some(before),
    }
}

/// A string for the terminal, such as a title or the address of a link. The label of a link
/// comes after it. One without its terminator stays: where the log goes on is not known.
fn string(text: &str, rest: &str, bell: bool) -> Option<usize> {
    let before = text.len() - rest.len();
    let at = rest.find(['\u{9c}', '\x1b', '\x07', '\n', '\r'])?;
    let len = match rest.as_bytes()[at] {
        b'\x07' if bell => 1,
        b'\x1b' if rest[at + 1..].starts_with('\\') => 2,
        b'\n' | b'\r' | b'\x07' | b'\x1b' => return None,
        _ => '\u{9c}'.len_utf8(),
    };
    Some(before + at + len)
}
