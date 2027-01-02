//! **Whether an interface edge can be bound remotely.**
//!
//! The other policy over `boundary.rs`. `resume.rs` asks whether a captured
//! value may be written into a manifest that ships with the document; this asks
//! whether a call may be made across a process boundary.
//!
//! Architect ruling, 2026-08-07:
//!
//! > Remote capability is a property of an **interface edge**, not a component:
//! > `get(StoreId) -> Result<Store, StoreError>` is probably remotable and
//! > `with_transaction(fn(OpenTransaction) -> T)` is not, in the same
//! > component. Arguments, results AND errors are all checked, in both
//! > directions.
//!
//! So the unit here is one exported declaration's signature, not a contract.
//! A component with a remotable query and a non-remotable transaction helper is
//! an ordinary component, and a per-component answer would have to be the
//! conjunction — making the whole thing local because one function holds a
//! handle.
//!
//! # Why `BindingSupport` is a struct
//!
//! > `BindingMode` as an enum is rejected […] because `Either` is just both,
//! > and an enum forecloses "remote ✓ only through a host-mediated handle
//! > proxy".
//!
//! ```rust,ignore
//! struct BindingSupport { local: LocalSupport, remote: RemoteSupport }
//! ```
//!
//! Local and remote are two questions, and an enum makes them one. `Either` is
//! not a third mode; it is both answers being yes.
//!
//! # What this does NOT decide
//!
//! Whether an edge SHOULD be remote, and whether the two ends may be
//! co-located. Both are the planner's, from placement — `runtime/pw-host`'s
//! `plan.rs`. This says only what the signature permits, which is a compiler
//! fact and travels in the contract.

use serde::{Deserialize, Serialize};

use crate::boundary::{
    Blocked, Boundary, BoundaryContext, Crossing, Direction, TypeFacts, Violation, can_cross,
};
use crate::privacy::{Label, Restriction};
use crate::resolved::{Builtin, ResolvedType, TypeResolution};
use crate::signatures::Signature;

/// **What binding modes an interface edge supports.**
///
/// Two independent answers, never one enum. See the module docs.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct BindingSupport {
    pub local: LocalSupport,
    pub remote: RemoteSupport,
}

/// What a contract written before this field existed means.
///
/// The permissive answer, deliberately and narrowly: a host that had no field
/// to read already treated every edge as bindable either way, so this changes
/// nothing for an old artifact. It is not a fallback for an edge the compiler
/// declined to analyse — that is `RemoteSupport::Undetermined`, which is a
/// value the compiler writes on purpose.
impl Default for BindingSupport {
    fn default() -> Self {
        BindingSupport {
            local: LocalSupport::Direct,
            remote: RemoteSupport::Transferable,
        }
    }
}

/// Whether the edge can be a direct call in one address space.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LocalSupport {
    /// A direct call: no encoding, no copy, no schema.
    ///
    /// Always, from the signature's point of view. Nothing about a type can
    /// forbid passing it to a function in the same address space — that is what
    /// makes `with_transaction` legal at all. Whether the two ends may actually
    /// share a node is placement's question, and the planner composes this with
    /// that rather than this pre-empting it.
    Direct,
}

/// Whether the edge can cross a process boundary.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum RemoteSupport {
    /// Every value in the signature can cross, in both directions, with nothing
    /// owed by the binding.
    Transferable,
    /// Something in the signature cannot cross at all, and here is each one.
    ///
    /// A resource: the value IS the thing held open, and no binding mechanism
    /// makes it otherwise.
    Refused { positions: Vec<Untransferable> },
    /// **It can cross, IF the binding discharges these obligations.**
    ///
    /// Architect ruling, 2026-08-08:
    ///
    /// > The privacy property belongs to the binding/invocation context. An
    /// > origin server may handle millions of different sessions; the machine
    /// > itself isn't "Session A". […] remote binding should eventually carry a
    /// > privacy obligation such as `preserve principal A`, and the chosen
    /// > binding mechanism must prove it.
    ///
    /// This was `Undetermined` for one commit, which framed a session-scoped
    /// edge as *the compiler could not tell*. It can tell perfectly well: the
    /// edge carries `Session<A>`, and a binding that preserves the principal
    /// may carry it while one that does not may not. That is an obligation on
    /// the binding, not an absence of information.
    ///
    /// A planner may keep such an edge as a CANDIDATE. It must not call a plan
    /// complete until something discharges the obligation.
    Conditional { obligations: Vec<Obligation> },
    /// The analysis has no basis to decide — a position whose type this build
    /// could not determine.
    ///
    /// **Not a no and not a yes**, and distinct from `Conditional`: there is
    /// nothing here for a binding to prove, because nobody knows what crosses.
    Undetermined { positions: Vec<Untransferable> },
}

/// What a binding must prove before an edge may carry this signature.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum Obligation {
    /// The invocation must reach the same principal it left.
    ///
    /// `Session<A>` at one end and `Session<A>` at the other — not merely a
    /// node that may hold *some* session. An origin handles millions of them,
    /// and `Session<A> → Session<B>` is the failure a node-level answer cannot
    /// see.
    PreservePrincipal {
        /// `Session<SessionId>`, `User<UserId>` — as `Restriction` displays it.
        principal: String,
        /// Where in the signature it travels.
        position: String,
        ty: Option<String>,
    },
}

impl RemoteSupport {
    /// Nothing owed and nothing refused.
    pub fn is_transferable(&self) -> bool {
        matches!(self, RemoteSupport::Transferable)
    }

    /// Could this edge be remote at all, given something to discharge what it
    /// owes?
    ///
    /// `Conditional` is a yes with a condition, not a no. A host that read it
    /// as a refusal would force co-location for every session-scoped query in
    /// the program.
    pub fn is_possible(&self) -> bool {
        !matches!(self, RemoteSupport::Refused { .. })
    }

    /// What a binding must prove. Empty unless `Conditional`.
    pub fn obligations(&self) -> &[Obligation] {
        match self {
            RemoteSupport::Conditional { obligations } => obligations,
            _ => &[],
        }
    }
}

/// One position in a signature that cannot cross, and why.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Untransferable {
    /// `argument 0`, `result`, `error`. Named rather than indexed, because a
    /// host reporting "position 2" of a signature it cannot see is unactionable.
    pub position: String,
    /// The type at that position, where this build knows it.
    pub ty: Option<String>,
    /// What is wrong with it, in one phrase.
    pub reason: String,
}

/// A mechanically derived interface projection of the resolved signature.
/// UI declarations have signatures too; absence never means transferable.
#[derive(Debug, Clone, Default)]
pub struct Interface {
    pub params: Vec<Option<TypeResolution>>,
    pub returns: Option<TypeResolution>,
}

impl From<&Signature> for Interface {
    fn from(sig: &Signature) -> Self {
        Self {
            params: sig.params.clone(),
            returns: sig.returns.clone(),
        }
    }
}

/// **Can this interface be called across a process boundary?**
///
/// Every position, in both directions. An interface that cannot RETURN a value
/// across a boundary cannot be called across it either, and a rule that checked
/// only arguments would call `with_transaction(..) -> OpenTransaction`
/// remotable.
///
/// The label passed for each argument is `Public`: an interface says what TYPES
/// cross, and which values flow into it is the caller's dataflow, not the
/// edge's. A type's own scope still counts — `TransferProfile::produced_scope`
/// carries it — so `Cart` is session-scoped here even though no particular
/// value is in evidence.
///
/// **The destination is `None`, and that is the point.** Architect ruling,
/// 2026-08-08:
///
/// > World alone is not enough to establish privacy. Both `Session<A>` and
/// > `Session<B>` may be permitted to exist in `Browser`, `Edge` or `Origin`.
/// > But `Session<A> → Session<B>` must still be forbidden. […] If the planner
/// > cannot establish the destination privacy scope, the transfer should be
/// > Blocked, not assumed valid.
///
/// A build has no deployment in evidence, so it cannot say where a remote edge
/// lands. A signature carrying a restricted type therefore comes back
/// [`RemoteSupport::Undetermined`] rather than `Transferable` — the honest
/// answer, and one a host that CAN establish the far side may narrow.
///
/// **`made` is the label of what calling it makes**, which its types do not say: a
/// `user query` of a `String` answers its user's (ADR-0483). Whose it is, is read of it;
/// that it is a secret is asked by the rules of what may leave an origin, not here.
pub fn remote_support(sig: &Interface, facts: &TypeFacts, made: &Label) -> RemoteSupport {
    let readers = made.restrictions().filter(|r| {
        matches!(
            r,
            Restriction::Session(_) | Restriction::User(_) | Restriction::Organization(_)
        )
    });
    let answers = readers.fold(Label::public(), |l, r| l.join(&Label::of(r.clone())));
    let mut refused: Vec<Untransferable> = Vec::new();
    let mut undetermined: Vec<Untransferable> = Vec::new();
    let mut owed: Vec<Obligation> = Vec::new();

    let mut consider = |position: String, ty: Option<&ResolvedType>, direction: Direction| {
        let Some(label) = ty.and_then(|t| facts.declared_label(t)) else {
            undetermined.push(Untransferable {
                position,
                ty: ty.map(ResolvedType::display_name),
                reason: "the signature type or its shared privacy facts are unavailable".into(),
            });
            return;
        };
        let profile = facts.profile(ty);
        // What it fails with is no reader's (ADR-0483).
        let label = match position == "result" {
            true => label.join(&answers),
            false => label.clone(),
        };
        let verdict = can_cross(
            &profile,
            &BoundaryContext {
                boundary: Boundary::RemoteCall,
                direction,
                label,
                // Unknowable at build time. See the doc comment above.
                destination: None,
            },
        );
        match verdict {
            Crossing::Proven => {}
            Crossing::Violation(Violation::Resource { ty, producer }) => {
                refused.push(Untransferable {
                    position,
                    ty: Some(ty),
                    reason: format!(
                        "`{producer}` acquires it as a resource, so the value IS the \
                         thing held open and cannot be reconstructed elsewhere"
                    ),
                })
            }
            Crossing::Violation(Violation::Private { restriction }) => {
                refused.push(Untransferable {
                    position,
                    ty: ty.map(ResolvedType::display_name),
                    reason: format!("it carries a {restriction} restriction"),
                })
            }
            // A function is code, not data (ADR-0086).
            Crossing::Violation(Violation::Function { ty }) => refused.push(Untransferable {
                position,
                ty: Some(ty),
                reason: "a function is code, not data, and nothing encodes it for another \
                         placement"
                    .to_string(),
            }),
            Crossing::Blocked(Blocked::UndeterminedSchema) => undetermined.push(Untransferable {
                position,
                ty: None,
                reason: "this build could not determine the type, so it has no \
                             wire schema"
                    .to_string(),
            }),
            // **Restricted: an obligation on the binding, not an absence of
            // information.** The compiler knows exactly what this carries; what
            // it cannot know is whether a given binding preserves the principal
            // — and that is something a binding mechanism proves, not something
            // a node's world can answer.
            Crossing::Blocked(Blocked::UnknownDestination { carries }) => {
                for r in &carries {
                    owed.push(Obligation::PreservePrincipal {
                        principal: r.to_string(),
                        position: position.clone(),
                        ty: ty.map(ResolvedType::display_name),
                    });
                }
            }
        }
    };

    for (i, p) in sig.params.iter().enumerate() {
        consider(
            format!("argument {i}"),
            p.as_ref().and_then(TypeResolution::resolved),
            Direction::Inbound,
        );
    }

    // The result and the error are separate positions, because they are
    // separate types and a signature can be remotable in one and not the other:
    // `Result<StoreId, OpenTransaction>` returns a key on success and a handle
    // on failure, and only checking the success side would call it remotable.
    match sig.returns.as_ref() {
        None => {} // No declared outbound position, distinct from a blocked one.
        Some(TypeResolution::Resolved(ty)) if ty.as_builtin() == Some(Builtin::Result) => {
            for (name, arg) in ["result", "error"].into_iter().zip(ty.args()) {
                consider(name.to_string(), Some(arg), Direction::Outbound);
            }
        }
        Some(resolution) => consider(
            "result".to_string(),
            resolution.resolved(),
            Direction::Outbound,
        ),
    }

    // Order is the strength of the answer. A refusal is final; an undetermined
    // type means nobody knows what crosses, so no obligation over it would mean
    // anything; an obligation is a yes with a condition.
    if !refused.is_empty() {
        return RemoteSupport::Refused { positions: refused };
    }
    if !undetermined.is_empty() {
        return RemoteSupport::Undetermined {
            positions: undetermined,
        };
    }
    if !owed.is_empty() {
        return RemoteSupport::Conditional { obligations: owed };
    }
    RemoteSupport::Transferable
}

/// The binding support of one exported declaration, calling which makes `made`.
pub fn binding_support(sig: &Signature, facts: &TypeFacts, made: &Label) -> BindingSupport {
    BindingSupport {
        local: LocalSupport::Direct,
        remote: remote_support(&Interface::from(sig), facts, made),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lower::lower_file;
    use crate::resolve::Workspace;
    use crate::signatures::Signatures;
    use pw_syntax::parse_tree;

    const PROGRAM: &str = "\
module shop

type Store = Store { id: Int, name: String }
type StoreError = StoreError { why: String }
opaque type StoreId = String
opaque type OpenTransaction = String
type Cart = Cart { line_count: Int }
type CartError = CartError { why: String }
opaque type SessionId = String

fn get(id: StoreId) -> Result<Store, StoreError> { todo }

fn begin() -> OpenTransaction !{ resource.acquire<OpenTransaction> } { todo }

fn commit(t: OpenTransaction) -> Result<Store, StoreError> { todo }

fn recover() -> Result<StoreId, OpenTransaction> { todo }

session query Basket(s: SessionId) -> Result<Cart, CartError>
    cache private
{
    todo
}

fn read_basket(s: SessionId) -> Result<Cart, CartError> { todo }

page Landing(id: StoreId) {
    placement origin
    view { <p>hello</p> }
}
";

    /// The support of one DECLARATION, which is the path `contracts()` takes.
    ///
    /// It went through `Signatures` and looked up by `DefId`, which covers
    /// `fn`, `query`, `command`, `subscription`, `resource` and `task` — and
    /// not `page`, `view` or `component`. Every page export therefore missed
    /// the lookup and took the permissive default. `a_page_returns_nothing_..`
    /// is what would have caught it.
    fn support_in(src: &str, name: &str) -> RemoteSupport {
        let hir = lower_file(src, &parse_tree(src).green);
        let hirs = vec![&hir];
        let ws = Workspace::build(&hirs);
        let sigs = Signatures::build(&ws, &hirs);
        let facts = TypeFacts::build(&hirs, &sigs);
        let mut inference = crate::effects::Inference::new(&sigs, &ws);
        inference.run(&hirs);
        let made = crate::check::summaries(&hirs, &sigs, &inference);
        let def = ws.modules[0]
            .lookup_any(name)
            .expect("declaration identity");
        let sig = sigs
            .by_def(def)
            .expect("UI and term signatures are indexed");
        let made = made.made.get(&def).cloned().unwrap_or_default();
        remote_support(&Interface::from(sig), &facts, &made)
    }

    fn support_of(name: &str) -> RemoteSupport {
        support_in(PROGRAM, name)
    }

    /// ADR-0483: its type says nothing of whose a text is, and what calling it makes does.
    #[test]
    fn a_text_a_readers_query_answers_has_its_reader_to_preserve() {
        let program = "\
module t

type Lost = Lost { why: String }

user query Note() -> String { \"x\" }

session query Count() -> Result<Int, Lost> { todo }

query Anyones() -> String { \"x\" }

fn mine() -> String { query Note() }
";
        let owed = |name: &str| match support_in(program, name) {
            RemoteSupport::Conditional { obligations } => obligations
                .iter()
                .map(|o| {
                    let Obligation::PreservePrincipal {
                        principal,
                        position,
                        ..
                    } = o;
                    format!("{principal} {position}")
                })
                .collect(),
            RemoteSupport::Transferable => Vec::new(),
            other => panic!("{name}: {other:?}"),
        };
        assert_eq!(owed("Note"), ["User<UserId> result"]);
        // What it fails with is no one's.
        assert_eq!(owed("Count"), ["Session<SessionId> result"]);
        assert_eq!(owed("mine"), ["User<UserId> result"]);
        assert_eq!(owed("Anyones"), Vec::<String>::new());
    }

    #[test]
    fn an_ordinary_query_is_remotable() {
        // The control. If every signature were refused, every assertion below
        // would pass for a reason unrelated to what it names.
        assert_eq!(support_of("get"), RemoteSupport::Transferable);
    }

    #[test]
    fn a_resource_in_an_argument_refuses_the_edge() {
        // `commit(t: OpenTransaction)`. The handle names something held open
        // here; encoding it produces a well-formed value on the other side that
        // refers to nothing.
        let RemoteSupport::Refused { positions } = support_of("commit") else {
            panic!("{:?}", support_of("commit"));
        };
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].position, "argument 0");
        assert_eq!(positions[0].ty.as_deref(), Some("OpenTransaction"));
    }

    #[test]
    fn a_resource_in_a_result_refuses_it_too() {
        // The direction a rule written for arguments alone would miss.
        // `begin() -> OpenTransaction` takes nothing at all.
        let RemoteSupport::Refused { positions } = support_of("begin") else {
            panic!("{:?}", support_of("begin"));
        };
        assert_eq!(positions[0].position, "result");
    }

    #[test]
    fn the_error_side_is_a_position_of_its_own() {
        // `recover() -> Result<StoreId, OpenTransaction>` succeeds with a key
        // and fails with a handle. A check that looked only at the success side
        // would call this remotable, and the failure path is exactly when a
        // caller most needs the value to mean something.
        let RemoteSupport::Refused { positions } = support_of("recover") else {
            panic!("{:?}", support_of("recover"));
        };
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].position, "error");
        assert_eq!(positions[0].ty.as_deref(), Some("OpenTransaction"));
    }

    #[test]
    fn a_session_scoped_type_is_conditional_rather_than_remotable() {
        // **This has now said three things, and the third is the right one.**
        //
        // It asserted `Transferable`, on the reasoning that placement already
        // decides privacy at a remote boundary. It does not: placement decides
        // which WORLD, and two different sessions live in the same world.
        //
        // It then asserted `Undetermined`, which framed the edge as one the
        // compiler could not decide. Architect ruling, 2026-08-08:
        //
        // > The privacy property belongs to the binding/invocation context. An
        // > origin server may handle millions of different sessions; the
        // > machine itself isn't "Session A".
        //
        // The compiler CAN decide: the edge carries `Session<SessionId>`, and a
        // binding that preserves the principal may carry it. That is an
        // obligation, and framing it as ignorance loses the fact that the
        // compiler knows precisely what is owed.
        let support = support_of("read_basket");
        let RemoteSupport::Conditional { obligations } = &support else {
            panic!("{support:?}");
        };
        assert_eq!(obligations.len(), 1);
        let Obligation::PreservePrincipal {
            principal,
            position,
            ty,
        } = &obligations[0];
        assert_eq!(principal, "Session<SessionId>");
        assert_eq!(position, "result");
        assert_eq!(ty.as_deref(), Some("Cart"));

        // A yes with a condition, not a no. A host reading it as a refusal
        // would force co-location for every session-scoped query in the
        // program.
        assert!(support.is_possible());
        assert!(!support.is_transferable());
    }

    #[test]
    fn an_undetermined_position_is_neither_refused_nor_transferable() {
        // The third answer. A host reading it as "not remotable" would force
        // co-location for an unrelated typing gap; reading it as remotable
        // would encode a guess.
        assert!(matches!(
            support_in("module m\n\nfn f(x) -> Int { 0 }\n", "f"),
            RemoteSupport::Undetermined { .. }
        ));
    }

    #[test]
    fn a_page_returns_nothing_and_that_is_not_undetermined() {
        // **The distinction a probe of the emitted contracts found, not a
        // test.** `page Landing(id: StoreId)` declares no return type, and
        // "nothing crosses outbound" is a different fact from "this build could
        // not determine what crosses". Reading `returns: None` as undetermined
        // would mark every page in the corpus undecidable.
        //
        // The other half of the same defect: this used to be looked up through
        // `Signatures`, which has no entry for a `page` at all, so the answer
        // came from `unwrap_or_default()` rather than from `StoreId`.
        assert_eq!(support_of("Landing"), RemoteSupport::Transferable);

        // ...and the parameter is genuinely read, so `Transferable` is a
        // verdict about `StoreId` and not the shape of an empty analysis.
        assert!(matches!(
            support_in(
                "module m\n\nopaque type T = String\n\nfn f() -> T !{ resource.acquire<T> } { todo }\n\npage P(t: T) {\n    view { <p>x</p> }\n}\n",
                "P"
            ),
            RemoteSupport::Refused { .. }
        ));
    }

    #[test]
    fn local_is_always_direct_and_remote_is_not() {
        // The reason `BindingSupport` is a struct. `commit` is callable in one
        // address space and not across a boundary, and an enum would have to
        // choose one word for both facts.
        let hir = lower_file(PROGRAM, &parse_tree(PROGRAM).green);
        let hirs = vec![&hir];
        let ws = Workspace::build(&hirs);
        let sigs = Signatures::build(&ws, &hirs);
        let facts = TypeFacts::build(&hirs, &sigs);
        let support = binding_support(
            sigs.by_path("shop.commit").expect("resolved signature"),
            &facts,
            &Label::public(),
        );
        assert_eq!(support.local, LocalSupport::Direct);
        assert!(!support.remote.is_transferable());
    }
}
