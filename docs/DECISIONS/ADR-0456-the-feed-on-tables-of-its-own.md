# ADR-0456: the feed on tables of its own

Status: proposed 2026-12-26. L7 of `docs/NEXT.md`: the feed's port.

The feed's data is 1,500 lines of Rust in the host, in memory and again in
PostgreSQL. A program's tables (ADR-0440) are meant to be all it needs.
`examples/feed-tables` is the feed page for page, over tables it declares.

## Decided

1. **It is built beside the feed**, and takes its place only when the same
   browser specs pass on it, in memory and on PostgreSQL.
2. **Six tables.** `People`, `Posts`, `Likes` and `Follows` are public; each row
   is its writer's. `Messages` is its sender's, shared with its receiver.
   `Marks`, how far a reader has read, is the reader's alone.
3. **One sequence orders everything**: a post, a like, a follow, a message and a
   mark each take the next number of `Posts`, so one mark says what is unread
   of all of them.
4. **A person likes a post once.** Each press added a like until now.
5. **Notifications are read, not written**: they are the likes, replies and
   follows that name the reader. One that is taken back is told of no more, as
   an unfollow is. They were rows of their own until now.
6. **A follow's timeline is a window** (`Follows ... window posts`) on
   `opener`, which is a post's author, and no one where it is a reply.
7. **What the feed begins with has numbers below zero** (`/post/p-9`), which
   nothing allocates, so no post of a reader's can meet one.
8. **A deployment's first rows are a file it names**, `PW_TABLES_FIRST_ROWS`: a
   list of `{"into": table, "row": {..}}`, inserted by the tables' own inserts
   once in a database's life (G2's `seed_once`). A row that is refused, a table
   the program does not declare, and a program with no tables each stop the
   start.
9. **An id has a text, a handle has none**: `capability.text_of(id)`. A handle in
   an interpolated string is refused as before.

## Two faults in the checker it found

- `Posts.Post { .. }`, a record by a path to its type, lost its name where it was
  lowered. `pw check` held its fields to nothing and gave its value no type; only
  `pw build` refused it. The path is kept, and the record is checked.
- `Note { .. }`, of a type nothing declares, passed wherever nothing read its
  value. It is PW0021.

## Not yet

- Images, and deleting a post with its replies, which waits for deletes across
  owners (G3).
- The feed's specs on it, its scale, and the removal of the hand-written layers.
