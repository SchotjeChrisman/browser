//! Test tool: prints what the address bar makes of each line of standard input.
//!
//! One line per input line: `empty`, `url <URL>` or `search <URL>`. With `--short-form` each
//! line is read as a URL instead and gives `short <text>` or `not a url`. A line that is not
//! UTF-8 is read with U+FFFD in place of the bad bytes, since typed text is always UTF-8.

use std::env;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use browser_core::address::{self, Destination, SearchTemplate};
use url::Url;

const USAGE: &str = "usage: address_probe [--escaped] [--template <template>] [--short-form]";
const LARGEST_ESCAPED_BYTE: u32 = 0x7f;

struct Options {
    is_escaped: bool,
    is_short_form: bool,
    search_template: SearchTemplate,
}

fn main() -> ExitCode {
    let mut output = io::stdout().lock();
    let Err(message) = run(&mut output) else {
        return ExitCode::SUCCESS;
    };
    // If the write fails too, the reader is gone and there is no one left to tell.
    let _ = writeln!(output, "{message}");
    ExitCode::FAILURE
}

fn run(output: &mut impl Write) -> Result<(), String> {
    let options = options(env::args().skip(1))?;
    for line in io::stdin().lock().split(b'\n') {
        let line = line.map_err(|error| format!("standard input could not be read: {error}"))?;
        let line = String::from_utf8_lossy(&line);
        let text = if options.is_escaped {
            unescaped(&line)?
        } else {
            line.into_owned()
        };
        writeln!(output, "{}", answer(&text, &options))
            .map_err(|error| format!("standard output could not be written: {error}"))?;
    }
    Ok(())
}

fn options(mut arguments: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut options = Options {
        is_escaped: false,
        is_short_form: false,
        search_template: SearchTemplate::default(),
    };
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--escaped" => options.is_escaped = true,
            "--short-form" => options.is_short_form = true,
            "--template" => {
                let template = arguments
                    .next()
                    .ok_or_else(|| format!("--template needs a template\n{USAGE}"))?;
                options.search_template = SearchTemplate::parse(&template)
                    .map_err(|error| format!("template rejected: {error}"))?;
            }
            unknown => return Err(format!("unknown argument {unknown:?}\n{USAGE}")),
        }
    }
    Ok(options)
}

fn answer(text: &str, options: &Options) -> String {
    if options.is_short_form {
        return match Url::parse(text) {
            Ok(url) => format!("short {}", address::short_form(&url)),
            Err(_) => "not a url".to_owned(),
        };
    }
    match address::resolve(text, &options.search_template) {
        Destination::Empty => "empty".to_owned(),
        Destination::Url(url) => format!("url {url}"),
        Destination::Search(url) => format!("search {url}"),
    }
}

/// Reads `\t`, `\n`, `\r`, `\\`, `\xHH` (one byte below 0x80) and `\u{HEX}` (a code point).
fn unescaped(line: &str) -> Result<String, String> {
    let mut text = String::new();
    let mut rest = line;
    while let Some((plain, escape)) = rest.split_once('\\') {
        text.push_str(plain);
        let (character, after) =
            escaped_character(escape).ok_or_else(|| format!("bad escape in {line:?}"))?;
        text.push(character);
        rest = after;
    }
    text.push_str(rest);
    Ok(text)
}

/// The character an escape stands for, given what follows its backslash, and what follows it.
fn escaped_character(escape: &str) -> Option<(char, &str)> {
    let kind = escape.chars().next()?;
    let after_kind = &escape[kind.len_utf8()..];
    match kind {
        't' => Some(('\t', after_kind)),
        'n' => Some(('\n', after_kind)),
        'r' => Some(('\r', after_kind)),
        '\\' => Some(('\\', after_kind)),
        'x' => {
            let (hex, after) = after_kind.split_at_checked(2)?;
            let character = code_point(hex).filter(|byte| u32::from(*byte) <= LARGEST_ESCAPED_BYTE);
            Some((character?, after))
        }
        'u' => {
            let (hex, after) = after_kind.strip_prefix('{')?.split_once('}')?;
            Some((code_point(hex)?, after))
        }
        _ => None,
    }
}

fn code_point(hex: &str) -> Option<char> {
    // Stricter than `from_str_radix`, which also takes a sign.
    if !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
}
