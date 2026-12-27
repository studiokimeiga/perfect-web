------------------------- MODULE AssetLifecycle -------------------------
EXTENDS Naturals, FiniteSets

\* One namespace and content hash. Slots 1,2 are the two owners' primary
\* fields, 3,4 their secondary fields. Zero denotes absence throughout.
CONSTANT Fault
Slots == 1..4
Declarations == 1..2
Generations == 1..2
Decl(s) == IF s <= 2 THEN 1 ELSE 2

VARIABLES rows, counts, current, issued, retired, stored, jobs,
          staged, captured, locked, step

data == <<rows, counts, current, issued, retired, stored, jobs>>
worker == <<captured, locked>>
Init ==
    /\ rows = [s \in Slots |-> 0]
    /\ counts = [d \in Declarations |-> 0]
    /\ current = 0 /\ issued = 0
    /\ retired = {} /\ stored = {} /\ jobs = {}
    /\ staged = 0 /\ captured = 0 /\ locked = FALSE
    /\ step = 0

\* A writer holds the namespace lock until commit or rollback. With a
\* single hash a write to an empty slot publishes or shares live bytes.
\* A write to an occupied slot drops the reference.
Stage(s) ==
    /\ staged = 0 /\ ~locked
    /\ current # 0 \/ issued < 2
    /\ staged' = s
    /\ UNCHANGED <<data, worker>>

Rollback ==
    /\ staged # 0
    /\ staged' = 0
    /\ UNCHANGED <<data, worker>>

Add(s) ==
    LET g == IF current = 0 THEN issued + 1 ELSE current
        omit == IF s > 2 THEN Fault = "missSlot" /\ rows[s - 2] # 0 ELSE FALSE
    IN  /\ rows[s] = 0
        /\ rows' = [rows EXCEPT ![s] = g]
        /\ counts' = IF omit THEN counts ELSE [counts EXCEPT ![Decl(s)] = @ + 1]
        /\ current' = g /\ issued' = g
        /\ stored' = stored \cup {g}
        /\ UNCHANGED <<retired, jobs>>

Drop(s) ==
    LET last == counts[1] + counts[2] = 1
    IN  /\ rows[s] # 0
        /\ rows' = [rows EXCEPT ![s] = 0]
        /\ counts' = [counts EXCEPT ![Decl(s)] = @ - 1]
        /\ current' = IF last THEN 0 ELSE current
        /\ retired' = IF last THEN retired \cup {current} ELSE retired
        /\ jobs' = IF last THEN jobs \cup {current} ELSE jobs
        /\ UNCHANGED <<issued, stored>>

Commit ==
    /\ staged # 0
    /\ Add(staged) \/ Drop(staged)
    /\ staged' = 0
    /\ UNCHANGED worker

\* Host A checks under the lock. If the connection dies, host B may write
\* before A resumes. A no longer has a connection to acknowledge its job.
Capture(g) ==
    /\ staged = 0 /\ captured = 0
    /\ g \in jobs /\ g # current
    /\ captured' = g /\ locked' = TRUE
    /\ UNCHANGED <<data, staged>>

LoseConnection ==
    /\ locked
    /\ locked' = FALSE
    /\ UNCHANGED <<data, staged, captured>>

FailCleanup ==
    /\ captured # 0
    /\ captured' = 0 /\ locked' = FALSE
    /\ UNCHANGED <<data, staged>>

Collect ==
    LET target == IF Fault = "byHash" /\ ~locked /\ current # 0
                  THEN current ELSE captured
    IN  /\ captured # 0
        /\ stored' = stored \ {target}
        /\ jobs' = IF locked THEN jobs \ {captured} ELSE jobs
        /\ captured' = 0 /\ locked' = FALSE
        /\ UNCHANGED <<rows, counts, current, issued, retired, staged>>

\* Normal exhaustion is the only terminal state with an explicit self-loop.
Done ==
    /\ issued = 2 /\ current = 0 /\ jobs = {}
    /\ staged = 0 /\ captured = 0
    /\ UNCHANGED <<data, staged, worker>>

Next ==
    /\ UNCHANGED step
    /\ \/ \E s \in Slots : Stage(s)
       \/ Commit \/ Rollback
       \/ \E g \in Generations : Capture(g)
       \/ LoseConnection \/ FailCleanup \/ Collect \/ Done

\* Replay only. Constrain the same actions for the six observations in
\* #146. A violation of ReplayIncomplete proves the retry was reached.
ReplayNext ==
    /\ step' = step + 1
    /\ \/ step \in {0, 6} /\ Stage(1)
       \/ step \in {2, 4, 10} /\ Stage(2)
       \/ step \in {1, 3, 5, 7, 11} /\ Commit
       \/ step \in {8, 13} /\ Capture(1)
       \/ step = 9 /\ LoseConnection
       \/ step \in {12, 14} /\ Collect

ReplayIncomplete == step < 15

TypeOK ==
    /\ rows \in [Slots -> 0..2] /\ counts \in [Declarations -> 0..2]
    /\ issued \in 0..2 /\ current \in 0..issued
    /\ retired \subseteq 1..issued /\ stored \subseteq 1..issued
    /\ jobs \subseteq retired /\ captured \in jobs \cup {0}
    /\ staged \in 0..4 /\ locked \in BOOLEAN
    /\ (locked => (captured # 0 /\ staged = 0))

\* Recount committed fields without using the incremental updates.
References(g, d) == {s \in Slots : rows[s] = g /\ Decl(s) = d}
RegistryExact ==
    /\ (current = 0 => counts = <<0, 0>>)
    /\ \A g \in Generations, d \in Declarations :
           Cardinality(References(g, d)) = (IF g = current THEN counts[d] ELSE 0)

GenerationSafe ==
    /\ (current = 0) = (\A s \in Slots : rows[s] = 0)
    /\ \A s \in Slots : rows[s] \in {0, current}
    /\ (1..issued) \ retired = ({current} \ {0})
    /\ stored \subseteq (jobs \cup {current})

LiveBytes == \A s \in Slots : rows[s] = 0 \/ rows[s] \in stored
=============================================================================
