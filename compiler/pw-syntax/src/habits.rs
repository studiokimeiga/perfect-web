//! **What a JavaScript, React or Svelte habit is written as in Pleris**
//! (ADR-0463).
//!
//! A program that writes `const x = 1`, `fetch(..)` or `onClick={..}` is
//! refused, and rightly. [`HABITS`] holds what its refusal says to write
//! instead, and nothing else of the refusal changes.
//!
//! **A wrong hint is worse than none.** What is a habit in one program is a
//! typo, a noun or a page's text in another, so a row is read only where it is
//! written as JavaScript writes it, and what is in doubt keeps its own help.
//!
//! A help completes "To fix it, ..", as pleris.dev's playground prints it:
//! one sentence, begun in lower case, with no full stop. Each is proved by
//! `pw-core/tests/habits.rs`, which compiles what it says to write.

use std::collections::BTreeSet;

use crate::grammar::SyntaxError;
use crate::kind::{SyntaxKind as K, SyntaxNode};
use crate::lexer::{Kind, Token, lex};

/// Where a habit is written, which decides what its spelling is read against.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// A word where a declaration or a statement begins.
    Word,
    /// Punctuation, or a shape several tokens make.
    Shape,
    /// A name nothing in the program declares.
    Name,
    /// A type nothing in the program declares.
    Type,
    /// A member its type does not have, as `List.includes`.
    Member,
    /// An event, in lower case and without its `on`.
    Event,
    /// What the checks after names refuse, by what it is.
    Value,
    /// What another framework writes in a tag: a mark that begins no
    /// attribute's name, or a name HTML does not have (ADR-0471). One that ends
    /// in `:` is what such a name begins with.
    Tag,
}

use Place::{Name, Shape, Word};

/// A row is where the habit is written, its spellings, and what to write
/// instead. In a macro's braces, rustfmt leaves each row as it is.
macro_rules! habits {
    ($($place:ident $($spelling:literal)|+ => $help:literal;)+) => {
        &[$((Place::$place, &[$($spelling),+], $help)),+]
    };
}

pub const HABITS: &[(Place, &[&str], &str)] = habits! {
    Word "const" =>
        "write `let x = 1`, or `signal x: Int = 1` in the page for what the page shows";
    Word "var" =>
        "write `let mut x = 1`, or `signal x: Int = 1` in the page for what the page shows";
    Word "function" =>
        "write `fn add(a: Int, b: Int) -> Int { a + b }`; what a press does goes on the button, \
         as `on:press={() => count = count + 1}`";
    Word "function App" =>
        "write `view App() { .. }`, with its markup in the braces and no `return`";
    Word "class" =>
        "write `type Dog = Dog { name: String }` for what it holds, and a `fn` for each thing it \
         does";
    Word "interface" | "type {" =>
        "write `type Dog = Dog { name: String }`, with the name again after the `=`";
    Word "enum" => "write `type Color = Red | Blue`";
    Word "export" =>
        "leave out `export`: another module can import any declaration that is not `private`";
    Word "import" =>
        "leave out React's import, and any other npm package's, since Pleris uses none; a module \
         of the program is imported by its name, as `import context.{ current_user }`";
    Word "await" =>
        "leave out `await`, and `match` what the command answers: `Ok(_) => ..`, `Err(_) => ..`";
    Word "try" =>
        "return a `Result` from what can fail, and `match` it: `Ok(n) => ..`, `Err(why) => ..`";
    Word "throw" =>
        "return `Err(\"too small\")`, from a function whose result is a `Result<Int, String>`";
    Word "new" => "write the value by its type's name, as `Dog { name: \"Rex\" }`";
    Word "switch" => "write `match size { 1 => \"small\", _ => \"large\" }`";
    Word "for (" =>
        "write `for name in names { .. }`, or, to count, `for i in List.range(0, 3) { .. }` with \
         `import List`";

    Shape "===" => "write `==`, or `!=` for not equal: the two sides are always of one type";
    Shape "++" => "write `count = count + 1`";
    Shape "--" => "write `count = count - 1`";
    Shape "`" => "write `\"Hello {name}\"`, in double quotes and with no `$`";
    Shape "'" => "write text in double quotes, as `\"Hello\"`";
    Shape "? :" =>
        "write `if open { 1 } else { 2 }` for a value, and `{#if open} .. {:else} .. {/if}` \
         around markup";
    Shape "&& <" => "write `{#if open} .. {/if}` around the markup";
    Shape "[0]" =>
        "write `List.get(names, 0)` with `import List`, which gives an `Option`, or, for a letter \
         of text, `String.slice(name, 0, 1)` with `import String`";
    Shape "[..." =>
        "write `List.concat(a, b)` with `import List`, where each is a list, as `[\"Ada\"]` is";
    Shape "{..." =>
        "write the record again with each of its fields, as `Dog { name: \"Rex\", age: dog.age }`";
    Shape "/*" => "write `// ..` in code, and `<!-- .. -->` in markup";
    Shape "<" =>
        "put markup in a page: `page Home() {`, then `route \"/\"` and `view { .. }` on lines of \
         their own";

    Name "console.log" | "console.error" => "show the value on the page, as `<p>{count}</p>`";
    Name "alert(" | "window.alert" | "document.getElementById" | "document.querySelector" =>
        "show it in the view from a `signal`, and change the signal in the handler";
    Name "window.location" | "location.href" | "history.back" | "history.pushState" =>
        "link to the page, as `<a href=\"/about\">About</a>`";
    Name "fetch(" | "axios" =>
        "read data with a `query`, as `let notes = query AllNotes()` in the page, and change it \
         with a `command` that a handler calls";
    Name "localStorage.getItem" | "localStorage.setItem" =>
        "declare a `signal` outside the page, and under it `storage device \"theme\"`, `privacy \
         Device` and `conflict last_write_wins`";
    Name "useState" | "useReducer" | "$state" =>
        "write `signal count: Int = 0` in the page, and `count = count + 1` in a handler";
    Name "useEffect" | "useLayoutEffect" | "onMount" | "$effect" =>
        "leave it out: what the view shows follows its signals, and a `query` reads the page's data";
    Name "useMemo" | "$derived" | "@const" =>
        "write the value where it is shown, as `{count + 1}`";
    Name "props." | "$props" =>
        "declare each prop as a parameter, as `view Card(name: String)`, and show it as `{name}`";
    Name "null" | "undefined" =>
        "give the value the type `Option<Int>`, write `None` where there is nothing, and read it \
         with a `match`";
    Name "async" =>
        "leave out `async`: a handler calls a command, and reads its answer with a `match`";
    Name "while" =>
        "count with `for i in List.range(0, 3) { .. }` and `import List`, or let a function call \
         itself: there is no `while`";

    Type "string" => "write `String`";
    Type "number" => "write `Int`, or `Float` for a number with a fraction";
    Type "boolean" => "write `Bool`";
    Type "Array" | "[]" => "write what the list holds in `List<..>`, as `List<String>`";

    Member "List.includes" | "List.some" =>
        "write `List.any(names, (name) => name == \"Ada\")` with `import List`";
    Member "List.push" =>
        "write `names = List.concat(names, [\"Ada\"])` with `import List`: a list is never changed \
         in place";
    Member "List.forEach" => "write `for name in names { .. }`";
    Member "String.toUpperCase" => "write `String.to_upper(name)` with `import String`";
    Member "String.toLowerCase" => "write `String.to_lower(name)` with `import String`";
    Member "String.includes" => "write `String.contains(name, \"a\")` with `import String`";
    Member "String.startsWith" => "write `String.starts_with(name, \"a\")` with `import String`";
    Member "String.endsWith" => "write `String.ends_with(name, \"a\")` with `import String`";
    Member "String.substring" => "write `String.slice(name, 1, 3)` with `import String`";
    Member "Int.toString" | "Bool.toString" | "String.toString" =>
        "write it in a string, as `\"{count}\"`";
    Member "target.value" => "read `e.value`, which is the field's text";
    Member "target.checked" =>
        "keep what the box shows in a signal, and turn it with `on:press={() => open = !open}`";
    Member "events.SubmitEvent.preventDefault" => "write `on:submit|prevent={() => ..}`";

    Event "click" => "write `on:press={() => ..}`: a press is a click, a tap or the Enter key";
    Event "submit" => "write `on:submit|prevent={() => ..}`";
    Event "input" => "write `on:input={(e) => ..}`, and read `e.value`";
    Event "change" =>
        "write `on:input={(e) => name = e.value}` for what is typed, `on:change` for what is \
         chosen, and `on:press={() => open = !open}` for a checkbox";
    Event "keydown" | "keyup" | "keypress" => "write `on:keydown={(e) => ..}`, and read `e.key`";

    Value "\"\" +" => "write one string with the values in braces, as `\"Hello {name}\"`";
    Value "{list}" => "write `{#each names as name (name)} .. {/each}` around the markup of one row";
    Value ".length" =>
        "call it by its name with the value in the brackets, as `List.length(names)` with \
         `import List`, `String.trim(name)` with `import String`, or `shout(name)` where the \
         program declares it";
    Value "return <" =>
        "leave out `return`: a view's body is its markup, and a page's markup goes in \
         `view { .. }`, its `<title>` first";

    Tag "*ngIf" | "v-if" | "x-if" => "write `{#if open} .. {/if}` around the element";
    Tag "v-else" | "v-else-if" =>
        "write one `{#if open} .. {:else if found} .. {:else} .. {/if}` around all of the elements";
    Tag "v-show" | "x-show" => "write `hidden={!open}`";
    Tag "*ngFor" | "v-for" | "x-for" =>
        "write `{#each names as name (name)} .. {/each}` around the element";
    Tag "key" =>
        "leave out `key`, and write what tells one row from another in the block, as \
         `{#each names as name (name)}`";
    Tag "[(ngModel)]" | "v-model" | "x-model" =>
        "write `bind:value={name}`, where `name` is a signal that holds a `String`";
    Tag "v-bind:" | "x-bind:" => "write the attribute's own name, as `title={name}`";
    Tag "v-on:" | "x-on:" => "write the event with `on:`, as `on:press={() => ..}`";
    Tag "className" => "write `class`, as `class=\"big\"`";
    Tag "class:" => "write `class={if open { \"big\" } else { \"\" }}`";
    Tag "htmlFor" => "write `for`, as `for=\"name\"` for the field whose `id` is `name`";
    Tag "defaultValue" => "write `value`, as `value={name}`";
    Tag "defaultChecked" => "write `checked`, as `checked={open}`";
};

/// **What to write instead of `spelling`**, a habit written at `place`.
pub fn of(place: Place, spelling: &str) -> Option<&'static str> {
    let mut rows = HABITS.iter();
    let row = rows.find(|(p, spellings, _)| *p == place && spellings.contains(&spelling));
    row.map(|(_, _, help)| *help)
}

/// **What to write instead of the name `written` begins with**, where nothing
/// declares it. `document`, `history` and `alert` are words a program has uses
/// for too, so a spelling holds what makes the name the browser's: the member
/// that is read, or the `(` of its call.
pub fn name(written: &str) -> Option<&'static str> {
    let begins = |spelling: &&str| {
        let rest = written.strip_prefix(*spelling);
        let whole = |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_');
        rest.is_some_and(|rest| spelling.ends_with(['(', '.']) || whole(rest))
    };
    let row = HABITS
        .iter()
        .find(|(p, spellings, _)| *p == Name && spellings.iter().any(begins));
    row.map(|(_, _, help)| *help)
}

/// **What to write instead of `word`, which stands in a tag and is no
/// attribute's name**, where it is Angular's, Vue's or Svelte's: a row of the
/// table's, or the event it names, as `@submit.prevent`, `(keyup.enter)` or
/// `{onclick}` does.
pub(crate) fn in_a_tag(word: &str) -> Option<&'static str> {
    let event = match word.chars().next()? {
        '@' | '(' => &word[1..],
        '{' => word[1..].trim_start().strip_prefix("on")?,
        _ => return of(Place::Tag, word),
    };
    event_begun(event)
}

/// What to write instead of the event that `event` begins with, before its
/// modifiers, its key or its `}`.
fn event_begun(event: &str) -> Option<&'static str> {
    let ends = event.find(|c: char| !c.is_ascii_alphabetic());
    of(
        Place::Event,
        &event[..ends.unwrap_or(event.len())].to_ascii_lowercase(),
    )
}

/// **What to write instead of the attribute `name`**, which its element does not
/// have, where it is React's, Vue's, Alpine's or Svelte's. HTML reads a name
/// whatever its case, so `classname` is React's too.
pub fn attribute(name: &str) -> Option<&'static str> {
    let on = ["v-on:", "x-on:"].iter().find_map(|p| name.strip_prefix(p));
    if let Some(help) = on.and_then(event_begun) {
        return Some(help);
    }
    // `v-model.trim`.
    let name = name.split('.').next()?;
    let written = |s: &&str| match s.ends_with(':') {
        true => name.starts_with(*s),
        false => name.eq_ignore_ascii_case(s),
    };
    let mut rows = HABITS.iter();
    let row = rows.find(|(p, spellings, _)| *p == Place::Tag && spellings.iter().any(written));
    row.map(|(_, _, help)| *help)
}

/// **Each error where a habit is written, given its help**, the first of its
/// line alone: one habit is several errors, and the first says what to write.
///
/// `file` is the whole file's tree. A string's hole and a block's marker are
/// parsed alone, with none: what the file declares is not known there, so
/// only punctuation is read as a habit, and never a word.
///
/// What a test's own rules tell (PW71..) says how a test is written, and keeps
/// its help.
pub(crate) fn advise(src: &str, file: Option<&SyntaxNode>, errors: &mut [SyntaxError]) {
    if errors.is_empty() {
        return;
    }
    // As code, whatever the parser made of them: the rest of a tag is one text.
    let mut toks = lex(src);
    toks.retain(|t| !t.kind.is_trivia());
    let openers = openers(&toks);
    let names = file.map(|file| declared(src, &toks, &openers, file));
    let mut answered: Vec<usize> = Vec::new();
    // Where the comment or the import answered last ends: its words are none.
    let mut read = 0;
    for error in errors {
        let start = error.span.start;
        let Ok(at) = toks.binary_search_by_key(&start, |t| t.span.start) else {
            continue;
        };
        let spot = Spot {
            src,
            toks: &toks,
            openers: &openers,
            at,
        };
        let line = spot.line();
        if start < read || answered.contains(&line) || error.code.starts_with("PW71") {
            continue;
        }
        let whole = spot
            .comment()
            .or_else(|| spot.import().filter(|_| file.is_some()));
        let help = match whole {
            Some((help, end)) => {
                read = end;
                Some(help)
            }
            // A word in a tag is an attribute's: `class` there is no class.
            None if error.message.starts_with("expected an attribute's name") => None,
            None => spot.shape().or_else(|| spot.word(names.as_ref()?)),
        };
        if let Some(help) = help {
            answered.push(line);
            error.help = Some(help.to_string());
        }
    }
}

/// An error's place among the file's tokens. A place past either end of them
/// has no token, and asks for nothing.
struct Spot<'a> {
    src: &'a str,
    toks: &'a [Token],
    openers: &'a [Option<usize>],
    at: usize,
}

/// The bracket each token is directly inside.
fn openers(toks: &[Token]) -> Vec<Option<usize>> {
    use Kind::*;
    let mut open = Vec::new();
    let inside = |(i, t): (usize, &Token)| {
        let opener = open.last().copied();
        match t.kind {
            LParen | LBrace | LBracket => open.push(i),
            RParen | RBrace | RBracket => drop(open.pop()),
            _ => {}
        }
        opener
    };
    toks.iter().enumerate().map(inside).collect()
}

/// **What this file names something by.** A binding or a declaration has a name
/// in the tree; a lambda's parameter and an imported name are followed by what
/// closes or continues their list. What JavaScript's `import { useState }`
/// names, with no `net.` before it, is an npm package's.
fn declared(
    src: &str,
    toks: &[Token],
    openers: &[Option<usize>],
    file: &SyntaxNode,
) -> BTreeSet<String> {
    use Kind::*;
    let last = |n: SyntaxNode| {
        let name = n.text().to_string();
        name.rsplit('.')
            .next()
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let names = file.descendants().filter(|n| n.kind() == K::Name).map(last);
    let listed = (1..toks.len()).filter(|&next| {
        let braces = |o: &usize| toks[*o].kind == LBrace;
        matches!(toks[next].kind, Comma | RParen | RBrace | FatArrow | Colon)
            && openers[next - 1]
                .filter(braces)
                .is_none_or(|o| o > 0 && toks[o - 1].kind == Dot)
    });
    let listed = listed.map(|next| toks[next - 1].text(src).to_string());
    let types = (1..toks.len()).filter(|&i| {
        toks[i - 1].text(src) == "type"
            || openers[i]
                .is_some_and(|o| toks[o].kind == LBrace && o > 0 && toks[o - 1].kind == Dot)
    });
    let types = types.map(|i| a_type(toks[i].text(src)));
    names.chain(listed).chain(types).collect()
}

/// How [`declared`] holds a name that is a type's, or was imported by name.
fn a_type(name: &str) -> String {
    format!("type {name}")
}

impl<'a> Spot<'a> {
    fn kind(&self, i: usize) -> Option<Kind> {
        self.toks.get(i).map(|t| t.kind)
    }
    fn text(&self, i: usize) -> &'a str {
        self.toks.get(i).map_or("", |t| t.text(self.src))
    }
    /// The source from the token at `i`.
    fn from(&self, i: usize) -> &'a str {
        self.toks.get(i).map_or("", |t| &self.src[t.span.start..])
    }
    /// What is between the token at `i` and the next.
    fn between(&self, i: usize) -> Option<&'a str> {
        let next = self.toks.get(i.checked_add(1)?)?;
        Some(&self.src[self.toks[i].span.end..next.span.start])
    }
    /// Does the token at `i` end where the next begins?
    fn joined(&self, i: usize) -> bool {
        self.between(i) == Some("")
    }
    /// Does a line end after the token at `i`?
    fn newline(&self, i: usize) -> bool {
        self.between(i).is_none_or(|between| between.contains('\n'))
    }
    /// The first token of the error's line.
    fn line(&self) -> usize {
        (0..self.at)
            .rev()
            .find(|&i| self.newline(i))
            .map_or(0, |i| i + 1)
    }
    /// The tokens from `i` to the end of its line.
    fn rest_of_line(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        (i..self.toks.len()).take_while(move |&j| j == i || !self.newline(j - 1))
    }
    /// Where the line that the byte `at` is on ends.
    fn line_end(&self, at: usize) -> usize {
        self.src[at..].find('\n').map_or(self.src.len(), |n| at + n)
    }
    /// The bracket the token at `i` is directly inside.
    fn opener(&self, i: usize) -> Option<usize> {
        self.openers.get(i).copied().flatten()
    }
    /// Does a tag begin at `i`: `<p`, and not `< most`?
    fn tag(&self, i: usize) -> bool {
        self.kind(i) == Some(Kind::LAngle) && self.joined(i)
    }
    /// Is the quote at `i` closed on its line? One that is not was typed for
    /// nothing: `import' List`.
    fn closed(&self, i: usize) -> bool {
        self.from(i)
            .lines()
            .next()
            .is_some_and(|line| line[1..].contains(self.text(i)))
    }

    /// **The comment the error is in**, and where it ends. What is refused of
    /// `{/* <li>{name}</li> */}` is what it holds: the `</li>`, or the `/` after it.
    fn comment(&self) -> Option<(&'static str, usize)> {
        let begins = |i: &usize| {
            let braced = *i > 0 && self.kind(i - 1) == Some(Kind::LBrace) && self.joined(i - 1);
            self.kind(*i) == Some(Kind::Slash)
                && (braced || i + 1 >= self.at)
                && self.joined(*i)
                && self.kind(i + 1) == Some(Kind::Star)
        };
        let from = (self.line()..=self.at).rev().find(begins)?;
        let start = self.toks[from].span.start;
        let end = match self.src[start + 2..].find("*/") {
            Some(n) => start + 2 + n + 2,
            None => self.line_end(start),
        };
        Some((of(Shape, "/*")?, end))
    }

    /// **The import from a string that the error is in**, as JavaScript writes
    /// one, and where it ends: `import React, { useState } from 'react'`.
    fn import(&self) -> Option<(&'static str, usize)> {
        use Kind::*;
        let named = |i: usize| matches!(self.kind(i), Some(Ident | Comma | LBrace | RBrace | Star));
        let from = (0..=self.at)
            .rev()
            .take_while(|&i| i == self.at || named(i))
            .find(|&i| self.text(i) == "import")?;
        let end = (from + 1..self.toks.len()).find(|&i| !named(i) || self.text(i) == "import")?;
        let quoted = self.kind(end) == Some(Str) || self.text(end) == "'" && self.closed(end);
        let from = end == from + 1 || self.text(end - 1) == "from";
        let end = (quoted && from && self.at <= end).then(|| self.toks[end].span.start)?;
        Some((of(Word, "import")?, self.line_end(end)))
    }

    /// The habit whose punctuation is at the error.
    fn shape(&self) -> Option<&'static str> {
        use Kind::*;
        let at = self.at;
        let before = at.wrapping_sub(1);
        let touches = self.joined(before);
        let spelling = match (self.kind(before), self.kind(at)?) {
            (Some(Cmp), Eq) if touches && matches!(self.text(before), "==" | "!=") => "===",
            // `count++`, and not `count ++ 1`, a `+` too many.
            (Some(Plus), Plus) if touches => {
                let value = matches!(self.kind(at + 1), Some(Ident | Int | Float | Str | LParen));
                (!value || self.newline(at)).then_some("++")?
            }
            (Some(Plus), Eq) if touches => "++",
            (Some(Minus), Eq) if touches => "--",
            // `n--` reads as two signs, and the error is what follows them.
            (Some(Minus), _)
                if at > 1 && self.kind(at - 2) == Some(Minus) && self.joined(at - 2) =>
            {
                "--"
            }
            // Between declarations it is a comment's, gone on to a line of its own.
            (previous, Unknown) if self.text(at) == "`" => {
                let inside = previous == Some(Eq) || self.opener(at).is_some();
                (inside && self.closed(at)).then_some("`")?
            }
            // "The store's and the shop's" quotes nothing.
            (_, Unknown) if self.text(at) == "'" => {
                let word = self.src[..self.toks[at].span.start].ends_with(char::is_alphanumeric);
                (!word && self.closed(at)).then_some("'")?
            }
            (_, At | Unknown) => return name(self.from(at)),
            (_, Dot) if self.kind(at + 1) == Some(Dot) && self.kind(at + 2) == Some(Dot) => {
                match self.kind(self.opener(at)?)? {
                    LBracket => "[...",
                    LBrace => "{...",
                    _ => return None,
                }
            }
            (Some(Ident | RParen | RBracket), LBracket) if touches => match self.kind(at + 1)? {
                Int if self.kind(at + 2) == Some(RBracket) => "[0]",
                // `names: string[]`, and not `[name[], names]`.
                RBracket
                    if matches!(self.kind(at.wrapping_sub(2)), Some(Colon | Arrow | LAngle)) =>
                {
                    return of(Place::Type, "[]");
                }
                _ => return None,
            },
            (Some(Amp), Amp) if touches => {
                let parens = usize::from(self.kind(at + 1) == Some(LParen));
                self.tag(at + 1 + parens).then_some("&& <")?
            }
            // A file that begins with markup, as Svelte's does.
            (None, LAngle) if self.tag(at) => "<",
            _ => self.conditional().then_some("? :")?,
        };
        of(Shape, spelling)
    }

    /// Is the error between the `?` and the `:` of `open ? a : b`, each with a
    /// space before it? An early return's `?` has none, `half(a)?`, nor has the
    /// `:` of a field or of `let m: Int`.
    fn conditional(&self) -> bool {
        let mark = |i: usize| {
            let kind = self
                .kind(i)
                .filter(|k| matches!(k, Kind::Question | Kind::Colon));
            kind.filter(|_| i > 0 && !self.joined(i - 1))
        };
        (0..self.at).rev().take(64).find_map(mark) == Some(Kind::Question)
            && (self.at..self.at + 64).find_map(mark) == Some(Kind::Colon)
    }

    /// The habit whose word is at the error, or just before it.
    fn word(&self, names: &BTreeSet<String>) -> Option<&'static str> {
        let (line, before) = (self.line(), self.at.wrapping_sub(1));
        // `type Dog = { .. }`.
        if self.text(line) == "type" && self.text(before) == "=" && self.text(self.at) == "{" {
            return of(Word, "type {");
        }
        // `for (const n of names)`, `for (let i = 0; ..)`, `for n of names`.
        let loops = |i: usize| matches!(self.text(i), "const" | "let" | "var" | "of");
        if (line..self.at + 1).any(|i| self.text(i) == "for" && (i + 1..i + 4).any(loops)) {
            return of(Word, "for (");
        }
        let word = |i| self.word_at(i, names);
        word(before).or_else(|| word(self.at))
    }

    fn word_at(&self, i: usize, names: &BTreeSet<String>) -> Option<&'static str> {
        use Kind::*;
        if self.kind(i)? != Ident {
            return None;
        }
        // A value and then the word is two statements, or text: "or throw(..)".
        let value = |k| matches!(k, Ident | Int | Float | Str | RParen | RBracket);
        let begins = i == 0 || self.newline(i - 1) || !self.kind(i - 1).is_some_and(value);
        // `new`, `try` and `export` begin a sentence of a page's text too, let
        // out by a `}` too many: JavaScript assigns, opens or calls after them.
        let code = |j: usize| match self.toks[j].kind {
            LParen => self.joined(j - 1),
            kind => matches!(kind, Eq | LBrace),
        };
        let code = match self.text(i) {
            "case" => matches!(self.kind(i + 1), Some(Int | Str)),
            "export" if self.text(i + 1) == "default" => true,
            // JavaScript's names a string, and `import()` has read it.
            "import" => false,
            _ => self.rest_of_line(i).take_while(|&j| !self.tag(j)).any(code),
        };
        if !begins || !code {
            return None;
        }
        // What `export default async function App()` is read as, without them.
        let at = (i..).find(|&j| !matches!(self.text(j), "export" | "default" | "async"))?;
        let component = self
            .text(at + 1)
            .starts_with(|c: char| c.is_ascii_uppercase());
        let line = || self.rest_of_line(at);
        // What the line calls says more than the word that keeps it.
        let called = |j: usize| {
            let called = matches!(self.kind(j + 1), Some(LParen | Dot));
            let help = name(self.from(j)).filter(|_| called && self.kind(j - 1) != Some(Dot));
            help.filter(|_| !names.contains(self.text(j)))
        };
        let spelling = match self.text(at) {
            word @ ("const" | "let" | "var" | "await") => {
                let arrow = matches!(word, "const" | "var")
                    && line().any(|j| self.toks[j].kind == FatArrow);
                match line().skip(1).find_map(called) {
                    Some(help) => return Some(help),
                    None if arrow && component => "function App",
                    None if arrow => "function",
                    None => word,
                }
            }
            "function" if component => "function App",
            "catch" | "finally" => "try",
            "case" => "switch",
            // `new Date()`, `new Error(..)`: the browser's own, and no type here,
            // whatever a parameter of that type is called.
            "new" if !names.contains(&a_type(self.text(at + 1))) => return None,
            word => word,
        };
        of(Word, spelling)
            .or_else(|| name(self.from(at)))
            .or_else(|| of(Word, "export").filter(|_| self.text(i) == "export"))
            .filter(|_| !names.contains(self.text(i)))
    }
}
