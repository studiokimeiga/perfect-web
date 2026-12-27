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
  value. It is PW0021. The rule reads names that open with a capital: `cleanup { }`,
  a clause whose block is empty, is parsed as a record too.

## Images, and deleting

10. **The command decides about an attached image, not the page.** `post` refuses
    where the session attached one, since it wants its words (`Undescribed`);
    `post_image` takes them.
11. **A post is its author's to delete, and its row goes with the image it kept.**
    What answers it is other people's and stays stored: no command may delete
    another's row until deletes cross owners (G3). No page shows it. A reply is
    shown, answered or liked only where every post above it still is.
12. **A notification goes with what it tells of**: the post, the post that
    answers, or the thread's first post.

## Held by

`just e14-feed-tables`: the host's tests on memory and on PostgreSQL, the feed's
five browser specs on both, and planted faults. The specs are the feed's own. Only
the addresses of its first posts differ (`e2e/feed-first.mjs`).

The first server test of order found the home page listing its oldest post first,
which 129 browser tests had passed over. `posts_are_listed_newest_first` holds it.

## Not yet

- Replies under a deleted post stay in the database, out of sight, until G3.
- A notification of a reply whose middle ancestor alone was deleted is still
  listed, and its link says that there is no such post.
- The feed at scale, and the removal of the hand-written layers. More than 70 files
  name the hand-written feed, so that is a change of its own.
