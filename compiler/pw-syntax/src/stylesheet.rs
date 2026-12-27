//! **A `<style>`'s text, read as CSS** (ADR-0464).
//!
//! HTML reads a `<style>`'s text as it is written, up to the first `</style`,
//! and hands it to CSS. No value of a program goes in it (ADR-0094), so its
//! braces are CSS's, and this says what each pair of them is. It reads only
//! what that needs: CSS Syntax's comments, strings, addresses, brackets and
//! names, and where a declaration, a rule and an at-rule begin. It knows no
//! property and checks none.

use std::ops::Range;

/// Is `tag` a `<style>` element, as a template writes one? HTML reads a tag
/// in any case; one that begins with a capital is a view (ADR-0072).
pub fn is_style(tag: &str) -> bool {
    tag.starts_with('s') && tag.eq_ignore_ascii_case("style")
}

/// Does `html` begin with a `<style>`'s opening tag? `<style-guide>` is an
/// element of its own.
pub fn opens(html: &str) -> bool {
    html.get(1..6)
        .is_some_and(|name| name.eq_ignore_ascii_case("style"))
        && html.starts_with('<')
        && html[6..].starts_with(|c: char| c.is_ascii_whitespace() || matches!(c, '>' | '/'))
}

/// **Where a `<style>`'s text ends**: at the first `</style`, in any case,
/// whatever CSS it stands in. HTML asks that a space, `/` or `>` follow it;
/// a text that held `</styles` would be one the host's policy hashes only up
/// to there, so it ends here too.
pub fn end(text: &str) -> Option<usize> {
    text.as_bytes()
        .windows("</style".len())
        .position(|w| w.eq_ignore_ascii_case(b"</style"))
}

/// What a stylesheet's text holds, each place a range of its bytes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sheet {
    /// **Braces that are no CSS**, in order: a pair that nothing stands
    /// before (a rule has a selector, and no property's value begins with
    /// one), or that holds something and neither a declaration, a rule nor an
    /// at-rule. A browser drops them. They are what `{css}` and
    /// `{theme.color}` are, written by someone who meant a value.
    pub holes: Vec<Range<usize>>,
    /// `{name}`, `{a.b}` or `{f(name)}` in a string, where any text is CSS:
    /// whether it was meant as a value depends on what the program names
    /// ([`names_read`]). One whose `{` is escaped, `\\{`, is text.
    pub quoted: Vec<Range<usize>>,
    /// What a browser fetches for it: each `url(..)`, `@import` and
    /// `image-set(..)`, its text with CSS's escapes read.
    pub addresses: Vec<(Range<usize>, String)>,
    /// What the text ends inside of, and where that began.
    pub open: Option<(Open, usize)>,
    /// The first `}` that closes nothing.
    pub stray: Option<usize>,
    /// The first closing tag, `</x`, outside strings, comments and
    /// addresses, where no CSS has one: markup the text ran into.
    pub tag: Option<usize>,
    /// The first tag there, opening or closing. An opening one may be CSS in
    /// brackets, an at-rule or a custom property, and is not told there:
    /// `@function --half(--x <length>) returns <length>`.
    pub markup: Option<usize>,
    /// The first `<style>` there: the one this is the text of has no end.
    pub another: Option<usize>,
}

/// What a stylesheet's text can end inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Open {
    Comment,
    String,
    /// `url(` with no quotes, which runs to its `)`.
    Address,
    Block,
}

/// What stands so far where a declaration, a rule or an at-rule may.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Item {
    /// Nothing.
    Start,
    /// A `*`, which old stylesheets wrote before a property for one browser.
    Star,
    /// One name: a property's if a `:` follows, a selector's if not.
    Name { custom: bool },
    /// A name and a `:`, and whether anything follows it. A custom property's
    /// value may be braces; no other's is.
    Value { custom: bool, begun: bool },
    /// An at-rule, by its name, and whether anything follows it.
    At { name: String, begun: bool },
    /// Anything else: a selector.
    Other,
}

/// What an unclosed bracket opened.
struct Frame {
    /// A `(`'s function, or none for `(` and `[`; `None` for braces and for
    /// the stylesheet itself.
    function: Option<String>,
    open: usize,
    /// Braces where no CSS has any.
    misplaced: bool,
    /// It holds something besides spaces, comments and `;`.
    held: bool,
    /// It holds a declaration, a rule or an at-rule.
    says: bool,
    item: Item,
}

impl Frame {
    fn braces(open: usize, misplaced: bool) -> Frame {
        Frame {
            function: None,
            open,
            misplaced,
            held: false,
            says: false,
            item: Item::Start,
        }
    }

    /// Something stands here that begins no declaration.
    fn token(&mut self) {
        match &mut self.item {
            Item::Value { begun, .. } | Item::At { begun, .. } => *begun = true,
            item => *item = Item::Other,
        }
    }
}

/// Reads a `<style>`'s text.
pub fn read(css: &str) -> Sheet {
    let b = css.as_bytes();
    let mut sheet = Sheet::default();
    // The stylesheet itself, then each bracket open around what is read.
    let mut frames = vec![Frame::braces(0, false)];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"/*") {
            let Some(end) = css[i + 2..].find("*/") else {
                sheet.open = Some((Open::Comment, i));
                return sheet;
            };
            i += 2 + end + 2;
            continue;
        }
        if c == b';' {
            if let Some(f) = frames.last_mut().filter(|f| f.function.is_none()) {
                f.item = Item::Start;
            }
            i += 1;
            continue;
        }
        if c == b'}' {
            // A `(` left open inside the braces ends with them.
            while frames.last().is_some_and(|f| f.function.is_some()) {
                frames.pop();
            }
            if frames.len() == 1 {
                sheet.stray.get_or_insert(i);
                i += 1;
                continue;
            }
            let f = frames.pop().expect("the braces it closes");
            let hole = f.misplaced || (f.held && !f.says);
            if hole {
                // What it holds is part of it.
                sheet.holes.retain(|h| h.start < f.open);
                sheet.holes.push(f.open..i + 1);
            }
            if let Some(around) = frames.last_mut().filter(|f| f.function.is_none()) {
                match around.item {
                    Item::Value { custom: true, .. } => {}
                    // What it was written for goes on after it, `.a-{id} {`.
                    _ if hole => around.item = Item::Other,
                    _ => around.item = Item::Start,
                }
            }
            i += 1;
            continue;
        }

        // Anything else is something its braces hold.
        let braces = frames
            .iter_mut()
            .rev()
            .find(|f| f.function.is_none())
            .expect("the stylesheet itself");
        braces.held = true;
        // `@namespace` names a vocabulary, and fetches nothing.
        let fetches = !matches!(&braces.item, Item::At { name, .. } if name == "namespace");
        let top = frames.last_mut().expect("the stylesheet itself");
        match c {
            b'"' | b'\'' => {
                let (end, closed) = string_end(b, i);
                if !closed {
                    sheet.open = Some((Open::String, i));
                    return sheet;
                }
                let text = i + 1..end;
                sheet.quoted.extend(values_in_braces(css, text.clone()));
                let fetched = match &top.function {
                    Some(f) => matches!(
                        f.as_str(),
                        "url" | "src" | "image" | "image-set" | "-webkit-image-set"
                    ),
                    None => {
                        matches!(&top.item, Item::At { name, begun: false } if name == "import")
                    }
                };
                if fetched && fetches {
                    sheet
                        .addresses
                        .push((text.clone(), unescaped(&css[text.clone()])));
                }
                top.token();
                // Its closing quote, unless the line ended it.
                i = end + usize::from(b.get(end) == Some(&c));
            }
            b'{' => {
                let misplaced = top.function.is_none()
                    && matches!(
                        top.item,
                        Item::Start
                            | Item::Value {
                                custom: false,
                                begun: false
                            }
                    );
                if top.function.is_none() {
                    top.says = true;
                    if let Item::Value { begun, .. } = &mut top.item {
                        *begun = true;
                    }
                }
                frames.push(Frame::braces(i, misplaced));
                i += 1;
            }
            b'(' | b'[' => {
                top.token();
                frames.push(parenthesis(i, String::new()));
                i += 1;
            }
            b')' | b']' => {
                if top.function.is_some() {
                    frames.pop();
                } else {
                    top.token();
                }
                i += 1;
            }
            b':' => {
                match top.item {
                    Item::Name { custom } if top.function.is_none() => {
                        top.says = true;
                        top.item = Item::Value {
                            custom,
                            begun: false,
                        };
                    }
                    _ => top.token(),
                }
                i += 1;
            }
            b'*' if top.item == Item::Start => {
                top.item = Item::Star;
                i += 1;
            }
            b'@' if top.function.is_none() && top.item == Item::Start && names(b, i + 1) => {
                let end = name_end(b, i + 1);
                top.says = true;
                top.item = Item::At {
                    name: unescaped(&css[i + 1..end]).to_ascii_lowercase(),
                    begun: false,
                };
                i = end;
            }
            _ if names(b, i) => {
                let end = name_end(b, i);
                if b.get(end) != Some(&b'(') {
                    match top.item {
                        Item::Start | Item::Star => {
                            top.item = Item::Name {
                                custom: css[i..end].starts_with("--"),
                            }
                        }
                        _ => top.token(),
                    }
                    i = end;
                    continue;
                }
                top.token();
                let function = unescaped(&css[i..end]).to_ascii_lowercase();
                let from = end + 1;
                let first = b[from..].iter().find(|c| !c.is_ascii_whitespace());
                if function != "url" || matches!(first, Some(b'"' | b'\'')) {
                    frames.push(parenthesis(end, function));
                    i = from;
                    continue;
                }
                // An address with no quotes runs to its `)`, and begins no
                // string, comment or block.
                let data = is_data(&css[from..]);
                let mut to = from;
                while to < b.len() && b[to] != b')' {
                    to = match b[to] {
                        b'\\' => to + 2,
                        // A value's own `)`, `url(/x/{f(id)}.png)`, ends no
                        // address: it is refused whole, and said once.
                        b'{' if !data => braces_in(css, to..line_end(b, to))
                            .0
                            .first()
                            .filter(|r| balanced(&css[(*r).clone()]))
                            .map_or(to + 1, |r| r.end),
                        _ => to + 1,
                    };
                }
                if to >= b.len() {
                    sheet.open = Some((Open::Address, i));
                    return sheet;
                }
                let address = unescaped(css[from..to].trim());
                if !data {
                    sheet.holes.extend(braces_in(css, from..to).0);
                }
                if fetches {
                    sheet.addresses.push((from..to, address));
                }
                i = to + 1;
            }
            _ => {
                if c == b'<' {
                    let closing = b.get(i + 1) == Some(&b'/');
                    let name = b.get(i + 1 + usize::from(closing));
                    let allowed = top.function.is_some()
                        || matches!(top.item, Item::At { .. } | Item::Value { custom: true, .. });
                    if name.is_some_and(u8::is_ascii_alphabetic) && (closing || !allowed) {
                        sheet.markup.get_or_insert(i);
                        if closing {
                            sheet.tag.get_or_insert(i);
                        } else if opens(&css[i..]) {
                            sheet.another.get_or_insert(i);
                        }
                    }
                }
                top.token();
                i += 1;
            }
        }
    }
    sheet.open = frames[1..]
        .iter()
        .rev()
        .find(|f| f.function.is_none())
        .map(|f| (Open::Block, f.open));
    sheet
}

fn parenthesis(open: usize, function: String) -> Frame {
    Frame {
        function: Some(function),
        ..Frame::braces(open, false)
    }
}

/// Does a name begin at `i`?
fn names(b: &[u8], i: usize) -> bool {
    match b.get(i) {
        Some(b'\\') => !matches!(b.get(i + 1), None | Some(b'\n' | b'\r' | b'\x0c')),
        Some(c) => c.is_ascii_alphabetic() || matches!(c, b'_' | b'-') || !c.is_ascii(),
        None => false,
    }
}

/// The end of the name at `i`.
fn name_end(b: &[u8], i: usize) -> usize {
    let mut to = i;
    while to < b.len() {
        if b[to] == b'\\' && names(b, to) {
            to = escape_end(b, to);
        } else if b[to].is_ascii_alphanumeric() || matches!(b[to], b'_' | b'-') || !b[to].is_ascii()
        {
            to += 1;
        } else {
            break;
        }
    }
    to
}

/// The end of the escape whose `\` is at `i`: up to six hexadecimal digits
/// and a space, or one character.
fn escape_end(b: &[u8], i: usize) -> usize {
    let digits = b[i + 1..]
        .iter()
        .take(6)
        .take_while(|c| c.is_ascii_hexdigit())
        .count();
    if digits == 0 {
        // A wide character's other bytes are read as its name's.
        return (i + 2).min(b.len());
    }
    let to = i + 1 + digits;
    if b[to..].starts_with(b"\r\n") {
        return to + 2;
    }
    to + usize::from(b.get(to).is_some_and(u8::is_ascii_whitespace))
}

/// The end of the text of the string whose quote is at `i`, and whether
/// anything ends it: its quote, or the line, which CSS lets no string cross.
fn string_end(b: &[u8], i: usize) -> (usize, bool) {
    let mut to = i + 1;
    while to < b.len() {
        match b[to] {
            c if c == b[i] => return (to, true),
            b'\n' | b'\r' | b'\x0c' => return (to, true),
            b'\\' if b[to + 1..].starts_with(b"\r\n") => to += 3,
            b'\\' => to += 2,
            _ => to += 1,
        }
    }
    (b.len(), false)
}

/// `text` with CSS's escapes read, as a browser reads a name or an address.
fn unescaped(text: &str) -> String {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut rest = 0;
    while let Some(at) = text[rest..].find('\\').map(|at| rest + at) {
        out.push_str(&text[rest..at]);
        if b.get(at + 1).is_some_and(u8::is_ascii_hexdigit) {
            let end = escape_end(b, at);
            let c = u32::from_str_radix(text[at + 1..end].trim_end(), 16)
                .ok()
                .filter(|c| *c != 0)
                .and_then(char::from_u32);
            out.push(c.unwrap_or(char::REPLACEMENT_CHARACTER));
            rest = end;
        } else {
            // The character itself, and nothing for a line's end.
            rest = at + 1;
            if let Some(c) = text[rest..].chars().next() {
                if !matches!(c, '\n' | '\r' | '\x0c') {
                    out.push(c);
                }
                rest += c.len_utf8();
            }
        }
    }
    out.push_str(&text[rest..]);
    out
}

/// The end of the line at `i`.
fn line_end(b: &[u8], i: usize) -> usize {
    let ends = |c: &u8| matches!(c, b'\n' | b'\r' | b'\x0c');
    b[i..].iter().position(ends).map_or(b.len(), |n| i + n)
}

/// Is `address` a `data:` one, which holds a file's own text?
fn is_data(address: &str) -> bool {
    address
        .trim_start()
        .get(.."data:".len())
        .is_some_and(|scheme| scheme.eq_ignore_ascii_case("data:"))
}

/// Each `{..}` in `range`, but for one whose `{` is escaped; and the `{` that
/// no `}` there closes.
fn braces_in(css: &str, range: Range<usize>) -> (Vec<Range<usize>>, Option<usize>) {
    let mut out = Vec::new();
    let mut at = range.start;
    while let Some(open) = css[at..range.end].find(['{', '\\']).map(|n| at + n) {
        if css.as_bytes()[open] == b'\\' {
            let escaped = css[open + 1..range.end].chars().next();
            at = open + 1 + escaped.map_or(0, char::len_utf8);
            continue;
        }
        let Some(close) = css[open..range.end].find('}').map(|n| open + n) else {
            return (out, Some(open));
        };
        out.push(open..close + 1);
        at = close + 1;
    }
    (out, None)
}

/// Does `text` close no `(` but its own?
fn balanced(text: &str) -> bool {
    let mut open = 0usize;
    text.bytes().all(|c| match c {
        b'(' => {
            open += 1;
            true
        }
        b')' => open.checked_sub(1).map(|n| open = n).is_some(),
        _ => true,
    })
}

/// Each `{..}` in the string `range` that reads a name, and what follows a `{`
/// that nothing there closes: `"{f(id, "a")}"` is two strings to CSS. In a
/// `data:` address braces are most often its own text's, a drawing's
/// `{fill:red}`, so there only `{name}` and `{a.b}` are.
fn values_in_braces(css: &str, range: Range<usize>) -> Vec<Range<usize>> {
    let path = |held: &str| {
        let mut parts = held.trim().split('.');
        parts.all(|p| names_read(p).next() == Some(p))
    };
    let data = is_data(&css[range.clone()]);
    let end = range.end;
    let (mut found, unclosed) = braces_in(css, range);
    // The quote that ends the string stands where its `}` would.
    found.extend(unclosed.filter(|_| !data).map(|open| open..end + 1));
    found.retain(|r| {
        let held = &css[r.start + 1..r.end - 1];
        match data {
            true => path(held),
            false => names_read(held).next().is_some(),
        }
    });
    found
}

/// **The names `held` would read, were it the program's**: `id` and `f` of
/// `f(id.length)`. One after a `.` is a field's, and one before a `:` is
/// what a text of its own names, `{"size": 1}`.
pub fn names_read(held: &str) -> impl Iterator<Item = &str> {
    let part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut rest = held;
    std::iter::from_fn(move || {
        while let Some(at) = rest.find(part) {
            let after_dot = rest[..at].ends_with('.');
            let from = &rest[at..];
            let (word, then) = from.split_at(from.find(|c| !part(c)).unwrap_or(from.len()));
            // What stands before the next is kept, for its dot.
            rest = then;
            let begins = !word.starts_with(|c: char| c.is_ascii_digit());
            let after = then.trim_start_matches([' ', '"', '\'', '\\']);
            if begins && !after_dot && !after.starts_with(':') {
                return Some(word);
            }
        }
        None
    })
}
