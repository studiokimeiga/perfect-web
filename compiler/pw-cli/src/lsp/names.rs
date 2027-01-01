//! What a name in a file means: what an editor shows over it, and where it
//! goes (ADR-0459).
//!
//! It reads what the check reads: the bindings (`lexical`), the types
//! (`infer`), the namespaces (`resolve`) and the effects (`effects`). Where
//! those say nothing it says nothing, and never guesses by a name's spelling.

use pw_core::check::Unit;
use pw_core::effects::Inference;
use pw_core::hir::{
    AttrValue, Body, Decl, DeclId, DeclKind, Expr, ExprId, Hir, Node, Pattern, Span,
};
use pw_core::infer::{MemberRead, Types, path_of};
use pw_core::lexical::Binder;
use pw_core::policy::{Domain, domain_of, keyed};
use pw_core::resolve::{DefId, Namespace, Resolution, Workspace};
use pw_core::signatures::Signatures;
use pw_syntax::SyntaxKind;

use super::symbols::{is_generated, word as word_of_kind};

/// A program as it was checked: its files, and what their names mean.
pub struct Names<'a> {
    pub units: &'a [Unit],
    pub hirs: &'a [&'a Hir],
    pub sigs: &'a Signatures,
}

/// What a name means.
#[derive(Debug, Clone, PartialEq)]
enum Meaning {
    Declared(DefId),
    /// A field or a case, by its name, of a type.
    Part(DefId, String),
    /// The module of a file.
    Module(usize),
    /// A binding of the declaration, by where it is bound.
    Local(DeclId, Binder),
}

/// A name in a file, and what it means.
pub struct Found {
    pub at: Span,
    pub unit: usize,
    meaning: Meaning,
    /// The expression that reads it, in the body of the declaration.
    read: Option<(DeclId, ExprId)>,
}

/// The word at the byte `offset`, or the one that ends there.
fn word(text: &str, offset: usize) -> Option<Span> {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    let (before, after) = (text.get(..offset)?, text.get(offset..)?);
    let start = before.trim_end_matches(part).len();
    let end = offset + (after.len() - after.trim_start_matches(part).len());
    let first = text[start..end].chars().next()?;
    (!first.is_ascii_digit()).then_some(start..end)
}

fn covers(outer: &Span, inner: &Span) -> bool {
    outer.start <= inner.start && inner.end <= outer.end
}

/// The first place in `span` where `name` is a whole word.
fn named(text: &str, span: &Span, name: &str) -> Option<Span> {
    let within = text.get(span.clone())?;
    within.match_indices(name).find_map(|(i, _)| {
        let at = span.start + i..span.start + i + name.len();
        (word(text, at.start) == Some(at.clone())).then_some(at)
    })
}

impl<'a> Names<'a> {
    fn text(&self, unit: usize) -> &'a str {
        &self.units[unit].src
    }

    fn workspace(&self) -> &'a Workspace {
        self.sigs.workspace()
    }

    fn resolved(&self, unit: usize, ns: Namespace, path: &str) -> Option<DefId> {
        match self.workspace().resolve_path_in(unit, ns, path) {
            Resolution::Local(def) | Resolution::Imported { def, .. } => Some(def),
            Resolution::Unresolved | Resolution::Ambiguous(_) => None,
        }
    }

    fn module(&self, unit: usize, path: &str) -> Option<Meaning> {
        let module = self.workspace().visible_module(unit, path)?;
        Some(Meaning::Module(module.unit))
    }

    /// A case of a type: `Shape.Circle`, or `Circle` where one type that is
    /// seen by its bare name has it.
    fn case(&self, unit: usize, path: &str) -> Option<Meaning> {
        let has = |def: &DefId, name: &str| {
            let cases = self.sigs.type_decl(*def).and_then(|t| t.variants.as_ref());
            cases.is_some_and(|cases| cases.iter().any(|(case, _)| case == name))
        };
        let (def, name) = match path.rsplit_once('.') {
            Some((ty, name)) => {
                let def = self.resolved(unit, Namespace::Type, ty)?;
                has(&def, name).then_some((def, name))?
            }
            None => {
                let seen = self.workspace().visible_types(unit);
                let mut with = seen.into_iter().filter(|def| has(def, path));
                let def = with.next()?;
                with.all(|other| other == def).then_some((def, path))?
            }
        };
        Some(Meaning::Part(def, name.to_string()))
    }

    /// What the part of `path` that ends with the word at `at` names, where
    /// the path is written from `start`: a module before its last dot, and
    /// what `last` says of the whole.
    fn in_path(
        &self,
        unit: usize,
        path: &str,
        start: usize,
        at: &Span,
        last: impl Fn(&str) -> Option<Meaning>,
    ) -> Option<Meaning> {
        if !covers(&(start..start + path.len()), at) {
            return None;
        }
        let to = path.get(..at.end - start)?;
        match to.len() == path.len() {
            true => last(path),
            false => {
                let ty = || {
                    self.resolved(unit, Namespace::Type, to)
                        .map(Meaning::Declared)
                };
                self.module(unit, to).or_else(ty)
            }
        }
    }

    fn declared(&self, unit: usize, ns: Namespace, path: &str) -> Option<Meaning> {
        self.resolved(unit, ns, path).map(Meaning::Declared)
    }

    /// What is at the byte `offset` of the file `unit`.
    pub fn at(&self, unit: usize, offset: usize) -> Option<Found> {
        let text = self.text(unit);
        let at = word(text, offset)?;
        let hir = *self.hirs.get(unit)?;
        let found = |meaning, read| Found {
            at: at.clone(),
            unit,
            meaning,
            read,
        };
        if let Some((_, module, span)) = hir.modules.iter().next()
            && covers(span, &at)
        {
            let last = named(text, span, &module.name)?;
            return covers(&last, &at).then(|| found(Meaning::Module(unit), None));
        }
        // The declaration written there, the one within before the one around.
        let mut around: Vec<(DeclId, &Decl)> = hir
            .all_decls()
            .filter(|(id, _)| !is_generated(hir, *id) && covers(&hir.decl_span(*id), &at))
            .collect();
        around.sort_by_key(|(id, _)| hir.decl_span(*id).len());
        around
            .iter()
            .find_map(|(id, decl)| {
                self.in_header(unit, text, &at, *id, decl)
                    .map(|meaning| (meaning, None))
                    .or_else(|| self.in_body(unit, text, &at, *id, decl))
            })
            .or_else(|| {
                let own: Vec<&str> = around
                    .iter()
                    .flat_map(|(_, decl)| decl.type_params.iter().map(String::as_str))
                    .collect();
                self.in_type(unit, text, &at, &own).map(|m| (m, None))
            })
            .map(|(meaning, read)| found(meaning, read))
    }

    /// The name of a declaration, its parameters', its fields' and cases', and
    /// what an import or a clause names.
    fn in_header(
        &self,
        unit: usize,
        text: &str,
        at: &Span,
        id: DeclId,
        decl: &Decl,
    ) -> Option<Meaning> {
        let this = DefId { unit, decl: id.0 };
        let name = &text[at.clone()];
        if decl.kind == DeclKind::Import {
            if covers(&decl.name_span, at) {
                let module = |path: &str| self.module(unit, path);
                return self.in_path(unit, &decl.name, decl.name_span.start, at, module);
            }
            // An import does not say which namespace it means, and takes the
            // first that has the name, as the resolver looks for it.
            decl.imports.iter().find(|import| *import == name)?;
            let module = self.workspace().visible_module(unit, &decl.name)?;
            return module.lookup_any(name).map(Meaning::Declared);
        }
        if covers(&decl.name_span, at) {
            // What a test is called is a sentence, and no name.
            return (decl.kind != DeclKind::Test).then_some(Meaning::Declared(this));
        }
        let first = |span: &Span, own: &str| span.start == at.start && own == name;
        if let Some(i) = decl.params.iter().position(|p| first(&p.span, &p.name)) {
            return Some(Meaning::Local(id, Binder::Param(i)));
        }
        let fields = decl.fields.iter().flatten().map(|f| (&f.span, &f.name));
        let cases = decl.variants.iter().flatten().map(|c| (&c.span, &c.name));
        if fields.chain(cases).any(|(span, own)| first(span, own)) {
            return Some(Meaning::Part(this, name.to_string()));
        }
        let policy = decl.policies.iter().find(|p| covers(&p.span, at))?;
        for key in &policy.keys {
            let spaces = keyed(&policy.name).into_iter().flatten();
            let last = |path: &str| {
                let mut spaces = spaces.clone();
                spaces.find_map(|(ns, _)| self.declared(unit, *ns, path))
            };
            if let Some(found) = self.in_path(unit, &key.name, key.name_span.start, at, last) {
                return Some(found);
            }
        }
        // The other clauses keep what they name as text: one name, or a list.
        if at.start < policy.span.start + policy.name.len() {
            return None;
        }
        let path = path_around(text, &policy.span, at);
        let last = |path: &str| match domain_of(&policy.name)? {
            Domain::PredicateRef => self.declared(unit, Namespace::Predicate, path),
            Domain::LayoutRef => self.declared(unit, Namespace::Ui, path),
            Domain::TypeRef => self.declared(unit, Namespace::Type, path),
            Domain::CaseRef => self.case(unit, path),
            Domain::ParamRef => {
                let i = decl.params.iter().position(|p| p.name == path)?;
                Some(Meaning::Local(id, Binder::Param(i)))
            }
            _ if policy.name == "row" => self.declared(unit, Namespace::Type, path),
            _ => None,
        };
        self.in_path(unit, &text[path.clone()], path.start, at, last)
    }

    /// A name in a declaration's body, or in the terms of its clauses.
    fn in_body(
        &self,
        unit: usize,
        text: &str,
        at: &Span,
        id: DeclId,
        decl: &Decl,
    ) -> Option<(Meaning, Option<(DeclId, ExprId)>)> {
        let hir = self.hirs[unit];
        let body = hir.body(decl.terms_body()?);
        let name = &text[at.clone()];
        let types = Types::of_decl(self.sigs, hir, id, body);
        let local = |binder| Some(Meaning::Local(id, binder));

        // Where a name is bound.
        let pattern = body.pats.iter().find_map(|(i, pattern, span)| {
            let bound = Binder::Pattern(pw_core::hir::PatternId(i as u32));
            match pattern {
                Pattern::Bind { name: own, .. } if own == name && span == at => local(bound),
                Pattern::Ctor { path, .. } => {
                    self.in_path(unit, path, span.start, at, |path| self.case(unit, path))
                }
                _ => None,
            }
        });
        let node = || {
            body.nodes.iter().find_map(|(i, node, span)| {
                let i = pw_core::hir::NodeId(i as u32);
                match node {
                    Node::Element {
                        tag, self_closing, ..
                    } => {
                        let ui = |path: &str| self.declared(unit, Namespace::Ui, path);
                        let open = self.in_path(unit, tag, span.start + 1, at, ui);
                        let close = || {
                            let start = span.end.checked_sub(tag.len() + 1)?;
                            self.in_path(unit, tag, start, at, ui)
                        };
                        open.or_else(|| (!self_closing).then(close).flatten())
                    }
                    Node::Block {
                        each: Some(each), ..
                    } if each.binder_span == *at => local(Binder::Each(i)),
                    Node::Branch { arm: Some(arm), .. } if covers(span, at) => {
                        let case = named(text, span, arm.short())?;
                        let start = (case.end).checked_sub(arm.case.len())?;
                        if covers(&(start..case.end), at) {
                            let last = |path: &str| self.case(unit, path);
                            return self.in_path(unit, &arm.case, start, at, last);
                        }
                        let bound = arm.bindings.iter().position(|own| own == name)?;
                        local(Binder::Arm(i, bound))
                    }
                    _ => None,
                }
            })
        };
        // `use key = ..`, `<ready as={x}>` and `release(h) { .. }`.
        let said = || {
            let reads = body
                .exprs()
                .filter_map(|(e, _, _)| types.lexical().binder(e));
            let made = body.exprs().filter_map(|(e, expr, _)| match expr {
                Expr::Keyword { keyword, .. } if keyword == "use" => Some(Binder::Use(e)),
                _ => None,
            });
            let named = |b: &Binder| self.bound(unit, id, *b, text).as_ref() == Some(at);
            let of =
                |b: &Binder| matches!(b, Binder::Use(_) | Binder::Clause(..) | Binder::Stream(_));
            made.chain(reads).filter(of).find(named).and_then(local)
        };
        let term = || {
            decl.term_roots().enumerate().find_map(|(i, (_, root))| {
                let bound = root.binders.iter().position(|(_, span)| span == at)?;
                local(Binder::Term(i, bound))
            })
        };
        if let Some(found) = pattern.or_else(node).or_else(said).or_else(term) {
            return Some((found, None));
        }

        // Where one is read. Each expression has only the words that are its
        // own: `a.b` has `b`, and `a` is another's.
        body.exprs().find_map(|(e, expr, span)| {
            let meaning = match expr {
                Expr::Name(_) if span == at => match types.lexical().binder(e) {
                    Some(binder) => local(binder),
                    None => self.free(unit, body, &types, e),
                },
                Expr::Field { name: own, .. } if own == name && span.end == at.end => {
                    match types.member_read(body, e)? {
                        MemberRead::Member(sig) => {
                            let def = sig?.definition;
                            match self.sigs.kind_of(def) {
                                Some(DeclKind::Type) => Some(Meaning::Part(def, own.clone())),
                                _ => Some(Meaning::Declared(def)),
                            }
                        }
                        MemberRead::Path => self.free(unit, body, &types, e),
                        MemberRead::Never | MemberRead::Parameter | MemberRead::Unknown => None,
                    }
                }
                Expr::Record {
                    name: ty,
                    name_span: opened,
                    fields,
                } if covers(span, at) => {
                    let ty = ty.as_deref().unwrap_or_default();
                    let made = |path: &str| {
                        self.declared(unit, Namespace::Type, path)
                            .or_else(|| self.case(unit, path))
                    };
                    let of_a_field = || {
                        let i = fields
                            .iter()
                            .position(|field| field.name == name && field.span.start == at.start)?;
                        // `Entry { id }`: the field alone is a value of its name.
                        let value = fields[i].value;
                        if body.expr_span(value).start == at.start
                            && let Some(binder) = types.lexical().binder(value)
                        {
                            return local(binder);
                        }
                        let def = types.of(body, e).and_then(|ty| ty.def_id());
                        let def = def.or_else(|| self.resolved(unit, Namespace::Type, ty))?;
                        Some(Meaning::Part(def, name.to_string()))
                    };
                    self.in_path(unit, ty, opened.start, at, made)
                        .or_else(of_a_field)
                }
                // `query Order(id)` names a query, and keeps its name as text.
                Expr::Keyword { keyword, .. } if covers(span, at) => {
                    let ns = match keyword.as_str() {
                        "query" | "command" | "subscription" | "resource" => Namespace::Term,
                        "schedule" | "unschedule" => Namespace::Term,
                        "navigate" => Namespace::Ui,
                        _ => return None,
                    };
                    let path = path_around(text, span, at);
                    let before = text.get(span.start + keyword.len()..path.start)?;
                    if !before.trim().is_empty() {
                        return None;
                    }
                    let last = |path: &str| self.declared(unit, ns, path);
                    self.in_path(unit, &text[path.clone()], path.start, at, last)
                }
                Expr::Address { page, .. } => {
                    let ui = |path: &str| self.declared(unit, Namespace::Ui, path);
                    self.in_path(unit, page, span.start, at, ui)
                }
                _ => None,
            };
            meaning.map(|meaning| (meaning, Some((id, e))))
        })
    }

    /// What a path names that no binding does: what is called or read, a type
    /// or a case that is made, a module or type before a dot, or a page that is
    /// gone to.
    fn free(&self, unit: usize, body: &Body, types: &Types<'_>, e: ExprId) -> Option<Meaning> {
        let path = path_of(body, e);
        if path.is_empty() {
            return None;
        }
        let head = body.exprs().any(|(id, expr, _)| {
            matches!(expr, Expr::Field { base, .. } if *base == e)
                && matches!(types.member_read(body, id), Some(MemberRead::Path))
        });
        let term = || self.declared(unit, Namespace::Term, &path);
        let ty = || self.declared(unit, Namespace::Type, &path);
        if head {
            return self.module(unit, &path).or_else(ty);
        }
        term()
            .or_else(ty)
            .or_else(|| self.case(unit, &path))
            .or_else(|| self.declared(unit, Namespace::Ui, &path))
            .or_else(|| self.declared(unit, Namespace::Predicate, &path))
    }

    /// A name in a type or an effect, which the program holds as written and
    /// without its place: read from the file's tree, by the words it is in.
    /// One of the declaration's own type parameters, `own`, is no declaration.
    fn in_type(&self, unit: usize, text: &str, at: &Span, own: &[&str]) -> Option<Meaning> {
        let tree = pw_syntax::parse_tree(text).green;
        let span = |node: &pw_syntax::SyntaxNode| {
            let range = node.text_range();
            usize::from(range.start())..usize::from(range.end())
        };
        let name = tree.descendants().find(|node| {
            node.kind() == SyntaxKind::Name
                && covers(&span(node), at)
                && node
                    .parent()
                    .is_some_and(|p| p.kind() == SyntaxKind::TypeRef)
        })?;
        let path = name.text().to_string();
        if own.contains(&path.as_str()) {
            return None;
        }
        let effect = name
            .parent()
            .and_then(|ty| ty.parent())
            .is_some_and(|around| around.kind() == SyntaxKind::EffectRef);
        if effect {
            // `database.read` is one name, and not a module's.
            return self.effect(unit, &path);
        }
        let ty = |path: &str| self.declared(unit, Namespace::Type, path);
        self.in_path(unit, &path, span(&name).start, at, ty)
    }

    fn effect(&self, unit: usize, path: &str) -> Option<Meaning> {
        match self.workspace().resolve_in(unit, Namespace::Effect, path) {
            Resolution::Local(def) | Resolution::Imported { def, .. } => {
                Some(Meaning::Declared(def))
            }
            Resolution::Unresolved | Resolution::Ambiguous(_) => None,
        }
    }

    fn decl(&self, def: DefId) -> (&'a Hir, DeclId, &'a Decl) {
        let hir = self.hirs[def.unit];
        let id = DeclId(def.decl);
        (hir, id, hir.decl(id))
    }

    /// The declaration the program wrote for `def`: the table's or upload's,
    /// for what the compiler wrote for one.
    fn written(&self, def: DefId) -> DefId {
        let hir = self.hirs[def.unit];
        let id = DeclId(def.decl);
        let table = hir.generated.get(&id).map(|g| g.table);
        let upload = hir.generated_uploads.get(&id).map(|g| g.upload);
        match table.or(upload) {
            Some(by) => DefId { decl: by.0, ..def },
            None => def,
        }
    }

    /// Where what is found is declared: its file, and its name there.
    pub fn definition(&self, found: &Found) -> (usize, Span) {
        match &found.meaning {
            Meaning::Declared(def) => {
                let def = self.written(*def);
                (def.unit, self.decl(def).2.name_span.clone())
            }
            Meaning::Part(def, name) => {
                let by = self.written(*def);
                let (_, _, decl) = self.decl(by);
                let fields = decl.fields.iter().flatten().map(|f| (&f.span, &f.name));
                let cases = decl.variants.iter().flatten().map(|c| (&c.span, &c.name));
                let part = fields.chain(cases).find(|(_, own)| *own == name);
                let at = part.map(|(span, _)| span.start..span.start + name.len());
                (by.unit, at.unwrap_or_else(|| decl.name_span.clone()))
            }
            Meaning::Module(unit) => {
                let module = self.hirs[*unit].modules.iter().next();
                let at = module.and_then(|(_, m, span)| named(self.text(*unit), span, &m.name));
                (*unit, at.unwrap_or(0..0))
            }
            Meaning::Local(id, binder) => {
                let at = self.bound(found.unit, *id, *binder, self.text(found.unit));
                (found.unit, at.unwrap_or_else(|| found.at.clone()))
            }
        }
    }

    /// Where a binding's name is written. Some bindings are known by the node
    /// that makes them, and their name is looked for in it.
    fn bound(&self, unit: usize, id: DeclId, binder: Binder, text: &str) -> Option<Span> {
        let hir = self.hirs[unit];
        let decl = hir.decl(id);
        let body = hir.body(decl.terms_body()?);
        match binder {
            Binder::Param(i) => {
                let param = decl.params.get(i)?;
                Some(param.span.start..param.span.start + param.name.len())
            }
            Binder::Pattern(pattern) => Some(body.pat_span(pattern)),
            Binder::Each(node) => match body.node(node) {
                Node::Block { each, .. } => each.as_ref().map(|each| each.binder_span.clone()),
                _ => None,
            },
            Binder::Arm(node, i) => match body.node(node) {
                Node::Branch { arm: Some(arm), .. } => {
                    named(text, &body.node_span(node), arm.bindings.get(i)?)
                }
                _ => None,
            },
            Binder::Term(root, i) => {
                let (_, root) = decl.term_roots().nth(root)?;
                root.binders.get(i).map(|(_, span)| span.clone())
            }
            Binder::Outer(i) => {
                let types = Types::of_decl(self.sigs, hir, id, body);
                let (around, binder) = types.lexical().outer_bindings().nth(i as usize)?;
                self.bound(unit, around, binder, text)
            }
            Binder::Stream(node) => match body.node(node) {
                Node::Element { attrs, .. } => {
                    let by = attrs.iter().find(|a| a.name == "as")?;
                    let AttrValue::Expr(e) = by.value else {
                        return None;
                    };
                    Some(body.expr_span(e))
                }
                _ => None,
            },
            Binder::Use(e) => match body.expr(e) {
                Expr::Keyword { modifiers, .. } => {
                    let start = body.expr_span(e).start + "use".len();
                    named(text, &(start..body.expr_span(e).end), modifiers.first()?)
                }
                _ => None,
            },
            Binder::Clause(e, i) => match body.expr(e) {
                Expr::Call { args, .. } => args.get(i).map(|arg| body.expr_span(arg.value)),
                _ => None,
            },
        }
    }

    /// What is shown over a name, as Pleris writes it: a declaration's head
    /// with the effects it performs, or a value's type.
    pub fn said(&self, found: &Found) -> Option<String> {
        match &found.meaning {
            Meaning::Module(unit) => {
                let module = self.hirs[*unit].modules.iter().next();
                module.map(|(_, module, _)| format!("module {}", module.name))
            }
            Meaning::Part(def, name) => {
                let (_, _, decl) = self.decl(*def);
                let field = decl.fields.iter().flatten().find(|f| f.name == *name);
                if let Some(field) = field {
                    // What it holds here, where its type says less.
                    let read = found
                        .read
                        .and_then(|(id, e)| self.type_of(found.unit, id, e));
                    let declared = field.ty.as_ref().map(|ty| ty.written());
                    let ty = read.filter(|_| !decl.type_params.is_empty()).or(declared)?;
                    return Some(format!("{}.{name}: {ty}", decl.name));
                }
                let case = decl.variants.iter().flatten().find(|c| c.name == *name)?;
                let holds: Vec<String> = case.fields.iter().map(|ty| ty.written()).collect();
                Some(match holds.is_empty() {
                    true => format!("{}.{name}", decl.name),
                    false => format!("{}.{name}({})", decl.name, holds.join(", ")),
                })
            }
            Meaning::Local(id, binder) => {
                let hir = self.hirs[found.unit];
                let body = hir.body(hir.decl(*id).terms_body()?);
                let types = Types::of_decl(self.sigs, hir, *id, body);
                let declared = match binder {
                    Binder::Param(i) => hir.decl(*id).params.get(*i),
                    _ => None,
                };
                let declared = declared.and_then(|p| p.ty.as_ref()).map(|ty| ty.written());
                let bound = types.binding(*binder).map(|ty| ty.to_string());
                // Any place that reads it says what it is as well as another.
                let reads = || {
                    let mut reads = body.exprs().map(|(e, _, _)| e);
                    reads.find_map(|e| {
                        let same = types.lexical().binder(e) == Some(*binder);
                        same.then(|| types.of(body, e)).flatten()
                    })
                };
                let ty = declared
                    .or(bound)
                    .or_else(|| reads().map(|ty| ty.to_string()))?;
                let name = self.text(found.unit).get(found.at.clone())?;
                Some(format!("{name}: {ty}"))
            }
            Meaning::Declared(def) => self.head(*def),
        }
    }

    fn type_of(&self, unit: usize, id: DeclId, e: ExprId) -> Option<String> {
        let hir = self.hirs[unit];
        let body = hir.body(hir.decl(id).terms_body()?);
        let types = Types::of_decl(self.sigs, hir, id, body);
        types.of(body, e).map(|ty| ty.to_string())
    }

    /// A declaration's head, as Pleris writes it.
    fn head(&self, def: DefId) -> Option<String> {
        let (hir, id, decl) = self.decl(def);
        let kind = word_of_kind(decl)?;
        let public = decl.visibility.as_ref().map(|v| format!("{v} "));
        let mut out = format!("{}{kind} {}", public.unwrap_or_default(), decl.name);
        if !decl.type_params.is_empty() {
            out += &format!("<{}>", decl.type_params.join(", "));
        }
        let typed = |name: &str, ty: &Option<pw_core::hir::DeclaredType>| match ty {
            Some(ty) => format!("{name}: {}", ty.written()),
            None => name.to_string(),
        };
        let is_called = matches!(
            decl.kind,
            DeclKind::Fn
                | DeclKind::Query
                | DeclKind::Command
                | DeclKind::Subscription
                | DeclKind::Resource
                | DeclKind::Materialize
                | DeclKind::Task
        );
        if is_called || !decl.params.is_empty() {
            let params: Vec<String> = decl.params.iter().map(|p| typed(&p.name, &p.ty)).collect();
            out += &format!("({})", params.join(", "));
        }
        match decl.kind {
            DeclKind::Let | DeclKind::Signal => {
                out += &decl
                    .ret
                    .as_ref()
                    .map(|ty| format!(": {}", ty.written()))
                    .unwrap_or_default();
            }
            DeclKind::Opaque => {
                out += &decl
                    .opaque_of
                    .as_ref()
                    .map(|ty| format!(" = {}", ty.written()))
                    .unwrap_or_default();
            }
            DeclKind::Type => {
                let fields: Option<Vec<String>> = decl
                    .fields
                    .as_ref()
                    .map(|fields| fields.iter().map(|f| typed(&f.name, &f.ty)).collect());
                let cases = decl.variants.iter().flatten().map(|case| {
                    let holds: Vec<String> = case.fields.iter().map(|ty| ty.written()).collect();
                    match holds.is_empty() {
                        true => format!("\n    | {}", case.name),
                        false => format!("\n    | {}({})", case.name, holds.join(", ")),
                    }
                });
                let cases: String = cases.collect();
                match fields {
                    Some(fields) => {
                        out += &format!(" = {} {{ {} }}", decl.name, fields.join(", "));
                    }
                    None if !cases.is_empty() => out += &format!(" ={cases}"),
                    None => {}
                }
            }
            DeclKind::Table | DeclKind::Source | DeclKind::Upload => {
                for policy in &decl.policies {
                    out += &format!("\n    {} {}", policy.name, policy.value);
                }
            }
            _ => {
                let answers = decl.ret.as_ref().map(|ty| format!(" -> {}", ty.written()));
                out += &answers.unwrap_or_default();
                let mut inference = Inference::new(self.sigs, self.sigs.workspace());
                inference.run(self.hirs);
                let effects = inference.effective_effects(def.unit, hir, id);
                if is_called || !effects.is_empty() {
                    out += &match effects.is_empty() {
                        true => " !{}".to_string(),
                        false => format!(" !{{ {} }}", effects.join(", ")),
                    };
                }
            }
        }
        let by = self.written(def);
        if by != def {
            let (_, _, by) = self.decl(by);
            let kind = word_of_kind(by).unwrap_or_default();
            out += &format!("\n// written for {kind} {}", by.name);
        }
        Some(out)
    }
}

/// The dotted path `at` is part of, within `span`.
fn path_around(text: &str, span: &Span, at: &Span) -> Span {
    let part = |c: char| c.is_alphanumeric() || c == '_' || c == '.';
    let start = text[span.start..at.start].trim_end_matches(part).len() + span.start;
    let after = &text[at.end..span.end];
    start..at.end + (after.len() - after.trim_start_matches(part).len())
}
