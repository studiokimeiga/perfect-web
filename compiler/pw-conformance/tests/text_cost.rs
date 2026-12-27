//! **What a text costs**, in instructions (ADR-0457, decision 9): put in lower case, and
//! looked for in another. A search of a menu is little else, and one call is given so many.
use pw_conformance::{Runnable, compile, units};
use pw_host::engine::Val;

const PROGRAM: &str = "module t

import List
import String

public query Lower(text: String) -> Int { String.length(String.to_lower(text)) }

public query LowerEach(texts: List<String>) -> Int {
    List.fold(texts, 0, (n, t) => n + String.length(String.to_lower(t)))
}

public query LengthEach(texts: List<String>) -> Int {
    List.fold(texts, 0, (n, t) => n + String.length(t))
}

public query Length(text: String) -> Int { String.length(text) }

public query Inside(text: String, part: String) -> Bool { String.contains(text, part) }
";

fn compiled(id: &str) -> Runnable {
    Runnable::new(compile(&units(&[("t.pw", PROGRAM)]), id))
}

fn text(s: &str) -> Val {
    Val::String(s.to_string())
}

/// What is said in each script, a word that it does not say, and the most that a letter of
/// it may cost: put in lower case, and looked through. Before what was found last was asked
/// first, and eight places were looked at together, ASCII cost 5.4 and 14.7, Cyrillic 284.4
/// and 37.7, Japanese 351.0 and 43.9.
const SAID: [(&str, &str, &str, [f64; 2]); 8] = [
    (
        "ASCII",
        "Freshly made, roasted twice and poured slowly. ",
        "matcha",
        [4.5, 3.2],
    ),
    (
        "Cyrillic",
        "Готовим сами, обжариваем дважды и медленно наливаем. ",
        "порция",
        [27.0, 5.8],
    ),
    (
        "Greek",
        "Φτιαγμένο με φρέσκα υλικά κάθε μέρα. Καλή όρεξη. ",
        "κανέλα",
        [34.5, 9.0],
    ),
    (
        "Japanese",
        "毎朝ていねいに焼き上げたパンと、深煎りのコーヒー。",
        "抹茶ラテ",
        [22.5, 9.4],
    ),
    (
        "Vietnamese",
        "Cà phê sữa đá pha phin, đậm đà hương vị Việt Nam. ",
        "bánh mì",
        [45.0, 4.3],
    ),
    (
        "mixed",
        "Espresso «Утро» с молоком — 250 ml, καφές, コーヒー. ",
        "порция",
        [89.0, 5.1],
    ),
    (
        "French",
        "Préparé à la minute, crème brûlée et pâtes fraîches. ",
        "noisette",
        [41.5, 3.7],
    ),
    (
        "Cyrillic capitals",
        "ГОТОВИМ САМИ, ОБЖАРИВАЕМ ДВАЖДЫ. ",
        "ПОРЦИЯ",
        [62.5, 5.8],
    ),
];

/// Instructions a letter, of a text of some two thousand over one of a few hundred, so
/// that what a call costs by itself is none of it.
fn a_letter(of: impl Fn(&str) -> u64, said: &str) -> f64 {
    let [short, long] = [5, 45].map(|times| said.repeat(times));
    let letters = long.chars().count() - short.chars().count();
    (of(&long) - of(&short)) as f64 / letters as f64
}

fn cost(r: &Runnable, args: &[Val]) -> u64 {
    r.cost(args).expect("answered")
}

/// What putting `s` in lower case costs, less what the rest of its query does.
fn lowered([lower, length]: &[Runnable; 2], s: &str) -> u64 {
    cost(lower, &[text(s)]) - cost(length, &[text(s)])
}

#[test]
fn a_letter_of_any_script_costs_little() {
    let lower = ["t.Lower", "t.Length"].map(compiled);
    let inside = compiled("t.Inside");
    for (script, said, absent, most) in SAID {
        assert!(!said.contains(absent), "{script}");
        let costs = [
            a_letter(|s| lowered(&lower, s), said),
            a_letter(|s| cost(&inside, &[text(s), text(absent)]), said),
        ];
        println!("{script}: {costs:.1?}");
        assert!(costs[0] <= most[0], "{script}, in lower case: {costs:.1?}");
        assert!(costs[1] <= most[1], "{script}, looked through: {costs:.1?}");
    }
}

/// **A text that nearly has the word at every place** costs some six to fourteen times
/// what one does that has not its ends: the worst that a search was found to cost. The word has a letter
/// of its own in the middle, and is long, or as short as one can be that is told by neither
/// end.
#[test]
fn a_letter_of_a_text_that_nearly_has_a_word_costs_little() {
    let inside = compiled("t.Inside");
    for (letter, other, beside, most) in [
        ("a", "b", 1, 43.0),
        ("a", "b", 7, 39.0),
        ("ж", "б", 1, 50.5),
        ("ж", "б", 7, 46.5),
        ("人", "入", 1, 54.0),
        ("人", "入", 7, 54.0),
        ("😀", "😁", 1, 61.5),
        ("😀", "😁", 7, 61.5),
    ] {
        let around = letter.repeat(beside);
        let word = format!("{around}{other}{around}");
        let each = a_letter(
            |s| cost(&inside, &[text(s), text(&word)]),
            &letter.repeat(9),
        );
        println!("{word}: {each:.1}");
        assert!(each <= most, "{word}: {each:.1}");
    }
}

/// **Many short texts in one call cost as little a letter**: what is found last is found
/// anew in each, and what is remembered of the first must not keep the rest from it.
#[test]
fn a_menu_of_short_texts_costs_as_little() {
    let lower = ["t.LowerEach", "t.LengthEach"].map(compiled);
    for (script, said, most) in [
        ("Cyrillic", "двойная порция, обжарена дважды", 44.0),
        ("Vietnamese", "được rang hai lần, rót thật chậm", 57.5),
    ] {
        let letters: Vec<char> = said.chars().collect();
        let texts = |n: usize| {
            let from = |at: usize| letters.iter().cycle().skip(at).take(letters.len());
            Val::List(
                (0..n)
                    .map(|at| text(&from(at).collect::<String>()))
                    .collect(),
            )
        };
        let of = |n| cost(&lower[0], &[texts(n)]) - cost(&lower[1], &[texts(n)]);
        let each = (of(400) - of(100)) as f64 / (300 * letters.len()) as f64;
        println!("{script}, in short texts: {each:.1}");
        assert!(each <= most, "{script}, in short texts: {each:.1}");
    }
}

/// **A short text in ASCII costs no more than it did** when each place was looked at by
/// itself: a name, asked for what it has not and for what it has.
#[test]
fn a_short_text_costs_no_more_than_it_did() {
    let lower = ["t.Lower", "t.Length"].map(compiled);
    let inside = compiled("t.Inside");
    for (name, part, most) in [
        ("Espresso", "matcha", [127, 136]),
        ("Espresso", "es", [127, 180]),
        ("Cold Brew Coffee", "tea", [170, 210]),
        ("espresso, with milk that is steamed", "milk", [394, 230]),
        ("Эспрессо", "порция", [2719, 215]),
    ] {
        let costs = [
            lowered(&lower, name),
            cost(&inside, &[text(name), text(part)]),
        ];
        println!("{name:?}, {part:?}: {costs:?}");
        assert!(costs[0] <= most[0], "{name:?}, in lower case: {costs:?}");
        assert!(costs[1] <= most[1], "{part:?} in {name:?}: {costs:?}");
    }
    // One that is met at once, in a longer text, is where the setting out shows: this was
    // 124.
    let at_once = [text("espresso, with milk that is steamed"), text("es")];
    let at_once = cost(&inside, &at_once);
    println!("met at once: {at_once}");
    assert!(at_once <= 179, "{at_once}");
}
