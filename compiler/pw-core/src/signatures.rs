//! Resolved library signatures: one semantic authority for every consumer.
//!
//! Written annotations remain in HIR as source provenance. A signature contains
//! their resolved identities, or the reason resolution failed, never a second
//! head/argument spelling. Missing and invalid annotations are distinct states.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::hir::{Decl, DeclKind, DeclaredType, Hir, Span};
use crate::privacy::{Label, Restriction};
use crate::resolve::{DefId, Namespace, Resolution, Workspace};
use crate::resolved::{
    self, Builtin, Primitive, ResolvedType, StableDeclId, StableTypeId, TypeResolution,
};
use crate::values::Ty;

/// Closed set of constructors provided by the selected platform module.
#[derive(Debug, Clone, Copy)]
pub enum PrivacyQualifier {
    Secret,
    Session,
    User,
    Organization,
}

/// **The effect of emitting an event** (ADR-0208): it is written to the
/// outbox with the command's writes, and sent if and only if they commit.
pub const OUTBOX_WRITE: &str = "outbox.write";

/// **What a `schedule` or an `unschedule` performs** (the scheduled-commands
/// track): a run of a command the clock invokes, written with its command's
/// writes.
pub const CLOCK_SCHEDULE: &str = "clock.schedule";

#[derive(Debug, Clone)]
pub struct Signature {
    pub path: String,
    pub definition: DefId,
    pub effects: Vec<String>,
    pub label: Label,
    /// No annotation is not the same as an annotation which did not resolve.
    pub returns: Option<TypeResolution>,
    pub params: Vec<Option<TypeResolution>>,
    /// Each parameter's name, in order, for a named argument (ADR-0081).
    /// Empty where a parameter has none: a field read as a member takes its
    /// receiver unnamed.
    pub names: Vec<String>,
}

impl Signature {
    /// Is this a record's field, read as a member, and no function?
    pub fn is_field(&self) -> bool {
        matches!(self.names.as_slice(), [n] if n.is_empty())
    }
}

/// Why a call's named arguments do not arrange (ADR-0081).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ArgFault {
    /// `f(z = 1)`, where `f` has no parameter `z`.
    Unknown(String),
    /// `f(1, a = 2)`, where the first parameter is `a`: given twice.
    Twice(String),
    /// `f(a = 1, 2)`: a positional argument after a named one.
    AfterNamed,
}

/// **Which parameter each written argument is given to** (ADR-0081).
///
/// `leading` parameters are taken first, by a method call's receiver or a
/// piped value. Positional arguments fill the parameters after them in
/// order, and a named one the parameter of its name. `Ok(v)`: `v[k]` is the
/// parameter the `k`th written argument binds. Until 2026-09-26 nothing
/// arranged them: the checker left a named argument's type undecided, and the
/// backend passed arguments in written order, so `g(b = 1, a = 10)` computed
/// `g(1, 10)`.
pub fn arrange(
    names: &[String],
    leading: usize,
    written: &[Option<&str>],
) -> Result<Vec<usize>, ArgFault> {
    let mut taken: Vec<bool> = vec![false; names.len().max(leading + written.len())];
    for t in taken.iter_mut().take(leading) {
        *t = true;
    }
    let mut next = leading;
    let mut named = false;
    let mut out = Vec::with_capacity(written.len());
    for w in written {
        let i = match w {
            None if named => return Err(ArgFault::AfterNamed),
            None => {
                next += 1;
                next - 1
            }
            Some(n) => {
                named = true;
                names
                    .iter()
                    .position(|p| p == n)
                    .ok_or_else(|| ArgFault::Unknown(n.to_string()))?
            }
        };
        if std::mem::replace(&mut taken[i], true) {
            return Err(ArgFault::Twice(names.get(i).cloned().unwrap_or_default()));
        }
        out.push(i);
    }
    Ok(out)
}

impl Signature {
    pub fn capabilities(&self) -> Vec<String> {
        self.effects
            .iter()
            .map(|e| e.split('.').next().unwrap_or(e).to_string())
            .collect()
    }

    pub fn result(&self) -> Option<&ResolvedType> {
        self.returns.as_ref().and_then(TypeResolution::resolved)
    }
}

/// A member lookup asks for the constructor's declared member set. It does not
/// equate two instantiated types; full value compatibility uses `same_as`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Receiver {
    Nominal(DefId),
    Builtin(Builtin),
    Primitive(Primitive),
}

fn receiver(ty: &ResolvedType) -> Option<Receiver> {
    ty.def_id()
        .map(Receiver::Nominal)
        .or_else(|| ty.as_builtin().map(Receiver::Builtin))
        .or_else(|| ty.as_primitive().map(Receiver::Primitive))
}

/// **Facts about one type declaration**, for an identity resolution already
/// established. Never a way to find one: there is no by-name entry point.
///
/// Added 2026-09-24 for the value relations (E9-V1). A construction is a call
/// whose callee is a type, and checking it needs what the declaration says the
/// construction takes.
#[derive(Debug, Clone, Default)]
pub struct TypeDecl {
    /// `type Cart = Cart { lines: .., total: .. }`: its fields, in declaration
    /// order, each resolved from where the declaration is written.
    pub record: Option<Vec<(String, TypeResolution)>>,
    /// `opaque type PositiveInt = Int`: what `PositiveInt(1)` is built from.
    pub representation: Option<TypeResolution>,
    /// `where value >= 1`: what every value of the opaque type holds
    /// (ADR-0179).
    pub invariant: Option<crate::hir::Invariant>,
    /// `type Shape = | Circle(Int) | Empty`: each case, in declaration order,
    /// with its payload's fields, each resolved from where the declaration is
    /// written (ADR-0059). A case is found by its position here, which is its
    /// discriminant.
    pub variants: Option<Vec<(String, Vec<TypeResolution>)>>,
}

#[derive(Debug, Default)]
pub struct Signatures {
    by_path: BTreeMap<String, Signature>,
    by_def: BTreeMap<DefId, Signature>,
    /// **Each member, by its receiver's type and its name** (ADR-0254): every
    /// declaration of one, a record's field or a term whose first parameter
    /// is the receiver. Until ADR-0254 one per key, and a second declaration
    /// replaced the first: `h.destroy()` named whichever `destroy(MapHandle)`
    /// was registered last, `VendorSdk.destroy` in a module that imports only
    /// `Maps`.
    by_member: BTreeMap<(Receiver, String), Vec<Signature>>,
    types: BTreeMap<DefId, TypeDecl>,
    /// [`Signatures::unheld_parameters`].
    unheld: BTreeSet<(DefId, u32)>,
    /// Each function with no body ([`Signatures::is_host`]).
    host: BTreeSet<DefId>,
    /// Immutable resolver snapshot, mechanically copied from the checked set.
    workspace: Workspace,
    /// Stable declaration paths are a projection of DefId, not a name lookup.
    paths: BTreeMap<DefId, String>,
    /// What each declaration is: a clause names a declaration of its kind
    /// (ADR-0088).
    kinds: BTreeMap<DefId, DeclKind>,
    /// **Each module signal's type** (ADR-0144), resolved where it is
    /// declared: what a body it is provided to reads and writes.
    signal_types: BTreeMap<DefId, TypeResolution>,
    /// **The module signals the device keeps** (track `device-store`,
    /// ADR-0366): a read of one is the device's (`labels.rs`).
    device: BTreeSet<DefId>,
    /// **Each body the value relations' typer has solved for `infer.rs`**
    /// (ADR-0351, the generic-effects track), so a check solves each body
    /// once: every analysis builds its own `infer::Types`, and solving the
    /// body for each doubled the checker's time (the store, 2026-10-16: 2770
    /// solves of 262 bodies). A cell, because the signatures are what every
    /// analysis already shares, by reference.
    solved: std::cell::RefCell<BTreeMap<SolvedKey, std::rc::Rc<crate::values::SolvedBody>>>,
}

/// **Which body a solve is of** (ADR-0351): its unit, its declaration, where
/// it is in memory and its root, and whether it was solved inside the
/// declaration it is nested in, which types the bindings around it.
pub(crate) type SolvedKey = (usize, crate::hir::DeclId, usize, crate::hir::ExprId, bool);

impl Signatures {
    pub fn build(workspace: &Workspace, units: &[&Hir]) -> Signatures {
        let mut out = Signatures {
            workspace: workspace.clone(),
            ..Signatures::default()
        };
        for m in &workspace.modules {
            let Some(hir) = units.get(m.unit) else {
                continue;
            };
            for (id, decl) in hir.all_decls() {
                let def = DefId {
                    unit: m.unit,
                    decl: id.0,
                };
                let path = if m.name.is_empty() {
                    decl.name.clone()
                } else {
                    format!("{}.{}", m.name, decl.name)
                };
                out.paths.insert(def, path);
                out.kinds.insert(def, decl.kind);
                if crate::device_store::is_kept(decl) {
                    out.device.insert(def);
                }
                // Before any signature is labelled: what an opaque type is made
                // of is what its values are ([`Signatures::label`]).
                if decl.kind == DeclKind::Opaque
                    && let Some(rep) = &decl.opaque_of
                {
                    // A tree since 2026-09-25 (ADR-0054). It was a spelling,
                    // and a generic one, `List<String>`, was Blocked, so its
                    // `.value` was refused as a member it did not have.
                    let representation = resolved::resolve(
                        workspace,
                        m.unit,
                        Some(def),
                        &decl.type_params,
                        rep,
                        decl.name_span.clone(),
                    );
                    let facts = out.types.entry(def).or_default();
                    facts.representation = Some(representation);
                    facts.invariant = decl.invariant.clone();
                }
                if decl.kind == DeclKind::Signal
                    && let Some(written) = &decl.ret
                {
                    out.signal_types.insert(
                        def,
                        resolved::resolve(
                            workspace,
                            m.unit,
                            Some(def),
                            &[],
                            written,
                            decl.name_span.clone(),
                        ),
                    );
                }
            }
        }
        for m in &workspace.modules {
            let Some(hir) = units.get(m.unit) else {
                continue;
            };
            for (id, decl) in hir.all_decls() {
                let def = DefId {
                    unit: m.unit,
                    decl: id.0,
                };
                if decl.kind == DeclKind::Type
                    && let Some(cases) = &decl.variants
                {
                    let variants = cases
                        .iter()
                        .map(|case| {
                            let fields = case
                                .fields
                                .iter()
                                .map(|written| {
                                    resolved::resolve(
                                        workspace,
                                        m.unit,
                                        Some(def),
                                        &decl.type_params,
                                        written,
                                        case.span.clone(),
                                    )
                                })
                                .collect();
                            (case.name.clone(), fields)
                        })
                        .collect();
                    out.types.entry(def).or_default().variants = Some(variants);
                }
                if decl.kind == DeclKind::Type
                    && let Some(fields) = &decl.fields
                {
                    let record: Vec<(String, TypeResolution)> = fields
                        .iter()
                        .map(|field| {
                            let resolution = match &field.ty {
                                Some(written) => resolved::resolve(
                                    workspace,
                                    m.unit,
                                    Some(def),
                                    &decl.type_params,
                                    written,
                                    field.span.clone(),
                                ),
                                None => TypeResolution::Blocked {
                                    why: format!("the field `{}` has no written type", field.name),
                                },
                            };
                            (field.name.clone(), resolution)
                        })
                        .collect();
                    out.types.entry(def).or_default().record = Some(record);
                    // The declaration applied to its own parameters: `Box<T>`,
                    // not `Box`. Resolution checks a declared constructor's
                    // arity, so the bare name is not a type here.
                    let nominal = DeclaredType::new(
                        decl.name.clone(),
                        decl.type_params
                            .iter()
                            .map(|p| DeclaredType::new(p.clone(), Vec::new()))
                            .collect(),
                    );
                    let recv = resolved::resolve(
                        workspace,
                        m.unit,
                        Some(def),
                        &decl.type_params,
                        &nominal,
                        decl.name_span.clone(),
                    );
                    for field in fields {
                        let Some(written) = &field.ty else { continue };
                        let result = resolved::resolve(
                            workspace,
                            m.unit,
                            Some(def),
                            &decl.type_params,
                            written,
                            field.span.clone(),
                        );
                        let label = result.resolved().map(|t| out.label(t)).unwrap_or_default();
                        if let Some(key) = recv.resolved().and_then(receiver) {
                            out.by_member
                                .entry((key, field.name.clone()))
                                .or_default()
                                .push(Signature {
                                    path: format!("{}.{}", out.paths[&def], field.name),
                                    definition: def,
                                    effects: vec![],
                                    label,
                                    returns: Some(result),
                                    params: vec![Some(recv.clone())],
                                    names: vec![String::new()],
                                });
                        }
                    }
                }
                if !matches!(
                    decl.kind,
                    DeclKind::Fn
                        | DeclKind::Query
                        | DeclKind::Command
                        | DeclKind::Subscription
                        | DeclKind::Resource
                        | DeclKind::Task
                        | DeclKind::View
                        | DeclKind::Component
                        | DeclKind::Page
                        | DeclKind::Layout
                        | DeclKind::Materialize
                        // An event's values are declared like parameters, and
                        // `emits` gives them (ADR-0088). It is in no term's
                        // namespace, so nothing calls it.
                        | DeclKind::Event
                        // So are a predicate's, which `requires` gives
                        // (ADR-0302); nothing calls it either.
                        | DeclKind::Predicate
                ) {
                    continue;
                }
                let mut sig = out.signature_of(def, decl);
                // Emitting an event writes it to the outbox, with the
                // command's writes (ADR-0208).
                if decl.kind == DeclKind::Event {
                    sig.effects = vec![OUTBOX_WRITE.to_string()];
                }
                if Namespace::of(decl.kind) == Some(Namespace::Term) {
                    if let Some(key) = sig
                        .params
                        .first()
                        .and_then(Option::as_ref)
                        .and_then(TypeResolution::resolved)
                        .and_then(receiver)
                    {
                        out.by_member
                            .entry((key, decl.name.clone()))
                            .or_default()
                            .push(sig.clone());
                    }
                    out.by_path.insert(sig.path.clone(), sig.clone());
                }
                // UI declarations need interfaces too, but are not term-callable.
                out.by_def.insert(def, sig);
                if decl.kind == DeclKind::Fn && decl.body.is_none() {
                    out.host.insert(def);
                }
            }
        }
        out.unheld = out.unheld_parameters();
        out
    }

    pub fn workspace(&self) -> &Workspace {
        &self.workspace
    }

    /// **The body `key` names, as the value relations' typer solves it**
    /// (ADR-0351): `solve`'s answer the first time it is asked, and the same
    /// answer after. The typer reads no `infer::Types`, so a solve never asks
    /// for another while this one is open.
    pub(crate) fn solved(
        &self,
        key: SolvedKey,
        solve: impl FnOnce() -> crate::values::SolvedBody,
    ) -> std::rc::Rc<crate::values::SolvedBody> {
        if let Some(found) = self.solved.borrow().get(&key) {
            return found.clone();
        }
        let found = std::rc::Rc::new(solve());
        self.solved.borrow_mut().insert(key, found.clone());
        found
    }

    pub fn unit_of(&self, module: Option<&str>) -> Option<usize> {
        let name = module.unwrap_or_default();
        self.workspace
            .modules
            .iter()
            .find(|m| m.name == name)
            .map(|m| m.unit)
    }

    fn signature_of(&self, def: DefId, decl: &Decl) -> Signature {
        let resolve = |ty: &DeclaredType, span: Span| {
            resolved::resolve(
                &self.workspace,
                def.unit,
                Some(def),
                &decl.type_params,
                ty,
                span,
            )
        };
        let returns = decl
            .ret
            .as_ref()
            .map(|t| resolve(t, decl.name_span.clone()));
        Signature {
            path: self
                .paths
                .get(&def)
                .cloned()
                .unwrap_or_else(|| decl.name.clone()),
            definition: def,
            effects: decl
                .declared_effects
                .as_deref()
                .unwrap_or_default()
                .iter()
                .map(|e| e.written.clone())
                .collect(),
            label: returns
                .as_ref()
                .and_then(TypeResolution::resolved)
                .map(|t| self.label(t))
                .unwrap_or_default(),
            returns,
            params: decl
                .params
                .iter()
                .map(|p| p.ty.as_ref().map(|t| resolve(t, p.span.clone())))
                .collect(),
            names: decl.params.iter().map(|p| p.name.clone()).collect(),
        }
    }

    pub fn resolve_type(
        &self,
        module: Option<&str>,
        decl: &Decl,
        ty: &DeclaredType,
        span: Span,
    ) -> TypeResolution {
        let Some(unit) = self.unit_of(module) else {
            return TypeResolution::Blocked {
                why: "the annotation's declaring module is unavailable".into(),
            };
        };
        let binder = Namespace::of(decl.kind).and_then(|ns| {
            match self.workspace.resolve_in(unit, ns, &decl.name) {
                Resolution::Local(def) | Resolution::Imported { def, .. } => Some(def),
                _ => None,
            }
        });
        resolved::resolve(&self.workspace, unit, binder, &decl.type_params, ty, span)
    }

    /// Language bindings such as the implicit UI receiver and event protocol
    /// name a defining module explicitly. This is not ambient application lookup.
    pub fn language_type(&self, module: &str, name: &str) -> Option<ResolvedType> {
        let unit = self.unit_of(Some(module))?;
        resolved::resolve(
            &self.workspace,
            unit,
            None,
            &[],
            &DeclaredType::new(name, vec![]),
            0..0,
        )
        .resolved()
        .cloned()
    }

    pub fn by_path(&self, path: &str) -> Option<&Signature> {
        self.by_path.get(path)
    }

    /// What a type declaration says about itself, by its identity.
    pub fn type_decl(&self, def: DefId) -> Option<&TypeDecl> {
        self.types.get(&def)
    }

    /// The qualified path of a declaration, for a diagnostic. A projection of
    /// the identity, never a way to reach one.
    pub fn path_of(&self, def: DefId) -> Option<&str> {
        self.paths.get(&def).map(String::as_str)
    }
    pub fn by_def(&self, def: DefId) -> Option<&Signature> {
        self.by_def.get(&def)
    }

    /// A callable member evaluated as a property takes only its receiver.
    /// Structural record fields have synthetic signatures and are not calls.
    /// Shared by value typing and the invocation graph (ADR-0351).
    pub(crate) fn property_receiver<'s>(&self, sig: &'s Signature) -> Option<&'s ResolvedType> {
        self.by_def(sig.definition)?;
        let [Some(TypeResolution::Resolved(receiver))] = sig.params.as_slice() else {
            return None;
        };
        Some(receiver)
    }

    /// What kind of declaration `def` is.
    pub fn kind_of(&self, def: DefId) -> Option<DeclKind> {
        self.kinds.get(&def).copied()
    }

    /// **The type a module signal declares** (ADR-0144), by its identity.
    pub fn signal_type(&self, def: DefId) -> Option<&TypeResolution> {
        self.signal_types.get(&def)
    }

    /// **Is `def` a module signal the device keeps?** (track
    /// `device-store`, ADR-0366).
    pub fn kept_by_the_device(&self, def: DefId) -> bool {
        self.device.contains(&def)
    }

    /// **The label a module's signal named `name` brings, read in `module`**:
    /// `Device` for one the device keeps, and nothing for any other, which
    /// holds what a page or view provides (track `device-store`).
    pub fn signal_label(&self, module: Option<&str>, name: &str) -> Option<Label> {
        // The declaration supplies privacy through either spelling.
        self.kept_label(self.signal_named(self.unit_of(module)?, name)?)
    }

    /// The device's label, for a signal it keeps (ADR-0366).
    pub(crate) fn kept_label(&self, signal: DefId) -> Option<Label> {
        self.device.contains(&signal).then(Label::device)
    }

    /// A module signal's canonical declaration, through a selective import or
    /// a visible module path. Callers first exclude lexical receiver paths.
    pub(crate) fn signal_named(&self, unit: usize, name: &str) -> Option<DefId> {
        let found = if name.contains('.') {
            self.workspace.resolve_path_in(unit, Namespace::Term, name)
        } else {
            self.workspace.resolve_in(unit, Namespace::Term, name)
        };
        match found {
            Resolution::Local(def) | Resolution::Imported { def, .. }
                if self.kind_of(def) == Some(DeclKind::Signal) =>
            {
                Some(def)
            }
            _ => None,
        }
    }

    pub fn in_module(&self, module: Option<&str>, path: &str) -> Option<&Signature> {
        let unit = self.unit_of(module)?;
        let found = if path.contains('.') {
            self.workspace.resolve_path_in(unit, Namespace::Term, path)
        } else {
            self.workspace.resolve_in(unit, Namespace::Term, path)
        };
        match found {
            Resolution::Local(def) | Resolution::Imported { def, .. } => self.by_def(def),
            _ => None,
        }
    }

    /// The member `name` of a value of type `ty`, where no module asks: the
    /// one declaration, or the one of several a module needs no import to
    /// see (a field, or a term beside its type). Several are none: never
    /// one chosen by the order they were registered in (ADR-0254).
    pub fn member_of(&self, ty: &ResolvedType, name: &str) -> Option<&Signature> {
        self.member_by_in(None, receiver(ty)?, name)
    }

    /// The same lookup, from a receiver's constructor alone. For a value
    /// relation holding a partly inferred type: `List<?>` still has `List`'s
    /// members, and which one is meant does not depend on the hole.
    pub fn member_by(&self, receiver: Receiver, name: &str) -> Option<&Signature> {
        self.member_by_in(None, receiver, name)
    }

    /// The module a unit declares, by name.
    pub fn module_name(&self, unit: usize) -> Option<&str> {
        self.workspace.module_of(unit).map(|m| m.name.as_str())
    }

    /// **The member `name` of a value of type `ty`, as the declaration `from` sees it**
    /// (ADR-0254). See [`Signatures::member_by_in`].
    pub fn member_in(
        &self,
        from: Option<DefId>,
        ty: &ResolvedType,
        name: &str,
    ) -> Option<&Signature> {
        self.member_by_in(from, receiver(ty)?, name)
    }

    /// Every member `name` of a `receiver` that could be named where `from` is: not a function
    /// that is written inside another declaration, unless `from` is that one or is inside it
    /// (ADR-0066). Until 2027-01-01 `x.bump` ran a `bump` that no name outside `outer` means.
    fn members_named(
        &self,
        from: Option<DefId>,
        receiver: Receiver,
        name: &str,
    ) -> Vec<&Signature> {
        let inside = |def: &DefId| self.workspace.module_of(def.unit)?.inside.get(def).copied();
        let named = |s: &&Signature| {
            inside(&s.definition).is_none_or(|around| {
                std::iter::successors(from, inside).any(|within| within == around)
            })
        };
        let all = self.by_member.get(&(receiver, name.to_string()));
        all.into_iter().flatten().filter(named).collect()
    }

    /// **The member `name` of a `receiver`, as the declaration `from` sees it** (ADR-0254):
    /// the one declaration of it; or, of several, the one its module sees,
    /// [`Signatures::sees`]; and none where it sees several or none of them,
    /// which [`Signatures::member_choices`] names.
    pub fn member_by_in(
        &self,
        from: Option<DefId>,
        receiver: Receiver,
        name: &str,
    ) -> Option<&Signature> {
        match self.members_named(from, receiver, name).as_slice() {
            [one] => Some(one),
            several => {
                let mut seen =
                    (several.iter().copied()).filter(|s| self.sees(from, receiver, name, s));
                match (seen.next(), seen.next()) {
                    (Some(one), None) => Some(one),
                    _ => None,
                }
            }
        }
    }

    /// **The declarations a member of `receiver` named `name` could mean,
    /// where `module` cannot tell which** (ADR-0254): of several, the ones
    /// it sees, or every one where it sees none. Empty where it names one, or
    /// none at all.
    pub fn member_choices(
        &self,
        from: Option<DefId>,
        receiver: Receiver,
        name: &str,
    ) -> Vec<String> {
        let all = self.members_named(from, receiver, name);
        if all.len() < 2 {
            return Vec::new();
        }
        let seen: Vec<String> = all
            .iter()
            .filter(|s| self.sees(from, receiver, name, s))
            .map(|s| s.path.clone())
            .collect();
        match seen.len() {
            1 => Vec::new(),
            0 => all.iter().map(|s| s.path.clone()).collect(),
            _ => seen,
        }
    }

    /// [`Signatures::member_choices`], from a value's type.
    pub fn member_choices_of(
        &self,
        from: Option<DefId>,
        ty: &ResolvedType,
        name: &str,
    ) -> Vec<String> {
        receiver(ty)
            .map(|r| self.member_choices(from, r, name))
            .unwrap_or_default()
    }

    /// **Does the module of `from` see the member `s` of `receiver`** (ADR-0254)? What is
    /// declared beside the receiver's type is its type's, a field and a term
    /// alike; any other term is seen where its module is that one, or one
    /// it imports, whole or by the term's name, as a name resolves
    /// (PW0021).
    fn sees(&self, from: Option<DefId>, receiver: Receiver, name: &str, s: &Signature) -> bool {
        if let Receiver::Nominal(t) = receiver
            && t.unit == s.definition.unit
        {
            return true;
        }
        let module = |def: DefId| self.workspace.module_of(def.unit);
        let (Some(here), Some(its)) = (from.and_then(module), module(s.definition)) else {
            return false;
        };
        here.name == its.name
            || here.imports.iter().any(|i| {
                i.module == its.name && (i.names.is_empty() || i.names.iter().any(|n| n == name))
            })
    }

    pub fn iter(&self) -> impl Iterator<Item = (&String, &Signature)> {
        self.by_path.iter()
    }
    pub fn all_signatures(&self) -> impl Iterator<Item = &Signature> {
        self.by_def
            .values()
            .chain(self.by_member.values().flatten())
    }
    pub fn len(&self) -> usize {
        self.by_path.len()
    }
    pub fn is_empty(&self) -> bool {
        self.by_path.is_empty()
    }

    pub fn stable_type(&self, ty: &ResolvedType) -> Option<StableTypeId> {
        resolved::stable_with(ty, &|def| self.paths.get(&def).cloned())
    }

    /// Whether this is the selected platform's privacy constructor, by DefId.
    pub fn privacy_qualifier(&self, ty: &ResolvedType) -> Option<PrivacyQualifier> {
        self.privacy_kind(ty.def_id()?)
    }

    pub fn privacy_kind(&self, def: DefId) -> Option<PrivacyQualifier> {
        let module = self
            .workspace
            .modules
            .iter()
            .find(|m| m.name == "capability")?;
        [
            ("Secret", PrivacyQualifier::Secret),
            ("Session", PrivacyQualifier::Session),
            ("User", PrivacyQualifier::User),
            ("Organization", PrivacyQualifier::Organization),
        ]
        .into_iter()
        .find_map(|(name, kind)| {
            (module.defines.get(&(Namespace::Type, name.to_string())) == Some(&def)).then_some(kind)
        })
    }

    /// **What a value of type `ty` is, whoever reads it**: what its type says,
    /// what it is applied to, and what an opaque type is made of. A `Token`
    /// declared `opaque type Token = Secret<Payments>` is that secret under
    /// another name; until 2026-12-30 it was public.
    ///
    /// What a record holds is not here: `c.name` of a record with a secret
    /// beside it is no secret. [`Signatures::inside`] says that of a value
    /// given away whole.
    pub fn label(&self, ty: &ResolvedType) -> Label {
        self.told_by(&Ty::of(ty), false)
    }

    /// And what it is by its name alone, whatever an opaque type is made of.
    pub(crate) fn stated(&self, ty: &ResolvedType) -> Label {
        let mut label = Label::public();
        if let Some(qualifier) = self.privacy_qualifier(ty)
            && let Some(arg) = ty.args().first()
            && let Some(identity) = self.stable_type(arg)
        {
            label = restricted(qualifier, &identity);
        }
        let args = ty.args().iter();
        args.fold(label, |l, arg| l.join(&self.stated(arg)))
    }

    /// **What a value of type `ty` tells whoever is given all of it**: what it
    /// is, and what its fields, its cases' payloads and what those are made of
    /// are, at any depth. A function in it tells nothing: it is not called by
    /// being read. Nor does what the type is applied to and no value of it
    /// holds: a `type Ref<T> = Ref { id: String }` is its text, whatever `T`.
    pub fn inside(&self, ty: &ResolvedType) -> Label {
        self.inside_known(&Ty::of(ty))
    }

    /// And of what is known of a type: `Ok(c)` is a `Result` of a `Creds` or
    /// of something the program does not say, and a `Creds` is in it.
    pub(crate) fn inside_known(&self, ty: &Ty) -> Label {
        self.told_by(ty, true)
    }

    /// What `ty` is and is made of: all that is in a value of it where it is given
    /// `whole`, and else only what it is applied to and what an opaque type is.
    ///
    /// **Each part is read under what its type is applied to**: a `Scoped<SessionId>`
    /// whose field is a `Session<S>` has a `Session<SessionId>` in it. A type made of
    /// itself at another type has no end of those, so once much has been read each is
    /// read once more, as it is declared: what is then told of a `Session<S>` is that it
    /// is somebody's, and not whose.
    fn told_by(&self, ty: &Ty, whole: bool) -> Label {
        let mut told = Label::public();
        let (mut applied, mut declared) = (BTreeSet::new(), BTreeSet::new());
        let (mut next, mut read) = (vec![ty.clone()], 0);
        while let Some(ty) = next.pop() {
            read += size(&ty);
            let soon = read <= SOON;
            if let Ty::Nominal(def, args) = &ty {
                told = told.join(&self.qualified(*def, args));
                let first = if soon {
                    let of: Option<Vec<_>> = args.iter().map(|a| self.identity(a)).collect();
                    of.is_none_or(|of| applied.insert((*def, of)))
                } else {
                    declared.insert(*def)
                };
                // An opaque type is what it is made of. What a field or a case has in it
                // is in the value, and the value is not that.
                let parts = self.parts(*def).filter(|(name, _)| whole || name.is_none());
                let parts = parts.filter_map(|(_, part)| part.resolved().map(Ty::of));
                next.extend(parts.filter(|_| first).map(|part| match soon {
                    true => crate::values::substituted(&part, *def, args),
                    false => part,
                }));
            }
            match &ty {
                _ if whole => next.extend(self.held(&ty).cloned()),
                Ty::Builtin(_, args) | Ty::Nominal(_, args) => next.extend(args.iter().cloned()),
                _ => {}
            }
        }
        told
    }

    /// **Where in a value of type `ty` what `of` restricts is**: the names of
    /// the fields and the cases that lead to it, `inner.key`, the nearest
    /// first. None where it is what `ty` is made of or applied to, and none
    /// where it is not found soon: a type made of itself at another type has
    /// no end of parts, and one that gives another two of its own `T` doubles
    /// at each.
    pub(crate) fn found_in(&self, ty: &Ty, of: &Restriction) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut read = 0;
        let mut next = VecDeque::from([(ty.clone(), Vec::new())]);
        while let Some((ty, path)) = next.pop_front() {
            read += size(&ty);
            if read > SOON {
                break;
            }
            if self.identity(&ty).is_some_and(|ty| !seen.insert(ty)) {
                continue;
            }
            if let Ty::Nominal(def, args) = &ty {
                if self.qualified(*def, args).restrictions().any(|r| r == of) {
                    return path;
                }
                for (name, part) in self.parts(*def) {
                    if let Some(part) = part.resolved() {
                        let part = crate::values::substituted(&Ty::of(part), *def, args);
                        let path = path.iter().chain(name).cloned().collect();
                        next.push_back((part, path));
                    }
                }
            }
            // What a record or a case is applied to is in one of its parts.
            if !matches!(&ty, Ty::Nominal(def, _) if self.says_its_parts(*def)) {
                next.extend(self.held(&ty).map(|arg| (arg.clone(), path.clone())));
            }
        }
        Vec::new()
    }

    /// What a value of the platform's `Secret`, `Session`, `User` or
    /// `Organization` is, and nothing of any other type.
    fn qualified(&self, def: DefId, args: &[Ty]) -> Label {
        let Some(qualifier) = self.privacy_kind(def) else {
            return Label::public();
        };
        match args.first().and_then(|a| self.identity(a)) {
            Some(identity) => restricted(qualifier, &identity),
            // Of whom is not known, and that it is somebody's is.
            None => restricted(qualifier, &StableTypeId::Primitive("_".into())),
        }
    }

    fn identity(&self, ty: &Ty) -> Option<StableTypeId> {
        let args =
            |args: &[Ty]| -> Option<Vec<_>> { args.iter().map(|a| self.identity(a)).collect() };
        let path = |def: &DefId| self.paths.get(def).cloned();
        Some(match ty {
            Ty::Primitive(p) => StableTypeId::Primitive(p.name().into()),
            Ty::Builtin(b, of) => StableTypeId::Builtin {
                ctor: b.name().into(),
                args: args(of)?,
            },
            Ty::Nominal(def, of) => StableTypeId::Declared {
                path: path(def)?,
                args: args(of)?,
            },
            Ty::Parameter { binder, index } => StableTypeId::Parameter {
                binder: StableDeclId::new(path(binder)?),
                index: *index,
            },
            Ty::Var(_) | Ty::Unknown | Ty::Any => return None,
        })
    }

    /// Each part a value of the type `def` is made of, by the field or the
    /// case it is in.
    fn parts(&self, def: DefId) -> impl Iterator<Item = (Option<&String>, &TypeResolution)> {
        let declared = self.type_decl(def);
        let fields = declared.and_then(|t| t.record.as_ref());
        let cases = declared.and_then(|t| t.variants.as_ref());
        let fields = fields.into_iter().flatten().map(|(n, t)| (Some(n), t));
        let cases = cases.into_iter().flatten();
        fields
            .chain(cases.flat_map(|(n, ts)| ts.iter().map(move |t| (Some(n), t))))
            .chain(declared.and_then(|t| Some((None, t.representation.as_ref()?))))
    }

    /// **What `ty` is applied to, of which a value of it may hold one**: not
    /// what a function in it takes and gives, and not a `T` no part mentions.
    pub(crate) fn held<'t>(&self, ty: &'t Ty) -> impl Iterator<Item = &'t Ty> {
        let (args, def): (&[Ty], _) = match ty {
            Ty::Builtin(Builtin::Function, _) => (&[], None),
            Ty::Builtin(_, args) => (args, None),
            Ty::Nominal(def, args) => (args, Some(*def)),
            _ => (&[], None),
        };
        let held = move |i: usize| def.is_none_or(|d| self.holds(d, i));
        let args = args.iter().enumerate();
        args.filter_map(move |(i, a)| held(i).then_some(a))
    }

    /// May a value of the type `def` hold one of what it is applied to at
    /// `index`?
    pub(crate) fn holds(&self, def: DefId, index: usize) -> bool {
        !self.unheld.contains(&(def, index as u32))
    }

    /// Does `def` say what a value of it has in it: a record, or cases? An
    /// opaque type is made of something, and what stands for what is its
    /// module's to know: a `Stream<Post>` is a `String`, and gives `Post`s.
    fn says_its_parts(&self, def: DefId) -> bool {
        self.type_decl(def)
            .is_some_and(|t| t.record.is_some() || t.variants.is_some())
    }

    /// Each type parameter no value of its type holds one of, in whatever its
    /// parts are made of.
    fn unheld_parameters(&self) -> BTreeSet<(DefId, u32)> {
        let arity = |def: &DefId| self.workspace.type_arity(*def).unwrap_or(0) as u32;
        let of = |def: &DefId| (0..arity(def)).map(|i| (*def, i)).collect::<Vec<_>>();
        let made = self.types.keys().filter(|d| self.says_its_parts(**d));
        let mut unheld: BTreeSet<_> = made.flat_map(of).collect();
        fn holds(ty: &ResolvedType, of: (DefId, u32), unheld: &BTreeSet<(DefId, u32)>) -> bool {
            let held = |i: usize| {
                let def = ty.def_id();
                def.is_none_or(|d| !unheld.contains(&(d, i as u32)))
            };
            ty.parameter_binding() == Some(of)
                || ty.as_builtin() != Some(Builtin::Function)
                    && (ty.args().iter().enumerate()).any(|(i, a)| held(i) && holds(a, of, unheld))
        }
        loop {
            let found: Vec<_> = unheld
                .iter()
                .filter(|of| {
                    let mut parts = self.parts(of.0).map(|(_, t)| t.resolved());
                    parts.any(|t| t.is_none_or(|t| holds(t, **of, &unheld)))
                })
                .copied()
                .collect();
            if found.is_empty() {
                return unheld;
            }
            unheld.retain(|of| !found.contains(of));
        }
    }

    /// `t` as a resolved type, each declaration it names by its own name.
    /// Nothing for one with a hole, a value of any type, or a type parameter,
    /// none of which a resolved type holds.
    pub(crate) fn resolved(&self, t: &Ty, span: &Span) -> Option<ResolvedType> {
        let named = |def| {
            let path = self.path_of(def)?;
            Some(path.rsplit('.').next().unwrap_or(path).to_string())
        };
        ResolvedType::inferred(&t.key()?, &named, span)
    }

    /// Has `def` no body, so that what it does with what it is given is not
    /// written in the program: a `host` function.
    pub(crate) fn is_host(&self, def: DefId) -> bool {
        self.host.contains(&def)
    }
}

/// How many types are read, of all that a type is made of, before it is taken to have no
/// end of them.
const SOON: usize = 2_000;

/// How many types `ty` is written with.
fn size(ty: &Ty) -> usize {
    match ty {
        Ty::Builtin(_, args) | Ty::Nominal(_, args) => 1 + args.iter().map(size).sum::<usize>(),
        _ => 1,
    }
}

/// What a value somebody's is, by whose.
fn restricted(qualifier: PrivacyQualifier, identity: &StableTypeId) -> Label {
    // Preserve the legacy names of the selected platform's intrinsic
    // principals. Every other identity stays fully qualified.
    let key = match identity {
        StableTypeId::Declared { path, args }
            if args.is_empty()
                && matches!(
                    path.as_str(),
                    "capability.SessionId"
                        | "capability.UserId"
                        | "capability.OrganizationId"
                        | "capability.Payments"
                        | "capability.Signing"
                ) =>
        {
            path.trim_start_matches("capability.").to_string()
        }
        _ => format!("type:{}", identity),
    };
    Label::of(match qualifier {
        PrivacyQualifier::Secret => Restriction::Secret(key),
        PrivacyQualifier::Session => Restriction::Session(key),
        PrivacyQualifier::User => Restriction::User(key),
        PrivacyQualifier::Organization => Restriction::Organization(key),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::lower_file;
    use pw_syntax::parse_tree;

    fn build(sources: &[&str]) -> (Vec<Hir>, Signatures) {
        let owned: Vec<Hir> = sources
            .iter()
            .map(|s| lower_file(s, &parse_tree(s).green))
            .collect();
        let refs: Vec<&Hir> = owned.iter().collect();
        let ws = Workspace::build(&refs);
        let sigs = Signatures::build(&ws, &refs);
        (owned, sigs)
    }

    #[test]
    fn a_member_resolves_by_receiver_type_and_ambiguity_resolves_to_nothing() {
        let (_, sigs) = build(&[
            "module browser\n\n             opaque type ElementRef = String\n             fn offsetWidth(el: ElementRef) -> Float !{ layout.measure } { 0.0 }\n",
            "module other\n\n             opaque type Widget = String\n             fn offsetWidth(w: Widget) -> Float !{} { 0.0 }\n             fn only_here(w: Widget) -> Float !{ network.fetch } { 0.0 }\n",
        ]);

        // Each receiver gets its own member, with its own row.
        assert_eq!(
            sigs.member_of(
                &sigs
                    .language_type("browser", "ElementRef")
                    .expect("declared receiver"),
                "offsetWidth"
            )
            .expect("member")
            .effects,
            ["layout.measure"]
        );
        assert_eq!(
            sigs.member_of(
                &sigs
                    .language_type("other", "Widget")
                    .expect("declared receiver"),
                "offsetWidth"
            )
            .expect("member")
            .effects,
            Vec::<String>::new()
        );

        // A member that exists on exactly ONE type in the whole program is
        // still not reachable without knowing the receiver. That is the point:
        // the old fallback resolved this, so whether a check ran depended on no
        // other type ever declaring an `only_here`. Adding one elsewhere would
        // have silently switched the rule off.
        assert!(
            sigs.member_of(
                &sigs
                    .language_type("browser", "ElementRef")
                    .expect("declared receiver"),
                "only_here"
            )
            .is_none()
        );
        assert!(
            sigs.member_of(
                &sigs
                    .language_type("other", "Widget")
                    .expect("declared receiver"),
                "only_here"
            )
            .is_some()
        );
    }

    /// The fallback stays deleted.
    ///
    /// It is easy to reintroduce — "just resolve it when there's only one" is a
    /// reasonable-sounding sentence — and the failure it causes is silence, not
    /// a wrong answer, so nothing goes red when it comes back.
    #[test]
    fn there_is_no_by_name_member_lookup_in_the_compiler() {
        // Assembled at runtime so this test does not match its own source.
        let needles = [format!("unique{}member", "_"), format!("member(N{}", "one")];
        let src_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../");
        let mut offenders = Vec::new();
        let mut stack = vec![src_dir];
        while let Some(dir) = stack.pop() {
            for e in std::fs::read_dir(&dir).expect("compiler/") {
                let p = e.expect("entry").path();
                if p.is_dir() {
                    stack.push(p);
                    continue;
                }
                if p.extension().is_none_or(|x| x != "rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&p).expect("read");
                for (n, line) in text.lines().enumerate() {
                    // A doc comment may name the thing it explains why we do
                    // not do.
                    if line.trim_start().starts_with("//") {
                        continue;
                    }
                    if needles.iter().any(|needle| line.contains(needle)) {
                        offenders.push(format!("{}:{}", p.display(), n + 1));
                    }
                }
            }
        }
        assert!(
            offenders.is_empty(),
            "by-name member lookup is back — a correctness check would depend \
             on a name being unique across the program:\n  {}",
            offenders.join("\n  ")
        );
    }

    #[test]
    fn no_checker_carries_a_table_of_library_names() {
        // The E2C deletion gate, verbatim:
        //
        //   No privacy, placement, or effect checker contains a built-in
        //   mapping from library function names to labels, effects,
        //   capabilities, or worlds.
        //
        // Enforced, because a table is easy to reintroduce "just for this one
        // case" and impossible to notice afterwards.
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut offenders = Vec::new();

        for (file, banned) in [
            // The exact symbols that were deleted, plus the library names they
            // keyed off. `signatures.rs` itself may name types — it reads
            // declared return types — but no checker may name a FUNCTION.
            (
                "check.rs",
                &["introduced_restriction", "current_organization", "secrets."][..],
            ),
            (
                "placement.rs",
                &["secrets", "current_", "Stores", "Carts"][..],
            ),
            ("privacy.rs", &["secrets", "current_", "database.read"][..]),
        ] {
            let path = dir.join(file);
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            for line in text.lines() {
                // Comments may discuss what was removed; code may not do it.
                let code = line.split("//").next().unwrap_or("");
                for needle in banned {
                    if code.contains(needle) {
                        offenders.push(format!("{file}: {}", line.trim()));
                    }
                }
            }
        }

        assert!(
            offenders.is_empty(),
            "a checker has regrown a library-name table:\n{}",
            offenders.join("\n")
        );
    }

    #[test]
    fn one_declaration_answers_privacy_effects_and_placement() {
        // The architect's worked example, as a test. Three questions, one
        // source — not three tables that can disagree.
        let (_, sigs) = build(&[
            include_str!("../../../packages/pw-platform-web/capability.pw"),
            "module secrets\nimport capability.{Secret, Payments}\n\nfn payments() -> Secret<Payments> !{ secret.read } { 1 }\n",
        ]);
        let s = sigs.by_path("secrets.payments").expect("the signature");

        assert_eq!(s.effects, ["secret.read"], "effect inference reads this");
        assert_eq!(
            s.label.to_string(),
            "Secret<Payments>",
            "privacy propagation reads this"
        );
        assert_eq!(
            s.capabilities(),
            ["secret"],
            "placement derives the capability from the row"
        );
    }

    #[test]
    fn a_pure_function_carries_no_effects_and_no_label() {
        // The control. If every signature came back restricted, the checks
        // above would pass while meaning nothing.
        let (_, sigs) = build(&["module List\n\nfn map(xs: Int, f: Int) -> Int !{} { 0 }\n"]);
        let s = sigs.by_path("List.map").expect("the signature");
        assert!(s.effects.is_empty());
        assert!(s.label.is_public());
        assert!(s.capabilities().is_empty());
    }

    #[test]
    fn the_same_signature_is_reachable_by_path_and_by_identity() {
        // A checker that resolved a call holds a DefId; one that has only the
        // written text holds a path. They must not be able to see different
        // answers.
        let (hirs, sigs) =
            build(&["module Stores\n\nfn get(id: Int) -> Int !{ database.read } { 0 }\n"]);
        let refs: Vec<&Hir> = hirs.iter().collect();
        let ws = Workspace::build(&refs);
        let def = ws.modules[0].lookup_any("get").expect("get");
        assert_eq!(
            sigs.by_def(def).map(|s| s.definition),
            sigs.by_path("Stores.get").map(|s| s.definition)
        );
    }

    #[test]
    fn a_label_comes_from_the_declared_type_not_the_function_name() {
        // The stand-in this replaces keyed off `secrets.*`. A function named
        // anything at all must carry a secret if it RETURNS one, and a function
        // called `secrets.something` must not if it does not.
        let (_, sigs) = build(&[
            include_str!("../../../packages/pw-platform-web/capability.pw"),
            "module anything\nimport capability.{Secret, Signing}\n\n\
             fn innocuous_name() -> Secret<Signing> !{} { 1 }\n\
             fn scary_sounding_secret() -> Int !{} { 1 }\n",
        ]);
        assert_eq!(
            sigs.by_path("anything.innocuous_name")
                .unwrap()
                .label
                .to_string(),
            "Secret<Signing>"
        );
        assert!(
            sigs.by_path("anything.scary_sounding_secret")
                .unwrap()
                .label
                .is_public(),
            "the name must not decide the label"
        );
    }
}
