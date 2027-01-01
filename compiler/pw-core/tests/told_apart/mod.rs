//! **What is compiled of a page, with each value told as which of its values it is**, and not by
//! its name: its first parameter, its second signal, the row of the loop at part 5. Two spellings
//! of one program compile to the same then, and a handler that sets the other signal, or a part
//! that reads the other loop's row, does not.

use std::collections::BTreeMap;

use pw_core::backend::js::{Compiled, HandlerModule};
use pw_core::backend::wasm::Encoding;
use pw_core::page_values::{PageValues, Planned};
use pw_core::template_ir::{Chunk, Part, Segment, StreamArm, Template, TitlePiece};

/// Which value each name is.
type Names = BTreeMap<String, String>;

/// **What each page holds, and the name it holds it under**: its parameters, what its queries
/// answer, and its signals. A name may go from one of a page's values to another where they are
/// spelled otherwise, and what a part reads, a speculation shows or a query is asked with is the
/// same value as it was.
pub struct Held(BTreeMap<String, Names>);

impl Held {
    pub fn of(pages: &[Planned]) -> Held {
        let held = |plan: &PageValues| {
            let mut all = Names::new();
            let mut hold = |name: &String, which: String| {
                let other = all.insert(name.clone(), which.clone());
                assert_eq!(other, None, "a page holds `{name}` as {which} too");
            };
            for (i, p) in plan.params.iter().enumerate() {
                hold(p, format!("param{i}"));
            }
            for (i, b) in plan.bindings.iter().enumerate() {
                hold(&b.binding, format!("answer{i}"));
            }
            for (i, s) in plan.signals.iter().enumerate() {
                hold(&s.name, format!("signal{i}"));
            }
            all
        };
        let of = |p: &Planned| Some((p.page.clone(), held(p.plan.as_ref().ok()?)));
        Held(pages.iter().filter_map(of).collect())
    }

    /// `text`, of `page`, with each text in it that is one of those names, or begins as a path
    /// of one does, told as which of them it is.
    pub fn apart(&self, page: &str, text: &str) -> String {
        let Some(held) = self.0.get(page) else {
            return text.to_string();
        };
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '~';
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('"') {
            out.push_str(before);
            out.push('"');
            let name = &after[..after.len() - after.trim_start_matches(word).len()];
            let ends = after[name.len()..].starts_with(['"', '.', '\\']);
            // A declaration's path, a part's kind, a first value, what the device's store calls
            // it, and compiled source are none.
            let others = [
                "page: ",
                "resource: ",
                "kind: ",
                "String(",
                ", name: ",
                "\\",
            ];
            let spelled = others.iter().any(|w| before.ends_with(w));
            let which = held.get(name).filter(|_| ends && !spelled);
            out.push_str(which.map_or(name, |w| w));
            rest = &after[name.len()..];
        }
        out + rest
    }

    /// A template, with every name in it told as which value it is, and each handler written
    /// where it is used.
    pub fn drawn(&self, template: &Template, handlers: &[Compiled]) -> String {
        let params = template.params.iter().enumerate();
        let mut names: Names = params
            .map(|(i, p)| (p.clone(), format!("param{i}")))
            .collect();
        names.extend(self.0.get(&template.path).cloned().unwrap_or_default());
        let module = |c: &Compiled| match &c.module {
            Encoding::Encoded(m) => Some((m.identity.clone(), m.clone())),
            _ => None,
        };
        let mut drawing = Drawing {
            handlers: handlers.iter().filter_map(module).collect(),
            others: Names::new(),
            signals: Names::new(),
        };
        let of = template.params.len();
        let chunks = drawing.chunks(&names, &template.chunks);
        format!("{} of {of}\n{chunks}", template.path)
    }
}

struct Drawing {
    handlers: BTreeMap<String, HandlerModule>,
    /// What is no value of a page's plan: a view's own signal, by where it is read first.
    others: Names,
    /// What the element that is being written says of its handlers' signals: each that it holds
    /// under another name than the handler has for it.
    signals: Names,
}

impl Drawing {
    fn chunks(&mut self, names: &Names, chunks: &[Chunk]) -> String {
        let mut out = String::new();
        for c in chunks {
            out += &match c {
                Chunk::Static(text) => self.text(text),
                Chunk::Dynamic(part) => self.part(names, part),
            };
            out.push('\n');
        }
        out
    }

    /// Markup as written, without what it says of signals.
    fn text(&mut self, text: &str) -> String {
        const SAYS: &str = " data-pw-signals=\"";
        if text.contains('<') {
            self.signals.clear();
        }
        let Some((before, after)) = text.rsplit_once(SAYS) else {
            return text.to_string();
        };
        let (said, after) = after.split_once('"').expect("an attribute ends");
        if !after.contains('<') {
            let said = said.replace("&quot;", "\"");
            self.signals = serde_json::from_str(&said).expect("names");
        }
        self.text_before(before) + after
    }

    /// Markup of elements that have ended, whose handlers none of it says anything of.
    fn text_before(&mut self, text: &str) -> String {
        let signals = std::mem::take(&mut self.signals);
        let text = self.text(text);
        self.signals = signals;
        text
    }

    /// `shop.open`, by which value `shop` is.
    fn path(&mut self, names: &Names, path: &str) -> String {
        let (root, rest) = path.split_at(path.find('.').unwrap_or(path.len()));
        // What a host computes, a call, and a predicate's answer have names of their own.
        if root.starts_with('#') || path.ends_with("()") || root.ends_with("~holds") {
            return path.to_string();
        }
        if let Some(which) = names.get(root) {
            return format!("{which}{rest}");
        }
        let next = format!("other{}", self.others.len());
        let which = self.others.entry(root.to_string()).or_insert(next);
        format!("{which}{rest}")
    }

    /// `body`, where `bound` are given: each by where it is.
    fn inside(&mut self, names: &Names, bound: Vec<(String, String)>, body: &[Chunk]) -> String {
        let mut names = names.clone();
        names.extend(bound);
        self.chunks(&names, body)
    }

    fn part(&mut self, names: &Names, part: &Part) -> String {
        let mut regions = Vec::new();
        let mut part = part.clone();
        match &mut part {
            Part::Text { value, .. }
            | Part::Attribute { value, .. }
            | Part::BooleanAttribute { value, .. }
            | Part::RawHtml { value, .. } => *value = self.path(names, value),
            Part::Conditional {
                value,
                then,
                otherwise,
                ..
            } => {
                *value = self.path(names, value);
                for region in [then, otherwise] {
                    regions.push(self.inside(names, Vec::new(), &std::mem::take(region)));
                }
            }
            Part::Each {
                id,
                collection,
                binding,
                body,
                ..
            } => {
                *collection = self.path(names, collection);
                let row = vec![(std::mem::take(binding), format!("row{id}"))];
                regions.push(self.inside(names, row, &std::mem::take(body)));
            }
            Part::Match { id, value, arms } => {
                *value = self.path(names, value);
                for (i, arm) in arms.iter_mut().enumerate() {
                    let whole = (arm.binding.iter_mut()).map(|b| (b, format!("arm{id}.{i}")));
                    let fields = (arm.fields.iter_mut().enumerate())
                        .map(|(n, f)| (f, format!("arm{id}.{i}.{n}")));
                    let bound = (whole.chain(fields))
                        .map(|(name, which)| (std::mem::replace(name, which.clone()), which))
                        .collect();
                    regions.push(self.inside(names, bound, &std::mem::take(&mut arm.body)));
                }
            }
            Part::Stream {
                id,
                args,
                placeholder,
                ready,
                failed,
                ..
            } => {
                for a in args {
                    *a = self.path(names, a);
                }
                regions.push(self.inside(names, Vec::new(), &std::mem::take(placeholder)));
                for (arm, which) in [(ready, "ready"), (failed, "failed")] {
                    let StreamArm { binding, body } = std::mem::take(arm);
                    let bound = binding.map(|b| (b, format!("{which}{id}")));
                    regions.push(self.inside(names, bound.into_iter().collect(), &body));
                }
            }
            Part::InterpolatedAttribute { segments, .. } => {
                for s in segments {
                    if let Segment::Value(v) = s {
                        *v = self.path(names, v);
                    }
                }
            }
            Part::Instance { args, .. } => {
                for (_, path) in args {
                    *path = self.path(names, path);
                }
            }
            Part::Title { pieces, .. } => self.pieces(names, pieces),
            Part::Meta { content, .. } => self.pieces(names, content),
            Part::Canonical { args, .. } => {
                for (_, piece) in args {
                    self.pieces(names, std::slice::from_mut(piece));
                }
            }
            Part::Event {
                handler,
                captures,
                renames,
                fixed,
                ..
            } => {
                let held = |name: &str, by: &Names| by.get(name).cloned().unwrap_or(name.into());
                let mut reads: Vec<String> = (captures.drain(..))
                    .map(|c| {
                        let (root, rest) = c.split_at(c.find('.').unwrap_or(c.len()));
                        self.path(names, &(held(root, renames) + rest))
                    })
                    .collect();
                reads.sort();
                *captures = reads;
                let source = (self.handlers.remove(handler)).map(|module| {
                    let source = module.source.replace(&module.identity, "");
                    let captured = |name: &str, this: &mut Self| match fixed.get(name) {
                        Some(value) => value.to_string(),
                        None => this.path(names, &held(name, renames)),
                    };
                    let source = self.named(&source, "context.captures[\"", captured);
                    let signal = |name: &str, this: &mut Self| {
                        let name = held(name, &this.signals);
                        this.path(names, &name)
                    };
                    let source = self.named(&source, "context.get(\"", signal);
                    let source = self.named(&source, "context.set(\"", signal);
                    self.handlers.insert(handler.clone(), module);
                    source
                });
                regions.extend(source);
                renames.clear();
                fixed.clear();
            }
            Part::Blocked { .. } => {}
        }
        format!("{part:?}\n{}", regions.join("--\n"))
    }

    fn pieces(&mut self, names: &Names, pieces: &mut [TitlePiece]) {
        for p in pieces {
            if let TitlePiece::Value(v) = p {
                *v = self.path(names, v);
            }
        }
    }

    /// `source` with each name that `before` stands before as `which` tells it.
    fn named(
        &mut self,
        source: &str,
        before: &str,
        which: impl Fn(&str, &mut Self) -> String,
    ) -> String {
        let mut pieces = source.split(before);
        let mut out = pieces.next().unwrap_or_default().to_string();
        for piece in pieces {
            let (name, after) = piece.split_once('"').expect("a name ends");
            out += &format!("{before}{}\"{after}", which(name, self));
        }
        out
    }
}
