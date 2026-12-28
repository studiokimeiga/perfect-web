//! Values, as the program writes them, and whether two are the same.

use pw_core::testing::{Declared, Shown};
use pw_host::engine::Val;

/// **Are these the same value?** What `==` means in the program, for a value
/// of any type: a `Float` as IEEE 754 has it, so one that is not a number is
/// the same as nothing, itself included.
pub fn same(a: &Val, b: &Val) -> bool {
    let each =
        |a: &[Val], b: &[Val]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b));
    let held = |a: &Option<Box<Val>>, b: &Option<Box<Val>>| match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same(a, b),
        _ => false,
    };
    match (a, b) {
        (Val::Float64(a), Val::Float64(b)) => a == b,
        (Val::List(a), Val::List(b)) | (Val::Tuple(a), Val::Tuple(b)) => each(a, b),
        (Val::Record(a), Val::Record(b)) => {
            a.len() == b.len() && a.iter().zip(b).all(|((n, a), (m, b))| n == m && same(a, b))
        }
        (Val::Variant(n, a), Val::Variant(m, b)) => n == m && held(a, b),
        (Val::Option(a), Val::Option(b)) => held(a, b),
        (Val::Result(Ok(a)), Val::Result(Ok(b))) | (Val::Result(Err(a)), Val::Result(Err(b))) => {
            held(a, b)
        }
        (a, b) => a == b,
    }
}

/// **`value`, as the program writes one of its type.** A value whose shape is
/// not the type's is shown as it came, rather than guessed at. One that
/// contains itself is nested again by the engine (ADR-0194), and is written as
/// any other.
pub fn shown(value: &Val, as_: &Shown, types: &[Declared]) -> String {
    written(value, as_, types).unwrap_or_else(|| format!("{value:?}"))
}

fn written(value: &Val, as_: &Shown, types: &[Declared]) -> Option<String> {
    let of = |v: &Val, s: &Shown| written(v, s, types);
    let held = |v: &Option<Box<Val>>, s: &Shown| match v {
        Some(v) => of(v, s),
        // A case of a `Result` that carries nothing.
        None => (*s == Shown::Unit).then(|| "()".to_string()),
    };
    let all = |items: &[Val], s: &Shown| {
        let items = items.iter().map(|v| of(v, s)).collect::<Option<Vec<_>>>()?;
        Some(items.join(", "))
    };
    Some(match (as_, value) {
        (Shown::Int, Val::S64(n)) => n.to_string(),
        // `1.0`, not `1`: a Float is written with its point.
        (Shown::Float, Val::Float64(x)) => format!("{x:?}"),
        (Shown::Bool, Val::Bool(b)) => b.to_string(),
        (Shown::String, Val::String(s)) => quoted(s),
        (Shown::Option(_), Val::Option(None)) => "None".to_string(),
        (Shown::Option(s), Val::Option(Some(v))) => format!("Some({})", of(v, s)?),
        (Shown::Result(s, _), Val::Result(Ok(v))) => format!("Ok({})", held(v, s)?),
        (Shown::Result(_, s), Val::Result(Err(v))) => format!("Err({})", held(v, s)?),
        (Shown::List(s), Val::List(items)) => format!("[{}]", all(items, s)?),
        (Shown::Set(s), Val::List(items)) => format!("Set [{}]", all(items, s)?),
        (Shown::Map(k, s), Val::List(items)) => {
            let entries = items
                .iter()
                .map(|e| match e {
                    Val::Tuple(e) if e.len() == 2 => {
                        Some(format!("{}: {}", of(&e[0], k)?, of(&e[1], s)?))
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            format!("Map [{}]", entries.join(", "))
        }
        (Shown::Declared(at), value) => match (types.get(*at)?, value) {
            (Declared::Record { name, fields }, Val::Record(given)) => {
                if fields.len() != given.len() {
                    return None;
                }
                let fields = fields
                    .iter()
                    .zip(given)
                    .map(|((name, s), (_, v))| Some(format!("{name}: {}", of(v, s)?)))
                    .collect::<Option<Vec<_>>>()?;
                format!("{name} {{ {} }}", fields.join(", "))
            }
            (Declared::Sum { cases, .. }, Val::Variant(case, payload)) => {
                let (name, fields) = cases
                    .iter()
                    .find(|(name, _)| pw_core::wit::ident(name) == *case)?;
                match (fields.as_slice(), payload.as_deref()) {
                    ([], None) => name.clone(),
                    ([s], Some(v)) => format!("{name}({})", of(v, s)?),
                    (many, Some(Val::Tuple(vs))) if many.len() == vs.len() => {
                        let vs = many
                            .iter()
                            .zip(vs)
                            .map(|(s, v)| of(v, s))
                            .collect::<Option<Vec<_>>>()?;
                        format!("{name}({})", vs.join(", "))
                    }
                    _ => return None,
                }
            }
            // Its representation: what it holds, by the name it holds it as.
            (Declared::Opaque { name, of: s }, value) => format!("{name}({})", of(value, s)?),
            _ => return None,
        },
        _ => return None,
    })
}

/// A string as the program writes one, so a space at its end or a line in it
/// is seen.
fn quoted(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '{' => out.push_str("\\{"),
            '}' => out.push_str("\\}"),
            c if c.is_control() => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point() -> [Declared; 2] {
        [
            Declared::Record {
                name: "Point".into(),
                fields: vec![("x".into(), Shown::Int), ("on".into(), Shown::Bool)],
            },
            Declared::Sum {
                name: "Shape".into(),
                cases: vec![
                    ("Dot".into(), vec![]),
                    ("At".into(), vec![Shown::Declared(0)]),
                    ("Box".into(), vec![Shown::Int, Shown::Int]),
                ],
            },
        ]
    }

    fn at(x: i64) -> Val {
        Val::Record(vec![
            ("x".into(), Val::S64(x)),
            ("on".into(), Val::Bool(true)),
        ])
    }

    #[test]
    fn values_are_the_same_where_every_part_is() {
        let shape = |case: &str, v: Option<Val>| Val::Variant(case.into(), v.map(Box::new));
        assert!(same(&at(1), &at(1)));
        assert!(!same(&at(1), &at(2)));
        assert!(same(&shape("at", Some(at(1))), &shape("at", Some(at(1)))));
        assert!(!same(&shape("at", Some(at(1))), &shape("at", Some(at(2)))));
        assert!(!same(&shape("dot", None), &shape("at", Some(at(1)))));
        // A list is not another it begins.
        let one = Val::List(vec![Val::S64(1)]);
        assert!(!same(&one, &Val::List(vec![Val::S64(1), Val::S64(2)])));
        assert!(!same(&one, &Val::List(vec![])));
        // Nor is an answer the refusal that carries the same.
        let answered = Val::Result(Ok(Some(Box::new(Val::S64(1)))));
        let refused = Val::Result(Err(Some(Box::new(Val::S64(1)))));
        assert!(same(&answered, &answered) && same(&refused, &refused));
        assert!(!same(&answered, &refused));
    }

    /// As the program's `==` has it, within a value too.
    #[test]
    fn what_is_not_a_number_is_the_same_as_nothing() {
        let nan = Val::Float64(f64::NAN);
        assert!(!same(&nan, &nan));
        let held = Val::Option(Some(Box::new(nan)));
        assert!(!same(&held, &held));
        assert!(same(&Val::Float64(0.0), &Val::Float64(-0.0)));
    }

    #[test]
    fn a_value_is_written_as_the_program_writes_it() {
        let types = point();
        let shape = Shown::Declared(1);
        let written = |v: &Val, s: &Shown| shown(v, s, &types);
        assert_eq!(
            written(&Val::Variant("at".into(), Some(Box::new(at(3)))), &shape),
            "At(Point { x: 3, on: true })"
        );
        assert_eq!(written(&Val::Variant("dot".into(), None), &shape), "Dot");
        let sides = Val::Tuple(vec![Val::S64(2), Val::S64(3)]);
        assert_eq!(
            written(&Val::Variant("box".into(), Some(Box::new(sides))), &shape),
            "Box(2, 3)"
        );
        // A Float has its point, so it is not read as an Int.
        assert_eq!(written(&Val::Float64(1.0), &Shown::Float), "1.0");
        let ok = Val::Result(Ok(None));
        assert_eq!(
            written(
                &ok,
                &Shown::Result(Box::new(Shown::Unit), Box::new(Shown::Int))
            ),
            "Ok(())"
        );
    }

    /// Two strings that differ look as if they do.
    #[test]
    fn a_strings_ends_lines_and_braces_are_seen() {
        let text = |s: &str| shown(&Val::String(s.into()), &Shown::String, &[]);
        assert_eq!(text("hi "), "\"hi \"");
        assert_eq!(text("a\nb\t\"c\" \\"), r#""a\nb\t\"c\" \\""#);
        assert_eq!(text("{n}"), r#""\{n\}""#);
        assert_eq!(text("\u{7}"), r#""\u{7}""#);
    }

    /// Never guessed at, and never left out.
    #[test]
    fn a_value_not_of_its_types_shape_is_shown_as_it_came() {
        let types = point();
        for (value, as_) in [
            (Val::S64(1), Shown::String),
            (Val::Record(vec![]), Shown::Declared(0)),
            (Val::Variant("ring".into(), None), Shown::Declared(1)),
            (Val::S64(1), Shown::Declared(9)),
        ] {
            assert_eq!(shown(&value, &as_, &types), format!("{value:?}"));
        }
    }
}
