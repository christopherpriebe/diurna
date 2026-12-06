//! The line from standard input (D111): `add -`, `task add -`,
//! `edit ID [DATE] -` and `task edit ID -`.
//!
//! Standard input is read only when a lone `-` stands for the line, so a
//! terminal that is attached and silent never makes a command wait. One line
//! only: a script that wants several runs the command once per line, each
//! with its own undo step, or reads them all with `--lines -` ([`lines`], D121),
//! which are one undo step.

use std::io::Read;

use diurna_api::Clock;

use crate::args::Command;
use crate::commands::{self, date_of};
use crate::error::CliError;
use crate::ids;

/// The most standard input read: far more than any line, so a file piped by
/// mistake is refused instead of read to its end.
const MAX_BYTES: u64 = 1 << 20;

/// The most non-blank lines `--lines` takes, so a file piped by mistake is
/// refused as soon as it passes the count.
const MAX_LINES: usize = 1000;

/// How much is asked of the reader at once. A pipe gives what has arrived, so
/// a second line is seen as soon as it is written.
const CHUNK: usize = 16 * 1024;

/// The refusal of a lone `-` when standard input is a terminal: a read would
/// wait for typing that the command's user does not expect to do.
const TERMINAL: &str = "standard input is a terminal: pipe one line to it";

/// The same refusal for `--lines`.
const TERMINAL_LINES: &str = "standard input is a terminal: pipe the lines to it";

/// The one line on `input`: surrounding whitespace (the newline, a `\r`) is
/// trimmed, blank lines around it are ignored, a leading byte order mark
/// (U+FEFF) is dropped, and a lone `\r` ends a line like `\n` does.
///
/// The input is read in pieces and the second non-blank line fails the read
/// when it appears, without waiting for the end of the input, so
/// `tail -f log | diurna add -` stops at once instead of never.
///
/// # Errors
///
/// [`CliError::Usage`] if there is no line, more than one non-blank line, more
/// than a mebibyte, or the text is not UTF-8; [`CliError::Io`] if reading
/// fails.
pub fn line(input: &mut dyn Read) -> Result<String, CliError> {
    let more = || {
        CliError::Usage(
            "standard input has more than one line; give one line (run the command once per line)"
                .to_owned(),
        )
    };
    let not_utf8 = || CliError::Usage("standard input is not valid UTF-8".to_owned());
    let mut bytes: Vec<u8> = Vec::new();
    let mut chunk = vec![0_u8; CHUNK];
    // The unfinished line starts at `done`; the bytes from there to `seen` are
    // valid UTF-8 with no line break, already looked at: each read scans only
    // what it added.
    let mut done = 0;
    let mut seen = 0;
    // The unfinished line has something besides whitespace (and the mark).
    let mut nonblank = false;
    // No line has ended yet: a byte order mark may start the unfinished one.
    let mut at_start = true;
    // Nothing but marks has been seen of that line so far.
    let mut mark_open = true;
    let mut found: Option<String> = None;
    loop {
        let read = match input.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(CliError::Io(format!("cannot read standard input: {e}"))),
        };
        let eof = read == 0;
        bytes.extend_from_slice(&chunk[..read]);
        if bytes.len() as u64 > MAX_BYTES {
            return Err(CliError::Usage(
                "standard input is too long for one line".to_owned(),
            ));
        }
        let fresh = &bytes[seen..];
        let text = match std::str::from_utf8(fresh) {
            Ok(text) => text,
            // A character cut by the end of this read: look at the rest later.
            Err(e) if e.error_len().is_none() && !eof => {
                std::str::from_utf8(&fresh[..e.valid_up_to()]).map_err(|_| not_utf8())?
            }
            Err(_) => return Err(not_utf8()),
        };
        let mut pos = seen;
        let mut pieces = text.split(['\n', '\r']).peekable();
        while let Some(piece) = pieces.next() {
            let finished = pieces.peek().is_some();
            let end = pos + piece.len();
            if finished || eof {
                let whole = std::str::from_utf8(&bytes[done..end]).map_err(|_| not_utf8())?;
                let whole = if at_start {
                    whole.trim_start_matches('\u{feff}')
                } else {
                    whole
                };
                let trimmed = whole.trim();
                if !trimmed.is_empty() {
                    if found.is_some() {
                        return Err(more());
                    }
                    found = Some(trimmed.to_owned());
                }
                // The separator is one ASCII byte.
                pos = end + 1;
                done = pos;
                nonblank = false;
                at_start = false;
                mark_open = false;
            } else {
                // An unfinished line is looked at again with its rest; only
                // a second line's start matters now.
                let rest = if at_start && mark_open {
                    piece.trim_start_matches('\u{feff}')
                } else {
                    piece
                };
                if !rest.is_empty() {
                    mark_open = false;
                }
                nonblank |= !rest.trim().is_empty();
                if nonblank && found.is_some() {
                    return Err(more());
                }
                pos = end;
            }
        }
        seen = pos.max(done);
        if eof {
            return found.ok_or_else(|| {
                CliError::Usage("standard input is empty: pipe one line to it".to_owned())
            });
        }
    }
}

/// One non-blank line of standard input read with `--lines`, with the number it
/// has in the input, so that an error can name it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbered {
    /// The line's place in the input, counting from 1 and counting blank lines
    /// (`\r\n` is one break).
    pub number: usize,
    /// The line, trimmed.
    pub text: String,
}

/// Every non-blank line on `input` (`--lines -`, D121), trimmed and numbered by
/// its physical line. Blank lines are skipped but counted, a leading byte order
/// mark (U+FEFF) is dropped, and `\n`, `\r\n` and a lone `\r` each end a line.
///
/// The input is read in pieces and a 1001st non-blank line fails the read when
/// it ends, without waiting for the end of the input, so an endless pipe
/// stops at once.
///
/// # Errors
///
/// [`CliError::Usage`] if there is no line, more than 1000 non-blank lines,
/// more than a mebibyte, or the text is not UTF-8; [`CliError::Io`] if
/// reading fails.
pub fn lines(input: &mut dyn Read) -> Result<Vec<Numbered>, CliError> {
    let mut found: Vec<Numbered> = Vec::new();
    let mut chunk = vec![0_u8; CHUNK];
    let mut current: Vec<u8> = Vec::new();
    let mut number = 1_usize;
    let mut total = 0_u64;
    // The last byte ended a line with `\r`, so a `\n` right after is the same break.
    let mut after_cr = false;
    // Ends the line in `current`: skips a blank one, refuses the 1001st.
    let mut finish = |current: &mut Vec<u8>, number: &mut usize| -> Result<(), CliError> {
        let text = std::str::from_utf8(current).map_err(|_| {
            CliError::Usage(format!(
                "line {}: standard input is not valid UTF-8",
                *number
            ))
        })?;
        let text = if *number == 1 {
            text.strip_prefix('\u{feff}').unwrap_or(text)
        } else {
            text
        };
        let text = text.trim();
        if !text.is_empty() {
            if found.len() == MAX_LINES {
                return Err(CliError::Usage(format!(
                    "standard input has more than {MAX_LINES} lines; split the input"
                )));
            }
            found.push(Numbered {
                number: *number,
                text: text.to_owned(),
            });
        }
        current.clear();
        *number += 1;
        Ok(())
    };
    loop {
        let read = match input.read(&mut chunk) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(CliError::Io(format!("cannot read standard input: {e}"))),
        };
        if read == 0 {
            finish(&mut current, &mut number)?;
            break;
        }
        total += read as u64;
        if total > MAX_BYTES {
            return Err(CliError::Usage(
                "standard input is too long (more than 1 MiB); split the input".to_owned(),
            ));
        }
        for &byte in &chunk[..read] {
            match byte {
                b'\n' if after_cr => after_cr = false,
                b'\n' | b'\r' => {
                    finish(&mut current, &mut number)?;
                    after_cr = byte == b'\r';
                }
                _ => {
                    after_cr = false;
                    current.push(byte);
                }
            }
        }
    }
    if found.is_empty() {
        return Err(CliError::Usage(
            "standard input is empty: pipe lines to it".to_owned(),
        ));
    }
    Ok(found)
}

/// Whether `command` has a lone `-` that stands for the line on standard
/// input: what [`resolve`] would read. `dash_is_text` (a `-` after `--`)
/// says it does not.
///
/// # Errors
///
/// [`CliError::Internal`] if the clock cannot give today (an `edit`'s leading
/// DATE is decided with it).
pub fn reads_stdin(
    command: &Command,
    dash_is_text: bool,
    clock: &dyn Clock,
) -> Result<bool, CliError> {
    if dash_is_text {
        return Ok(false);
    }
    Ok(match command {
        Command::AddLines { .. } | Command::TaskAddLines(_) => true,
        Command::Add { line, .. } => line == "-",
        Command::TaskAdd(text) => text == "-",
        Command::TaskEdit { text, .. } => text == "-",
        Command::Edit { words, .. } => stands_for_line(words, clock)?,
        // The DATE is not optional here, so a lone `-` is a missing DATE (a
        // usage error of its own), not the line.
        Command::EditFollowing { words, .. } => words.len() == 2 && stands_for_line(words, clock)?,
        _ => false,
    })
}

/// Replaces the lone `-` that stands for the line by the line read from
/// `input`, in the commands that take one. `dash_is_text` (a `-` after `--`)
/// leaves it alone, and so does a command with no `-` in place of its line:
/// then `input` is not touched.
///
/// For `edit`, the `-` is the whole line, or the whole line after a leading
/// DATE (`edit ID DATE -`), which the clock's today decides. [`precheck`]
/// comes first.
///
/// # Errors
///
/// As [`line`].
pub fn resolve(
    command: Command,
    dash_is_text: bool,
    clock: &dyn Clock,
    input: &mut dyn Read,
) -> Result<Command, CliError> {
    if !reads_stdin(&command, dash_is_text, clock)? {
        return Ok(command);
    }
    Ok(match command {
        Command::AddLines { dry_run, .. } => Command::AddLines {
            dry_run,
            lines: lines(input)?,
        },
        Command::TaskAddLines(_) => Command::TaskAddLines(lines(input)?),
        Command::Add { dry_run, .. } => Command::Add {
            dry_run,
            line: line(input)?,
        },
        Command::TaskAdd(_) => Command::TaskAdd(line(input)?),
        Command::TaskEdit { id, clear, .. } => Command::TaskEdit {
            id,
            text: line(input)?,
            clear,
        },
        Command::Edit {
            id,
            mut words,
            series,
        } => {
            let read = line(input)?;
            if let Some(last) = words.last_mut() {
                *last = read;
            }
            Command::Edit { id, words, series }
        }
        Command::EditFollowing { id, mut words } => {
            let read = line(input)?;
            if let Some(last) = words.last_mut() {
                *last = read;
            }
            Command::EditFollowing { id, words }
        }
        other => other,
    })
}

/// Checks, before standard input is read, what would make the read pointless
/// or wrong: a lone `-` when standard input is a `terminal`,
/// `edit --series ID DATE -` (a usage mistake that `edit` reports once it has
/// the line, which would wait for the input first), and an id too short to
/// look up (`edit`, `edit --following` and `task edit`). Nothing is read.
///
/// # Errors
///
/// [`CliError::Usage`] in the first two cases, `invalid` in the third.
pub fn precheck(
    command: &Command,
    dash_is_text: bool,
    clock: &dyn Clock,
    terminal: bool,
) -> Result<(), CliError> {
    if !reads_stdin(command, dash_is_text, clock)? {
        return Ok(());
    }
    if let Command::Edit { id, .. }
    | Command::EditFollowing { id, .. }
    | Command::TaskEdit { id, .. } = command
    {
        // An id too short to look up fails here, not after a wait for input.
        ids::normalize(id)?;
    }
    if terminal {
        let several = matches!(command, Command::AddLines { .. } | Command::TaskAddLines(_));
        return Err(CliError::Usage(
            if several { TERMINAL_LINES } else { TERMINAL }.to_owned(),
        ));
    }
    if let Command::Edit {
        series: true,
        words,
        ..
    } = command
    {
        if words.len() == 2 {
            return Err(CliError::Usage(commands::SERIES_WITH_DATE.to_owned()));
        }
    }
    Ok(())
}

/// Whether the words of an `edit` are `-` or `DATE -`.
fn stands_for_line(words: &[String], clock: &dyn Clock) -> Result<bool, CliError> {
    Ok(match words {
        [dash] => dash == "-",
        [date, dash] if dash == "-" => date_of(Some(date), clock.today()?).is_ok(),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use diurna_api::FixedClock;

    fn read(text: &str) -> Result<String, CliError> {
        line(&mut text.as_bytes())
    }

    #[test]
    fn one_line_is_trimmed_of_its_newline_and_surroundings() {
        for text in ["Gym", "Gym\n", "Gym\r\n", "\n  Gym \n\n", "\r\n\r\nGym\r\n"] {
            assert_eq!(read(text).expect("one line"), "Gym", "{text:?}");
        }
    }

    #[test]
    fn nothing_but_blanks_is_a_usage_error() {
        for text in ["", "\n", " \r\n\t\n"] {
            let error = read(text).expect_err(text);
            assert!(matches!(error, CliError::Usage(_)), "{text:?}");
            assert!(error.to_string().contains("empty"), "{error}");
        }
    }

    #[test]
    fn two_lines_are_a_usage_error() {
        let error = read("a\nb\n").expect_err("two lines");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.to_string().contains("more than one line"), "{error}");
    }

    #[test]
    fn text_that_is_not_utf8_or_too_long_is_a_usage_error() {
        let error = line(&mut &[0xff, 0xfe, b'\n'][..]).expect_err("not UTF-8");
        assert!(matches!(error, CliError::Usage(_)));
        let long = vec![b'a'; (MAX_BYTES + 1) as usize];
        let error = line(&mut long.as_slice()).expect_err("too long");
        assert!(error.to_string().contains("too long"), "{error}");
    }

    /// A reader that fails the test if it is read.
    struct Untouched;

    impl Read for Untouched {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            panic!("standard input was read");
        }
    }

    /// 2026-12-03 10:00 UTC.
    fn today() -> FixedClock {
        FixedClock::new(1_796_292_000_000, 0)
    }

    #[test]
    fn only_a_lone_dash_reads_standard_input() {
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        for command in [
            Command::Add {
                dry_run: false,
                line: "Gym -".into(),
            },
            Command::TaskAdd("Buy milk".into()),
            Command::TaskAdd("- milk".into()),
            Command::Edit {
                id: "a1b2".into(),
                words: words(&["Gym", "-"]),
                series: false,
            },
            Command::Edit {
                id: "a1b2".into(),
                words: words(&["-", "Gym"]),
                series: false,
            },
            Command::Edit {
                id: "a1b2".into(),
                words: words(&["fri", "4pm", "-"]),
                series: false,
            },
            Command::Day(None),
            Command::Search("-".into()),
        ] {
            let same = resolve(command.clone(), false, &today(), &mut Untouched).expect("kept");
            assert_eq!(same, command);
        }
        // After `--` a dash is text.
        let dash = Command::TaskAdd("-".into());
        assert_eq!(
            resolve(dash.clone(), true, &today(), &mut Untouched).expect("kept"),
            dash
        );
    }

    #[test]
    fn a_lone_dash_is_replaced_by_the_line() {
        let mut input = "4pm\n".as_bytes();
        let edit = Command::Edit {
            id: "a1b2".into(),
            words: vec!["fri".into(), "-".into()],
            series: true,
        };
        assert_eq!(
            resolve(edit, false, &today(), &mut input).expect("read"),
            Command::Edit {
                id: "a1b2".into(),
                words: vec!["fri".into(), "4pm".into()],
                series: true,
            }
        );
        let add = Command::Add {
            dry_run: true,
            line: "-".into(),
        };
        assert_eq!(
            resolve(add, false, &today(), &mut "Gym\n".as_bytes()).expect("read"),
            Command::Add {
                dry_run: true,
                line: "Gym".into()
            }
        );
    }

    /// A reader that gives one chunk per read and panics when read past the
    /// last: standard input that never ends.
    struct Chunks(Vec<&'static [u8]>);

    impl Read for Chunks {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            assert!(
                !self.0.is_empty(),
                "read after the last chunk: waited for the end of input"
            );
            let chunk = self.0.remove(0);
            buf[..chunk.len()].copy_from_slice(chunk);
            Ok(chunk.len())
        }
    }

    #[test]
    fn a_second_line_fails_without_waiting_for_the_end_of_input() {
        for chunks in [
            vec![&b"a\nb\n"[..]],
            vec![b"a\n", b"b"],
            vec![b"a\n", b" \n", b"\n", b"b"],
            vec![b"a\r", b"b"],
        ] {
            let error = line(&mut Chunks(chunks.clone())).expect_err("two lines");
            assert!(matches!(error, CliError::Usage(_)), "{chunks:?}");
            assert!(error.to_string().contains("more than one line"), "{error}");
        }
    }

    #[test]
    fn a_line_in_pieces_is_put_together_and_ends_at_the_end_of_input() {
        let got = line(&mut Chunks(vec![b"Gy", b"m\n", b"  ", b""])).expect("one line");
        assert_eq!(got, "Gym");
        let got = line(&mut Chunks(vec![b"Gym", b""])).expect("no newline");
        assert_eq!(got, "Gym");
    }

    #[test]
    fn a_character_split_between_reads_is_put_together() {
        // "é" is the two bytes C3 A9.
        let got = line(&mut Chunks(vec![
            &[b'C', b'a', b'f', 0xc3][..],
            &[0xa9, b'\n'][..],
            b"",
        ]))
        .expect("a split character");
        assert_eq!(got, "Caf\u{e9}");
        let error = line(&mut Chunks(vec![&[b'C', 0xc3][..], b""])).expect_err("cut short");
        assert!(matches!(error, CliError::Usage(_)), "{error:?}");
    }

    /// A reader that gives one byte per read.
    struct Bytewise<'a>(&'a [u8]);

    impl Read for Bytewise<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            let Some((first, rest)) = self.0.split_first() else {
                return Ok(0);
            };
            buf[0] = *first;
            self.0 = rest;
            Ok(1)
        }
    }

    #[test]
    fn the_same_line_comes_out_however_the_input_is_cut() {
        for (text, expect) in [
            ("\u{feff} Caf\u{e9} au lait \r\n\n", Ok("Caf\u{e9} au lait")),
            ("\u{feff}\u{feff}Gym", Ok("Gym")),
            ("  \n\u{feff}  \r", Ok("\u{feff}")), // a mark is dropped only at the start
            ("\u{feff}\n\u{feff}\r", Ok("\u{feff}")),
            (" \n\t\r", Err("empty")),
            ("a\n  b", Err("more than one line")),
            ("a\n \u{feff}", Err("more than one line")),
        ] {
            let got = line(&mut Bytewise(text.as_bytes()));
            match (got, expect) {
                (Ok(got), Ok(expect)) => assert_eq!(got, expect, "{text:?}"),
                (Err(got), Err(expect)) => {
                    assert!(got.to_string().contains(expect), "{text:?}: {got}");
                }
                (got, expect) => panic!("{text:?}: {got:?}, wanted {expect:?}"),
            }
            assert_eq!(
                line(&mut text.as_bytes()).ok(),
                line(&mut Bytewise(text.as_bytes())).ok(),
                "{text:?}"
            );
        }
    }

    #[test]
    fn a_leading_byte_order_mark_is_dropped() {
        assert_eq!(read("\u{feff}Gym\n").expect("one line"), "Gym");
        assert_eq!(read("\u{feff}\nGym\n").expect("one line"), "Gym");
        assert_eq!(
            line(&mut Chunks(vec![
                &[0xef][..],
                &[0xbb, 0xbf, b'G'][..],
                b"ym\n",
                b""
            ]))
            .expect("split mark"),
            "Gym"
        );
        let error = read("\u{feff}").expect_err("only a mark");
        assert!(error.to_string().contains("empty"), "{error}");
    }

    #[test]
    fn a_lone_carriage_return_is_a_line_break() {
        assert_eq!(read("Gym\r").expect("one line"), "Gym");
        assert_eq!(read("\r\rGym\r\r").expect("one line"), "Gym");
        let error = read("a\rb").expect_err("two lines");
        assert!(error.to_string().contains("more than one line"), "{error}");
        let error = read("a\r\nb").expect_err("two lines");
        assert!(error.to_string().contains("more than one line"), "{error}");
    }

    #[test]
    fn a_series_edit_with_a_leading_date_is_refused_before_standard_input_is_read() {
        let edit = |series: bool, words: &[&str]| Command::Edit {
            id: "a1b2".into(),
            words: words.iter().map(|w| (*w).to_owned()).collect(),
            series,
        };
        // The reader is not touched: `precheck` has none.
        let error =
            precheck(&edit(true, &["fri", "-"]), false, &today(), false).expect_err("refused");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(error.to_string().contains("--series"), "{error}");
        for fine in [
            edit(true, &["-"]),
            edit(false, &["fri", "-"]),
            edit(true, &["fri", "10am"]),
        ] {
            assert!(precheck(&fine, false, &today(), false).is_ok(), "{fine:?}");
        }
        assert!(precheck(&edit(true, &["fri", "-"]), true, &today(), false).is_ok());
    }

    #[test]
    fn an_id_that_is_too_short_fails_before_standard_input_is_read() {
        let short = |command: Command| {
            // `precheck` takes no reader, so nothing can be read from it; the
            // mistake must come from the check itself, even for a terminal-less
            // pipe that never ends.
            let error = precheck(&command, false, &today(), false).expect_err("too short");
            assert!(error.to_string().contains("at least 4"), "{error}");
        };
        short(Command::Edit {
            id: "ab".into(),
            words: vec!["-".into()],
            series: false,
        });
        short(Command::EditFollowing {
            id: "a-b".into(),
            words: vec!["fri".into(), "-".into()],
        });
        short(Command::TaskEdit {
            id: "ab".into(),
            text: "-".into(),
            clear: crate::args::Clear::default(),
        });
        // A long enough id, or a command that reads nothing, is not checked.
        let fine = Command::Edit {
            id: "a1b2".into(),
            words: vec!["-".into()],
            series: false,
        };
        assert!(precheck(&fine, false, &today(), false).is_ok());
        let literal = Command::Edit {
            id: "ab".into(),
            words: vec!["Gym".into()],
            series: false,
        };
        assert!(precheck(&literal, false, &today(), false).is_ok());
    }

    #[test]
    fn a_terminal_refuses_only_a_lone_dash() {
        let dash = Command::TaskAdd("-".into());
        let error = precheck(&dash, false, &today(), true).expect_err("terminal");
        assert!(matches!(error, CliError::Usage(_)));
        assert!(
            error.to_string().contains("standard input is a terminal"),
            "{error}"
        );
        assert!(precheck(&dash, true, &today(), true).is_ok(), "after --");
        let text = Command::TaskAdd("Buy milk".into());
        assert!(precheck(&text, false, &today(), true).is_ok());
    }

    #[test]
    fn a_series_edit_with_only_a_dash_still_reads_the_line() {
        let edit = Command::Edit {
            id: "a1b2".into(),
            words: vec!["-".into()],
            series: true,
        };
        let resolved = resolve(edit, false, &today(), &mut "mon\n".as_bytes()).expect("read");
        assert_eq!(
            resolved,
            Command::Edit {
                id: "a1b2".into(),
                words: vec!["mon".into()],
                series: true,
            }
        );
    }

    fn numbered(number: usize, text: &str) -> Numbered {
        Numbered {
            number,
            text: text.to_owned(),
        }
    }

    #[test]
    fn lines_numbers_physical_lines_skipping_blanks() {
        let got = lines(&mut "a\n\n  b  \r\n\r\nc\rd\r\r\ne".as_bytes()).expect("lines");
        assert_eq!(
            got,
            [
                numbered(1, "a"),
                numbered(3, "b"),
                numbered(5, "c"),
                numbered(6, "d"),
                numbered(8, "e"),
            ]
        );
        // A byte order mark starts the input, not a later line.
        let got = lines(&mut "\u{feff}a\n\u{feff}b\n".as_bytes()).expect("lines");
        assert_eq!(got, [numbered(1, "a"), numbered(2, "\u{feff}b")]);
        // A `\r\n` cut between two reads is still one break.
        let got = lines(&mut Chunks(vec![b"a\r", b"\nb\r", b"\n", b""])).expect("lines");
        assert_eq!(got, [numbered(1, "a"), numbered(2, "b")]);
        // A character cut between two reads is put together.
        let got = lines(&mut Chunks(vec![
            &[b'C', b'a', b'f', 0xc3][..],
            &[0xa9, b'\n'][..],
            b"",
        ]))
        .expect("lines");
        assert_eq!(got, [numbered(1, "Caf\u{e9}")]);
    }

    #[test]
    fn lines_over_the_cap_fail_at_line_1001_without_waiting() {
        let mut text = String::new();
        for n in 1..=1001 {
            text.push_str(&format!("line {n}\n"));
        }
        // Everything is in one read; a second read would panic: it did not wait.
        let chunk: &'static [u8] = Box::leak(text.into_bytes().into_boxed_slice());
        let error = lines(&mut Chunks(vec![chunk])).expect_err("too many");
        assert!(matches!(error, CliError::Usage(_)), "{error:?}");
        assert!(
            error
                .to_string()
                .contains("more than 1000 lines; split the input"),
            "{error}"
        );
        // Exactly 1000 is fine, blank lines do not count.
        let mut text = String::from("\n\n");
        for n in 1..=1000 {
            text.push_str(&format!("line {n}\n\n"));
        }
        assert_eq!(lines(&mut text.as_bytes()).expect("lines").len(), 1000);
        // The byte cap bounds it too.
        let long = vec![b'a'; (MAX_BYTES + 1) as usize];
        let error = lines(&mut long.as_slice()).expect_err("too long");
        assert!(error.to_string().contains("too long"), "{error}");
    }

    #[test]
    fn lines_empty_is_a_usage_error() {
        for text in ["", "\n", "\u{feff}\r\n \t\n"] {
            let error = lines(&mut text.as_bytes()).expect_err(text);
            assert!(matches!(error, CliError::Usage(_)), "{text:?}");
            assert!(error.to_string().contains("empty"), "{error}");
        }
        let error = lines(&mut &[b'a', b'\n', 0xff, b'\n'][..]).expect_err("not UTF-8");
        assert!(matches!(error, CliError::Usage(_)));
    }

    #[test]
    fn lines_not_utf8_names_the_line_it_is_on() {
        let error = lines(&mut &[b'a', b'\n', b'\n', 0xff, b'\n'][..]).expect_err("not UTF-8");
        assert_eq!(
            error.to_string(),
            "line 3: standard input is not valid UTF-8"
        );
        // At the end of the input, with no line break after it.
        let error = lines(&mut &[b'a', b'\n', 0xff][..]).expect_err("not UTF-8");
        assert_eq!(
            error.to_string(),
            "line 2: standard input is not valid UTF-8"
        );
    }

    #[test]
    fn lines_drop_one_leading_byte_order_mark_only() {
        let got = lines(&mut "\u{feff}\u{feff}a\n".as_bytes()).expect("lines");
        assert_eq!(got, [numbered(1, "\u{feff}a")]);
    }

    #[test]
    fn resolve_fills_add_lines() {
        let add = Command::AddLines {
            dry_run: true,
            lines: Vec::new(),
        };
        assert_eq!(
            resolve(add, false, &today(), &mut "Gym\n\n/todo Pack\n".as_bytes()).expect("read"),
            Command::AddLines {
                dry_run: true,
                lines: vec![numbered(1, "Gym"), numbered(3, "/todo Pack")],
            }
        );
        assert_eq!(
            resolve(
                Command::TaskAddLines(Vec::new()),
                false,
                &today(),
                &mut "Pack\n".as_bytes()
            )
            .expect("read"),
            Command::TaskAddLines(vec![numbered(1, "Pack")])
        );
        // Both read standard input, so a terminal refuses them.
        let add = Command::AddLines {
            dry_run: false,
            lines: Vec::new(),
        };
        let error = precheck(&add, false, &today(), true).expect_err("terminal");
        assert!(error.to_string().contains("terminal"), "{error}");
        assert!(precheck(&add, false, &today(), false).is_ok());
    }

    #[test]
    fn reads_stdin_says_which_commands_would_read_it() {
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let edit = |w: &[&str]| Command::Edit {
            id: "a1b2".into(),
            words: words(w),
            series: false,
        };
        for (command, dash_is_text, reads) in [
            (Command::TaskAdd("-".into()), false, true),
            (Command::TaskAdd("-".into()), true, false),
            (Command::TaskAdd("Buy milk".into()), false, false),
            (
                Command::Add {
                    dry_run: true,
                    line: "-".into(),
                },
                false,
                true,
            ),
            (edit(&["-"]), false, true),
            (edit(&["fri", "-"]), false, true),
            (edit(&["Gym", "-"]), false, false),
            (Command::Day(None), false, false),
        ] {
            assert_eq!(
                reads_stdin(&command, dash_is_text, &today()).expect("decided"),
                reads,
                "{command:?}"
            );
        }
    }
}
