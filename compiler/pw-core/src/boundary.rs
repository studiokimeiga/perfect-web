//! **Whether a typed value can safely cross a boundary.**
//!
//! Architect ruling, 2026-08-07:
//!
//! > Remote-capable is not equivalent to resume-serializable. But they are two
//! > policies over the same underlying semantic fact: whether a typed value can
//! > safely cross a boundary. Don't build a second `is_remote_capable_type()`
//! > beside `is_serializable_capture()`.
//!
//! ```text
//!                   boundary-transfer analysis        <- this module
//!                      /                 \
//!           resume-capture policy      remote-call policy
//!              resume.rs                  binding.rs
//! ```
//!
//! This project's whole history is one shape: two derivations of one fact,
//! agreeing until the day one of them changes. `docs/RISK_QUEUE.md` is mostly
//! instances of it. A second `is_remote_capable_type()` would be the next one,
//! and it would be worse than most, because the two answers would be about
//! *authority* and would disagree in the permissive direction.
//!
//! # Transferability, not serializability
//!
//! "Serializable" is too weak a word. `OpenTransaction` could be encoded as a
//! handle number and decoded on the other side into a perfectly well-formed
//! value — and the value would be wrong, because the thing it names is held
//! open *here*. The question is not whether bytes can be produced. It is
//! whether the value means the same thing when it arrives.
//!
//! # Three answers, for the reason `PlacementLookup` has three
//!
//! [`Crossing`] is `Proven | Violation | Blocked`, never a bool. The same
//! argument as `placement.rs`: an analysis that cannot tell must not be
//! recorded as an analysis that permits. `World::worlds_for` returned `None`
//! for an effect it did not model and `None` was read as *grants it*, which is
//! how `secret<Payments>` was placeable in the browser for a milestone. A
//! capture whose type this build cannot name is exactly that case, and the
//! corpus has one.

use std::collections::{BTreeMap, BTreeSet};

use crate::hir::Hir;
use crate::privacy::{Label, Restriction};
use crate::resolve::DefId;
use crate::resolved::{Builtin, ResolvedType, TypeKey};
use crate::signatures::Signatures;

/// **What the whole program says about a type, gathered once.**
///
/// Both facts are read from DECLARATIONS. A type is a resource because some
/// function declares `resource.acquire<T>` for it, and a type is scoped because
/// the declaration producing it is `session`, `user` or `organization`. There
/// is no list of untransferable types in the compiler, and adding a resource to
/// a library brings every consequence with it.
#[derive(Debug, Default)]
pub struct TypeFacts {
    /// Types some function acquires as a resource, and the path that does.
    resources: BTreeMap<TypeKey, String>,
    /// Derived from the one signature privacy analysis, never authored here.
    declared_labels: BTreeMap<TypeKey, Label>,
    /// Types the program declares, produced by a scoped declaration and by none
    /// with `cache shared` (ADR-0483), with the scope: every
    /// scoped producer's, joined (track `store-accounts`, ADR-0318). Until
    /// 2026-10-09 the last producer written kept its scope alone, so a type
    /// one `session query` and one user's query both produce carried
    /// whichever came later in the units' order.
    scoped: BTreeMap<TypeKey, Label>,
}

impl TypeFacts {
    pub fn build(hirs: &[&Hir], sigs: &Signatures) -> TypeFacts {
        let mut f = TypeFacts::default();
        for sig in sigs.all_signatures() {
            for resolution in sig
                .params
                .iter()
                .filter_map(Option::as_ref)
                .chain(sig.returns.iter())
            {
                if let Some(ty) = resolution.resolved() {
                    Self::walk(ty, &mut |t| {
                        f.declared_labels.insert(t.semantic_key(), sigs.label(t));
                    });
                }
            }
        }

        // The declared types that something answers with `cache shared`.
        let mut everyones: BTreeSet<TypeKey> = BTreeSet::new();
        for (unit, hir) in hirs.iter().enumerate() {
            for (id, d) in hir.all_decls() {
                let def = DefId { unit, decl: id.0 };
                let Some(sig) = sigs.by_def(def) else {
                    continue;
                };
                for effect in d.declared_effects.as_deref().unwrap_or_default() {
                    if effect.path != "resource.acquire" {
                        continue;
                    }
                    let Some(written) = effect
                        .args
                        .first()
                        .and_then(|a| crate::lower::type_fragment(a))
                    else {
                        continue;
                    };
                    if let Some(ty) = sigs
                        .resolve_type(hir.module_of(id), d, &written, effect.span.clone())
                        .resolved()
                    {
                        f.resources.insert(ty.semantic_key(), sig.path.clone());
                    }
                }
                let Some(result) = sig.result() else { continue };
                // As a value it answers is labelled (`check::summaries`).
                let reader = crate::check::label_of(d);
                if reader.is_public() {
                    // **What is answered with `cache shared` is no one's by its type**
                    // (ADR-0483), nor is what that is made of: a user's favourites
                    // are of the same `Store` as the list of them all. That it may
                    // be kept so is asked where it is answered (PW5001). What it fails
                    // with is kept too, and read by everyone.
                    if crate::check::declared_cache(d).is_some_and(|(v, _)| v == "shared") {
                        Self::walk(result, &mut |t| {
                            Self::made_of(sigs, t, &mut everyones);
                        });
                    }
                    continue;
                }
                Self::walk_answer(result, &mut |t| {
                    // **A type the program declares is made of what its query
                    // answers, and a text is not** (ADR-0483). Until 2026-12-30
                    // one user's query of a `String` made every text a user's.
                    if t.def_id().is_none() {
                        return;
                    }
                    // Joined with every other scoped producer's: a type a
                    // session's query and a user's both make holds either's.
                    let held = f.scoped.entry(t.semantic_key()).or_default();
                    *held = held.join(&reader);
                });
            }
        }
        f.scoped.retain(|ty, _| !everyones.contains(ty));
        f
    }

    /// The declared label for a known signature type. Missing facts must not
    /// be interpreted as public when constructing a remote interface.
    pub fn declared_label(&self, ty: &ResolvedType) -> Option<&Label> {
        self.declared_labels.get(&ty.semantic_key())
    }

    /// **What crossing would cost a value of this type.**
    ///
    /// `None` is a type this build could not determine, and it is a real
    /// answer rather than a missing one — see [`Schema::Undetermined`].
    ///
    /// **Every nominal component, not just the head.** A scope and a resource
    /// attach to a nominal type, and `List<OpenTransaction>` carries whatever
    /// `OpenTransaction` carries: a list of handles is a list of things held
    /// open here. Reading the head alone looked up `List`, found nothing, and
    /// called it transferable — which is the permissive direction, and exactly
    /// the reading that made `secret<Payments>` placeable in the browser.
    pub fn profile(&self, ty: Option<&ResolvedType>) -> TransferProfile {
        let Some(ty) = ty else {
            return TransferProfile {
                schema: Schema::Undetermined,
                resource: None,
                produced_scope: None,
                function: None,
            };
        };
        let mut resource = None;
        let mut produced_scope: Option<Label> = None;
        let mut function = None;
        let mut carrier = None;
        // The one place this module takes a type name apart, for the same
        // reason `ontology.rs` is the one place an effect name is.
        Self::walk(ty, &mut |part| {
            let key = part.semantic_key();
            if resource.is_none()
                && let Some(p) = self.resources.get(&key)
            {
                resource = Some(p.clone());
                carrier = Some(part.display_name());
            }
            // Every component's scope, joined: a pair of a session's record
            // and a user's holds both.
            if let Some(s) = self.scoped.get(&key) {
                produced_scope = Some(match produced_scope.take() {
                    Some(held) => held.join(s),
                    None => s.clone(),
                });
            }
            if function.is_none() && part.as_builtin() == Some(crate::resolved::Builtin::Function) {
                function = Some(part.display_name());
            }
        });
        TransferProfile {
            // The component that carries the cost, where one does, so a
            // diagnostic names `OpenTransaction` rather than
            // `List<OpenTransaction>` — the type the reader has to change is
            // the one held open.
            schema: Schema::Named(carrier.unwrap_or_else(|| ty.display_name())),
            resource,
            produced_scope,
            function,
        }
    }

    /// Each type in what a query answers, but not in what it fails with, which is no
    /// one's: any query may fail with it. So is the error of a `Result` inside the
    /// answer, as of a list whose every element may have failed.
    fn walk_answer(answer: &ResolvedType, f: &mut impl FnMut(&ResolvedType)) {
        f(answer);
        let parts = match answer.as_builtin() {
            Some(Builtin::Result) => answer.args().get(..1).unwrap_or_default(),
            _ => answer.args(),
        };
        for part in parts {
            Self::walk_answer(part, f);
        }
    }

    /// `ty`, where the program declares it, with each such type in its fields and its
    /// cases, and in theirs.
    fn made_of(sigs: &Signatures, ty: &ResolvedType, out: &mut BTreeSet<TypeKey>) {
        let Some(decl) = ty.def_id().and_then(|d| sigs.type_decl(d)) else {
            return;
        };
        if !out.insert(ty.semantic_key()) {
            return;
        }
        let fields = decl.record.iter().flatten().map(|(_, t)| t);
        let cases = decl.variants.iter().flatten().flat_map(|(_, t)| t);
        for part in fields
            .chain(cases)
            .filter_map(crate::resolved::TypeResolution::resolved)
        {
            Self::walk(part, &mut |t| Self::made_of(sigs, t, out));
        }
    }

    /// Traverse resolved arguments without truncating nested type structure.
    fn walk(ty: &ResolvedType, f: &mut impl FnMut(&ResolvedType)) {
        f(ty);
        for arg in ty.args() {
            Self::walk(arg, f);
        }
    }

    pub fn resource_producer(&self, ty: &ResolvedType) -> Option<&str> {
        self.resources.get(&ty.semantic_key()).map(String::as_str)
    }

    pub fn produced_scope(&self, ty: &ResolvedType) -> Option<&Label> {
        self.scoped.get(&ty.semantic_key())
    }
}

/// Whether a schema can be named for a value at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Schema {
    /// A nominal type this build can describe on a wire.
    Named(String),
    /// This build could not determine the type.
    ///
    /// Not "no schema is needed" and not "any schema will do". A resume
    /// manifest carries a hash derived from the capture's type, and a hash
    /// derived from a guess matches nothing — so every resume fails after
    /// deployment, for a reason nobody can diagnose from the deployment.
    Undetermined,
}

/// **What one type would cost to move across a boundary.**
///
/// Per TYPE. What a particular *value* of that type carries — its privacy
/// label — travels in the [`BoundaryContext`], because two values of one type
/// can carry different labels and a profile that folded the label in would be
/// answering about a value while claiming to answer about a type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferProfile {
    pub schema: Schema,
    /// The path declaring `resource.acquire<T>` for it, where one does.
    ///
    /// A resource's value IS the thing held open. Encoding it is possible and
    /// meaningless, which is why this is not a serializability question.
    pub resource: Option<String>,
    /// The restrictions the type carries because a scoped declaration
    /// produces it. `Cart` is an ordinary record and is session-scoped because
    /// a `session query` makes one; a type a session's and a user's query
    /// both make carries both.
    pub produced_scope: Option<Label>,
    /// The function type it is or holds, where it does (ADR-0086). A function
    /// is code, not data: nothing encodes it for the far side.
    pub function: Option<String>,
}

/// Which boundary, what a value carries across it, and what the far side may
/// hold.
#[derive(Debug, Clone)]
pub struct BoundaryContext {
    pub boundary: Boundary,
    pub direction: Direction,
    /// The label of THIS value, from the dataflow that produced it. Joined
    /// with the profile's `produced_scope` by [`can_cross`]: neither subsumes
    /// the other, and using only the first silently stopped catching R-030.
    pub label: Label,
    /// **What the destination is permitted to hold.**
    ///
    /// Architect ruling, 2026-08-08, correcting this module's first version:
    ///
    /// > A resume manifest *does* have a privacy destination: the privacy
    /// > scope/partition of the document or resumable region containing it.
    /// > […] We explicitly wanted private resumable regions to be possible.
    /// > Otherwise any session-private UI state becomes inherently
    /// > non-resumable.
    ///
    /// and, for the other boundary:
    ///
    /// > World alone is not enough to establish privacy. Both `Session<A>` and
    /// > `Session<B>` may be permitted to exist in `Browser`, `Edge` or
    /// > `Origin`. But `Session<A> → Session<B>` must still be forbidden.
    ///
    /// `None` is *the destination scope cannot be established*, which is
    /// [`Blocked::UnknownDestination`] for anything restricted — blocked, not
    /// assumed valid. A public value still crosses, because it flows anywhere.
    pub destination: Option<Label>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    /// Serialized into a resume manifest, which ships with its document.
    ///
    /// The destination is that document's — or that resumable region's —
    /// privacy scope. Charter §8.5, §7.8: the manifest inherits the document's
    /// cacheability, so a value in it may be exactly as private as the document
    /// is and no more.
    Resume,
    /// Passed across a call between two separately placed components.
    ///
    /// The destination is the far end's scope, which the compiler generally
    /// cannot know: `binding.rs` analyses a signature at build time and a
    /// deployment is not in evidence. So a restricted type on an edge comes
    /// back undetermined rather than transferable, and a host that can
    /// establish the far side may narrow it.
    RemoteCall,
}

/// Which way a value moves. Arguments and results are both checked, because a
/// signature that cannot return a value across a boundary cannot be called
/// across it either — and a rule that checked only one direction would call
/// `with_transaction(fn(OpenTransaction) -> T)` remotable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Into the callee: an argument.
    Inbound,
    /// Back to the caller: a result, or an error.
    Outbound,
}

/// **May this value cross?**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Crossing {
    /// It may, and nothing about it is in question.
    Proven,
    /// It may not, and the reason names what would be wrong.
    Violation(Violation),
    /// The analysis has no basis to decide. **Not a yes.**
    Blocked(Blocked),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Violation {
    /// The value IS the thing held open. Encoding it produces a well-formed
    /// value that names something on the other side of the boundary.
    Resource { ty: String, producer: String },
    /// Private data crossing a boundary that does not preserve the restriction.
    Private { restriction: Restriction },
    /// A function, which is code, not data (ADR-0086): `ty` is the function
    /// type it is or holds.
    Function { ty: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Blocked {
    /// No determinable type, so no schema, so no decision.
    UndeterminedSchema,
    /// The value is restricted and the destination's scope is not known.
    ///
    /// **Not a yes.** Architect ruling, 2026-08-08: *"If the planner cannot
    /// establish the destination privacy scope, the transfer should be
    /// Blocked, not assumed valid."*
    UnknownDestination { carries: Vec<Restriction> },
}

/// **The one decision procedure, and the two policies over it.**
///
/// Every fact decides the same way at both boundaries — **including privacy**,
/// which is the correction of 2026-08-08. What differs between the policies is
/// what each KNOWS about the destination, not what the rule is:
///
/// ```text
/// resume      the document's or region's scope, which the compiler HAS
/// remote      the far node's scope, which a build generally does NOT
/// ```
///
/// so a session value may enter a session-scoped manifest and may not enter a
/// public one, and a session value on a remote edge is undetermined until
/// something can say where it lands.
///
/// The first version of this module said the resume manifest "has no
/// destination to check". That was too strong and contradicted E7V: it would
/// have made any session-private UI state inherently non-resumable.
pub fn can_cross(profile: &TransferProfile, ctx: &BoundaryContext) -> Crossing {
    // Order matters, and this order is the existing behaviour: a resource is
    // reported as a resource even where it is also private, because the repair
    // is different and reporting both delivers one defect twice.
    if let Schema::Undetermined = profile.schema {
        return Crossing::Blocked(Blocked::UndeterminedSchema);
    }
    if let Some(producer) = &profile.resource {
        let Schema::Named(ty) = &profile.schema else {
            unreachable!("undetermined schemas returned above")
        };
        return Crossing::Violation(Violation::Resource {
            ty: ty.clone(),
            producer: producer.clone(),
        });
    }
    // A function crosses nothing (ADR-0086). Until 2026-09-26 one captured by
    // a resumable handler checked, and the build refused the handler for a
    // name that "names no declaration".
    if let Some(ty) = &profile.function {
        return Crossing::Violation(Violation::Function { ty: ty.clone() });
    }

    // **Two sources, JOINED.** The LABEL covers a value that says so in its own
    // type (`Secret<Payments>`) and everything the dataflow carries it through.
    // `produced_scope` covers a type that is private because of the declaration
    // that produces it — `Cart` is an ordinary record and is session-scoped
    // because only a `session query` makes one. Neither subsumes the other, and
    // using only the first silently stopped catching R-030.
    //
    // Joined rather than "whichever is present", which is what this did: a
    // value carrying `Secret<Payments>` by label AND a session scope by
    // producer reported one of them and let the other travel unexamined.
    let carried = match &profile.produced_scope {
        Some(scope) => ctx.label.join(scope),
        None => ctx.label.clone(),
    };
    if carried.is_public() {
        // Flows anywhere, including into a destination nobody established.
        return Crossing::Proven;
    }

    // **One flow relation — `Label::flows_into` — and not a second one written
    // here.** `Public → Session<A>` and `Session<A> → Session<A>` pass;
    // `Session<A> → Public` and `Session<A> → Session<B>` do not. A privacy
    // rule reimplemented per boundary is how two boundaries come to disagree
    // about what a session is.
    match &ctx.destination {
        Some(dest) if carried.flows_into(dest) => Crossing::Proven,
        Some(dest) => Crossing::Violation(Violation::Private {
            // The first restriction the destination does not carry.
            // `Label::violations` is the existing answer to "why did this flow
            // fail", so the diagnostic names what the reader has to change.
            restriction: carried
                .violations(dest)
                .into_iter()
                .next()
                .expect("a failed flow has at least one violation"),
        }),
        None => Crossing::Blocked(Blocked::UnknownDestination {
            carries: carried.restrictions().cloned().collect(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(ty: &str) -> TransferProfile {
        TransferProfile {
            schema: Schema::Named(ty.to_string()),
            resource: None,
            produced_scope: None,
            function: None,
        }
    }

    fn ctx(boundary: Boundary, label: Label, destination: Option<Label>) -> BoundaryContext {
        BoundaryContext {
            boundary,
            direction: Direction::Outbound,
            label,
            destination,
        }
    }

    #[test]
    fn a_resource_cannot_cross_either_boundary() {
        // The shared fact. `OpenTransaction` could be encoded as a handle
        // number and decoded into a well-formed value naming something held
        // open on the other side — which is why this is transferability and
        // not serializability.
        let p = TransferProfile {
            resource: Some("db.begin".into()),
            ..named("OpenTransaction")
        };
        for boundary in [Boundary::Resume, Boundary::RemoteCall] {
            assert!(
                matches!(
                    can_cross(&p, &ctx(boundary, Label::public(), Some(Label::public()))),
                    Crossing::Violation(Violation::Resource { .. })
                ),
                "{boundary:?}"
            );
        }
    }

    // --- the four discriminating rows -------------------------------------
    //
    // Architect ruling, 2026-08-08. The first version of this module said the
    // resume manifest "has no destination to check", which made any
    // session-private UI state inherently non-resumable and contradicted E7V.
    // These four say what the rule actually is, and the two positive controls
    // below keep them from passing for a rule that refuses everything.

    #[test]
    fn resume_session_a_into_session_a_is_allowed() {
        // A private resumable region. THIS is what the correction restored.
        assert_eq!(
            can_cross(
                &named("Cart"),
                &ctx(
                    Boundary::Resume,
                    Label::session("SessionId"),
                    Some(Label::session("SessionId")),
                ),
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn resume_session_a_into_public_is_refused() {
        // R-030's case, and still caught: a manifest that ships with the shared
        // shell is served to whoever the shell is served to.
        assert!(matches!(
            can_cross(
                &named("Cart"),
                &ctx(
                    Boundary::Resume,
                    Label::session("SessionId"),
                    Some(Label::public()),
                ),
            ),
            Crossing::Violation(Violation::Private {
                restriction: Restriction::Session(_)
            })
        ));
    }

    #[test]
    fn remote_session_a_into_session_a_is_allowed() {
        // The same relation at the other boundary. One `flows_into`, not two.
        assert_eq!(
            can_cross(
                &named("Cart"),
                &ctx(
                    Boundary::RemoteCall,
                    Label::session("SessionId"),
                    Some(Label::session("SessionId")),
                ),
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn remote_session_a_into_session_b_is_refused() {
        // **The case `World` cannot see.** Both sessions may exist at the
        // origin, so a rule reading only placement calls this fine.
        assert!(matches!(
            can_cross(
                &named("Cart"),
                &ctx(
                    Boundary::RemoteCall,
                    Label::session("A"),
                    Some(Label::session("B")),
                ),
            ),
            Crossing::Violation(Violation::Private { .. })
        ));
    }

    #[test]
    fn public_flows_into_a_restricted_destination_at_both_boundaries() {
        // The positive control. Without it the four rows above pass for a rule
        // that refuses every crossing into a scope, which would make a private
        // page unable to hold a public value.
        for boundary in [Boundary::Resume, Boundary::RemoteCall] {
            assert_eq!(
                can_cross(
                    &named("Store"),
                    &ctx(boundary, Label::public(), Some(Label::session("SessionId"))),
                ),
                Crossing::Proven,
                "{boundary:?}"
            );
            // ...and into a public one, which is the ordinary case.
            assert_eq!(
                can_cross(
                    &named("Store"),
                    &ctx(boundary, Label::public(), Some(Label::public())),
                ),
                Crossing::Proven,
                "{boundary:?}"
            );
        }
    }

    #[test]
    fn an_unknown_destination_blocks_a_restricted_value_and_not_a_public_one() {
        // Architect ruling: *"If the planner cannot establish the destination
        // privacy scope, the transfer should be Blocked, not assumed valid."*
        //
        // A public value is not blocked, because it flows anywhere including
        // into a destination nobody has established. Without that half, every
        // build-time edge in the program would be undetermined and the answer
        // would carry no information.
        let restricted = can_cross(
            &named("Cart"),
            &ctx(Boundary::RemoteCall, Label::session("SessionId"), None),
        );
        assert!(
            matches!(
                restricted,
                Crossing::Blocked(Blocked::UnknownDestination { .. })
            ),
            "{restricted:?}"
        );
        assert_eq!(
            can_cross(
                &named("Store"),
                &ctx(Boundary::RemoteCall, Label::public(), None)
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn a_scope_from_the_producer_counts_even_when_the_label_is_public() {
        // R-030. `Cart` is an ordinary record with no restriction in its own
        // declaration; it is session-scoped because only a `session query`
        // makes one. An analysis reading only the value's label passes this.
        let p = TransferProfile {
            produced_scope: Some(Label::of(Restriction::Session("SessionId".into()))),
            ..named("Cart")
        };
        assert!(matches!(
            can_cross(
                &p,
                &ctx(Boundary::Resume, Label::public(), Some(Label::public()))
            ),
            Crossing::Violation(Violation::Private { .. })
        ));
        // ...and the discriminating half: the same record with no scoped
        // producer crosses freely, or the rule would be "records may not be
        // captured".
        assert_eq!(
            can_cross(
                &named("Cart"),
                &ctx(Boundary::Resume, Label::public(), Some(Label::public()))
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn the_label_and_the_producer_scope_are_joined_rather_than_chosen() {
        // A value that is `Secret<Payments>` by label AND session-scoped by
        // producer carries both. This took whichever was present and let the
        // other travel unexamined — so a destination admitting the session but
        // not the secret would have accepted it.
        let p = TransferProfile {
            produced_scope: Some(Label::of(Restriction::Session("SessionId".into()))),
            ..named("Receipt")
        };
        let session_only = Label::session("SessionId");
        assert!(
            matches!(
                can_cross(
                    &p,
                    &ctx(
                        Boundary::Resume,
                        Label::secret("Payments"),
                        Some(session_only)
                    ),
                ),
                Crossing::Violation(Violation::Private {
                    restriction: Restriction::Secret(_)
                })
            ),
            "the secret is not carried by the destination"
        );
        // Both carried: it crosses.
        let both = Label::secret("Payments").join(&Label::session("SessionId"));
        assert_eq!(
            can_cross(
                &p,
                &ctx(Boundary::Resume, Label::secret("Payments"), Some(both))
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn disagreeing_producers_scopes_are_joined_and_refuse_what_either_alone_would() {
        // Track `store-accounts`: a type a session's query and a user's both
        // produce carries both scopes, so a session's manifest and a user's
        // each refuse it, where each holds the type its own scope alone makes.
        let joined =
            Label::session("SessionId").join(&Label::of(Restriction::User("UserId".into())));
        let p = TransferProfile {
            produced_scope: Some(joined.clone()),
            ..named("Cart")
        };
        for dest in [
            Label::session("SessionId"),
            Label::of(Restriction::User("UserId".into())),
        ] {
            assert!(matches!(
                can_cross(&p, &ctx(Boundary::Resume, Label::public(), Some(dest))),
                Crossing::Violation(Violation::Private { .. })
            ));
        }
        assert_eq!(
            can_cross(&p, &ctx(Boundary::Resume, Label::public(), Some(joined))),
            Crossing::Proven
        );
        let alone = TransferProfile {
            produced_scope: Some(Label::session("SessionId")),
            ..named("Cart")
        };
        assert_eq!(
            can_cross(
                &alone,
                &ctx(
                    Boundary::Resume,
                    Label::public(),
                    Some(Label::session("SessionId"))
                )
            ),
            Crossing::Proven
        );
    }

    #[test]
    fn an_undetermined_schema_is_blocked_and_not_permitted() {
        // The third answer. A bool would have to pick, and picking `true` is
        // exactly the shape that made `secret<Payments>` placeable in the
        // browser: an analysis that could not tell, recorded as one that
        // permitted.
        let p = TransferProfile {
            schema: Schema::Undetermined,
            resource: None,
            produced_scope: None,
            function: None,
        };
        for boundary in [Boundary::Resume, Boundary::RemoteCall] {
            assert_eq!(
                can_cross(&p, &ctx(boundary, Label::public(), Some(Label::public()))),
                Crossing::Blocked(Blocked::UndeterminedSchema)
            );
        }
    }

    #[test]
    fn a_resource_is_reported_as_a_resource_even_when_it_is_also_private() {
        // One defect, one diagnostic. The repairs differ — acquire it again on
        // the other side, versus re-read it where the handler runs — so
        // reporting both would send the reader two ways at once.
        let p = TransferProfile {
            resource: Some("db.begin".into()),
            produced_scope: Some(Label::of(Restriction::Session("SessionId".into()))),
            ..named("OpenTransaction")
        };
        assert!(matches!(
            can_cross(
                &p,
                &ctx(
                    Boundary::Resume,
                    Label::session("SessionId"),
                    Some(Label::public())
                )
            ),
            Crossing::Violation(Violation::Resource { .. })
        ));
    }
}
