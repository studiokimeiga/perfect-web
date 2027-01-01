//! **Unicode case mapping, compiled** (ADR-0056).
//!
//! `String.to_lower` and `String.to_upper` run through the E8 host over
//! every code point Unicode maps and over mixed text, beside Rust mapping
//! each code point with `char::to_lowercase` and `char::to_uppercase`.
//!
//! The mapping is per code point. It is Rust's `str::to_uppercase` exactly,
//! and `str::to_lowercase` but for one rule: a capital sigma at the end of a
//! word lowers to `σ` here, and `ς` there (ADR-0056, ruling needed).

use std::collections::BTreeMap;

use pw_conformance::{Runnable, compile, units};
use pw_host::engine::Val;

const PROGRAM: &str = "module c

import String

public query Lower(text: String) -> String { String.to_lower(text) }

public query Upper(text: String) -> String { String.to_upper(text) }

public query Folded(a: String, b: String) -> Bool { String.to_lower(a) == String.to_lower(b) }

public query Pair(a: String, b: String) -> String {
    let x = String.to_upper(a)
    let y = String.to_upper(b)
    \"{x}|{y}\"
}

public query Both(a: String, b: String) -> String {
    let x = String.to_upper(a)
    let y = String.to_lower(b)
    \"{x}|{y}\"
}

public query First(a: String, b: String) -> String { String.to_upper(a) }
";

fn compiled(id: &str) -> Runnable {
    Runnable::new(compile(&units(&[("c.pw", PROGRAM)]), id))
}

fn call(r: &Runnable, args: &[Val]) -> Val {
    r.call(&BTreeMap::new(), args)
        .map(|mut out| out.remove(0))
        .unwrap_or_else(|e| panic!("{e}"))
}

fn text(s: &str) -> Val {
    Val::String(s.to_string())
}

fn lower(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).collect()
}

fn upper(s: &str) -> String {
    s.chars().flat_map(char::to_uppercase).collect()
}

#[test]
fn every_code_point_unicode_maps_is_mapped_as_rust_maps_it() {
    let (lo, up) = (compiled("c.Lower"), compiled("c.Upper"));
    // Every code point either direction changes, a few hundred to a call.
    let changed: Vec<char> = (0..=char::MAX as u32)
        .filter_map(char::from_u32)
        .filter(|c| {
            lower(&c.to_string()) != c.to_string() || upper(&c.to_string()) != c.to_string()
        })
        .collect();
    assert!(changed.len() > 2800, "{} code points", changed.len());
    for chunk in changed.chunks(400) {
        let s: String = chunk.iter().collect();
        assert_eq!(call(&lo, &[text(&s)]), text(&lower(&s)), "lower {s:?}");
        assert_eq!(call(&up, &[text(&s)]), text(&upper(&s)), "upper {s:?}");
    }
}

#[test]
fn mixed_text_is_mapped_as_rust_maps_it() {
    let (lo, up) = (compiled("c.Lower"), compiled("c.Upper"));
    const POOL: &str = "aZ09 !ÀéÇñßẞİıſ\u{149}ΑΣσςΐ\u{390}ДЖжЎԱﬃﬀＡａ𐐀𐐨𞤀ǅǆǄ人ひカ😀\u{301}";
    let pool: Vec<char> = POOL.chars().collect();
    let mut state = 0x2545_f491_u64;
    for _ in 0..300 {
        let mut s = String::new();
        for _ in 0..(state % 12) {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            s.push(pool[(state % pool.len() as u64) as usize]);
        }
        state = state.wrapping_add(1);
        assert_eq!(call(&lo, &[text(&s)]), text(&lower(&s)), "lower {s:?}");
        assert_eq!(call(&up, &[text(&s)]), text(&upper(&s)), "upper {s:?}");
    }
}

#[test]
fn the_mapping_is_per_code_point() {
    let (lo, up) = (compiled("c.Lower"), compiled("c.Upper"));
    // Grows: ß is SS, and ΐ three code points.
    assert_eq!(call(&up, &[text("straße")]), text("STRASSE"));
    assert_eq!(call(&up, &[text("ΐ")]), text("\u{399}\u{308}\u{301}"));
    // İ lowers to i and a combining dot above.
    assert_eq!(call(&lo, &[text("İ")]), text("i\u{307}"));
    // A final capital sigma is σ: no rule looks at its neighbours. Rust's
    // `str::to_lowercase`, which applies Final_Sigma, answers ς.
    assert_eq!(call(&lo, &[text("ΟΔΟΣ")]), text("οδοσ"));
    assert_eq!("ΟΔΟΣ".to_lowercase(), "οδος");
    // Nothing else changes.
    assert_eq!(call(&lo, &[text("人ひ😀")]), text("人ひ😀"));
    assert_eq!(call(&up, &[text("")]), text(""));
}

#[test]
fn texts_that_differ_in_case_compare_equal_lowered() {
    let folded = compiled("c.Folded");
    assert_eq!(
        call(&folded, &[text("Straße"), text("STRAßE")]),
        Val::Bool(true)
    );
    assert_eq!(call(&folded, &[text("ΑΒΓ"), text("αβγ")]), Val::Bool(true));
    assert_eq!(call(&folded, &[text("abc"), text("abd")]), Val::Bool(false));
}

#[test]
fn a_mapping_that_grows_keeps_what_was_mapped_after_it() {
    // `ΐ` is two bytes and upper-cases to six. Each result is allocated
    // before the next is made, so one written past its room would be
    // overwritten by the next.
    let pair = compiled("c.Pair");
    let (a, b) = ("ΐΰß", "ﬃŉǰ");
    assert_eq!(
        call(&pair, &[text(a), text(b)]),
        text(&format!("{}|{}", upper(a), upper(b)))
    );
}

/// **ASCII is mapped eight letters at a time** (ADR-0457): each byte of it at each place of
/// eight, with a letter that is no ASCII before it, within the eight, and after.
#[test]
fn ascii_text_is_mapped_at_every_place() {
    let [lower, upper] = ["c.Lower", "c.Upper"].map(compiled);
    let ascii: String = (0..0x80u8).map(char::from).collect();
    let mut texts = Vec::new();
    for from in 0..8 {
        texts.push(ascii[from..].to_string());
        for at in 0..24 {
            let (a, b) = ascii[64 + from..].split_at(at);
            texts.push(format!("{a}\u{c9}{b}"));
        }
    }
    for text in texts {
        let given = [Val::String(text.clone())];
        let [low, up] = [&lower, &upper].map(|r| call(r, &given));
        assert_eq!(low, Val::String(text.to_lowercase()), "{text:?}");
        assert_eq!(up, Val::String(text.to_uppercase()), "{text:?}");
    }
}

/// Each of `texts` in lower case and in upper is what Rust's own makes of it.
fn mapped_as_rust_maps(texts: impl Iterator<Item = String>) {
    let (lo, up) = (compiled("c.Lower"), compiled("c.Upper"));
    for s in texts {
        for (r, want, way) in [(&lo, lower(&s), "lower"), (&up, upper(&s), "upper")] {
            let Val::String(got) = call(r, &[text(&s)]) else {
                panic!("{way} answers a text")
            };
            let mut each = got.chars().zip(want.chars());
            let differs = each.position(|(a, b)| a != b);
            assert!(got == want, "{way}: the letter {differs:?} of {s:.40?}...");
        }
    }
}

fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

/// **Every letter there is, in its order and in none** (ADR-0457): what was found last is
/// asked first, so what a letter is mapped to must not hang on the one before it.
#[test]
fn every_letter_is_mapped_whatever_is_before_it() {
    let mut every: Vec<char> = (0..=char::MAX as u32).filter_map(char::from_u32).collect();
    let texts = |every: &[char]| -> Vec<String> {
        every.chunks(4096).map(|c| c.iter().collect()).collect()
    };
    mapped_as_rust_maps(texts(&every).into_iter());
    let mut state = 0x0457_2026_u64;
    for at in (1..every.len()).rev() {
        every.swap(at, (next(&mut state) % (at as u64 + 1)) as usize);
    }
    mapped_as_rust_maps(texts(&every).into_iter());
}

/// **At the edges of what the tables say**: each letter that either way changes, and the
/// two on each side of it, near one another as a text's are.
#[test]
fn letters_at_the_edges_of_a_range_are_mapped() {
    let changes = |c: char| !c.to_lowercase().eq([c]) || !c.to_uppercase().eq([c]);
    let mut edges = std::collections::BTreeSet::new();
    for c in (0..=char::MAX as u32).filter_map(char::from_u32) {
        if changes(c) {
            edges.extend((c as u32 - 2..=c as u32 + 2).filter_map(char::from_u32));
        }
    }
    let edges: Vec<char> = edges.into_iter().collect();
    let mut state = 0x0056_u64;
    let near = (0..1500).map(|_| {
        // Letters of three places in the tables, and few of each.
        let from = [(); 3].map(|()| next(&mut state) as usize % (edges.len() - 6));
        (0..48)
            .map(|_| {
                let of = next(&mut state) as usize;
                edges[from[of % 3] + (of / 3) % 6]
            })
            .collect()
    });
    mapped_as_rust_maps(near);
}

/// **One component that maps both ways keeps what it remembers of each apart** (ADR-0457):
/// the same letters are put in upper case, and then in lower. Were it one memory, the
/// second would answer what the first did.
#[test]
fn what_is_remembered_of_upper_case_is_not_of_lower() {
    let both = compiled("c.Both");
    for s in ["\u{1ea1}\u{1ea0}", "жЖ", "ǅ", "ÿŸ", "Cà Phê Đậm Đà"] {
        let want = format!("{}|{}", upper(s), lower(s));
        assert_eq!(call(&both, &[text(s), text(s)]), text(&want), "{s:?}");
    }
}

/// **A text that grows to the end of memory is written whole, and nothing past it**: three
/// times as long is all the room that it is given, and one of these lengths ends it where
/// a byte more is a trap.
#[test]
fn a_text_is_mapped_to_the_end_of_memory() {
    let first = compiled("c.First");
    // What goes before in memory is some thousands of bytes, and each letter is eight
    // more: two, and six for what it maps to. The other text only takes up room before
    // that, so that there is an end at every byte.
    for n in 6_000..=8_192 {
        let s = "\u{390}".repeat(n);
        let mapped = upper(&s);
        for more in 0..8 {
            let other = "x".repeat(more);
            let said = call(&first, &[text(&s), text(&other)]);
            assert!(said == text(&mapped), "{n} letters, {more}");
        }
    }
}
