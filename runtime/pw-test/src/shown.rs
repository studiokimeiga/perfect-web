//! Values, as the program writes them, and whether two are the same.

use pw_core::testing::{Declared, Shown};
use pw_host::engine::Val;

/// **Are these the same value?** What `==` means in the program, for a value
/// of any type: a `Float` as IEEE 754 has it, so one that is not a number is
/// the same as nothing, itself included.
pub fn same(a: &Val, b: &Val) -> bool {
    let each = |a: &[Val], b: &[Val]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same(a, b));
    let held = |a: &Option<Box<Val>>, b: &Option<Box<Val>>| match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => same(a, b),
        _ => false,
    };
    match (a, b) {
        (Val::Float64(a), Val::Float64(b)) => a == b,
        (Val::List(a), Val::List(b)) | (Val::Tuple(a), Val::Tuple(b)) => each(a, b),
        (Val::Record(a), Val::Record(b)) => {
            a.len() == b.len()
                && a.iter()
                    .zip(b)
                    .all(|((n, a), (m, b))| n == m && same(a, b))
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
/// not the type's (one that contains itself crosses as its nodes, ADR-0194)
/// is shown as the component gave it, rather than guessed at.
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
