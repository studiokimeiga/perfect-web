# ADR-0456: the feed on tables of its own

Status: proposed 2026-12-26. L7 of `docs/NEXT.md`: the feed's port.

The feed's data is 1,500 lines of Rust in the host, in memory and again in
PostgreSQL. A program's tables (ADR-0440) are meant to be all it needs.
`examples/feed-tables` is the feed page for page, over tables it declares.

## Decided

1. **It is built beside the feed**, and takes its place only when the same
   browser specs pass on it, in memory and on PostgreSQL.
2. **Seven tables, and the images' own.** `People`, `Posts`, `Likes` and `Follows`
   are public; each row is its writer's. `Messages` and `Talks` are the sender's,
   shared with the receiver. `Marks`, how far a reader has read, is the reader's alone.
3. **One sequence orders everything**: a post, a like, a follow and a message each
   take the next number of `Posts`, so one mark says what is unread of the first
   three. A program has one shared sequence.
4. **A mark is at the newest a reader could see**, and takes no number. One that took
   the next would pass over what another host had numbered and not yet written.
5. **A person likes a post once.** Each press added a like until now.
6. **Notifications are read, not written**: they are the likes, replies and
   follows that name the reader. Likes and replies come by two windows of `Posts`
   (`window likes from Likes ... on id to tells`), so they are of posts that are
   there: a reader's own deleted post's take no other's place, however many. The list
   is made of the newest 300 of each kind, which the count is of too, so those of a
   thread whose first post another reader deleted, which are left out after they are
   read, hide others only past 300. One taken back is told of no more. They were rows
   of their own until now.
7. **Who has written to whom is a row each way** (`Talks`), kept at its newest
   message. A list made from the newest messages would let one person who writes
   much hide everyone else.
8. **A follow's timeline is a window** (`Follows ... window posts`) on
   `opener`, which is a post's author, and no one where it is a reply.
9. **A thread takes 500 posts, and 60 above one.** The next reply is refused (`Full`)
   and the page says so. A page shows a thread whole, so without a bound anyone could
   add replies until it answered 503 to everyone.
10. **What the feed begins with has numbers below zero** (`/post/p-9`), which
    nothing allocates, so no post of a reader's can meet one.
11. **A deployment's first rows are a file it names**, `PW_TABLES_FIRST_ROWS`: a
    list of `{"into": table, "row": {..}}`, inserted by the tables' own inserts
    once in a database's life, at the first start that names a file. A row that is
    refused, a table the program does not declare, and a program with no tables each
    stop the start, and what is said of it holds no row. The rest of the start is
    checked after them: they stay in where that refuses. The file is read at every
    start, so it is taken out of the settings once it is in.
12. **An id has a text, a handle has none**: `capability.text_of(id)`. A handle in
    an interpolated string is refused as before.
13. **The command decides about an attached image, not the page.** `post` refuses
    where the session attached one, since it wants its words (`Undescribed`);
    `post_image` takes them. With none attached it posts the text alone, where the
    hand-written feed refused.
14. **A post is its author's to delete, and its row goes with the image it kept.**
    Its likes and what answers it stay stored: no command may delete another's row
    until deletes cross owners (G3). No page of posts shows them. A reply is shown,
    answered or liked only where every post above it still is. A notification is held to
    its own post and to the first of its thread, not to those between, since a whole
    thread would be read for each.

## Three faults in the compiler it found

- `Posts.Post { .. }`, a record by a path to its type, lost its name where it was
  lowered. `pw check` held its fields to nothing and gave its value no type; only
  `pw build` refused it. The path is kept, and the record is checked.
- `Note { .. }`, of a type nothing declares, passed wherever nothing read its
  value. It is PW0021. A bare name is read where it opens with a capital:
  `cleanup { }`, a clause whose block is empty, is parsed as a record too. The name of
  a sum's case is still let through.
- A function of the program's own could be given no map and no set: the build refused
  each as another type than its own. It could always be given a list.

## Measured

2026-12-26, a debug build in memory, replies of 70 characters. A search of the whole
thread for each reply made the page fail between 350 and 400 replies. Built with maps in
one pass it answers 700 in 1.2 s and fails by 800; one under another, it answers 125 and
fails by 150, a value's depth being bounded. At 500 replies of the longest text that may
be posted, it answers, on both layers.

No page searches a list for each of its rows, which the first timelines and the list of
conversations did. With 300 unread of each kind, 200 people written to and 200 others
heard from, and a timeline of 1,000 posts, each answers, on both layers.

## Held by

`just e14-feed-tables`: the host's tests on memory and on PostgreSQL, the feed's
five browser specs on both and two of its own, and planted faults. The five are
the hand-written feed's, unchanged. Only the addresses of its first posts differ (`e2e/feed-first.mjs`).

The first server test of order found the home page listing its oldest post first, which
the feed's browser specs had passed over. `posts_are_listed_newest_first` holds it.

## Not yet

- What a deleted post leaves in the database, until G3.
- The feed on two hosts at once, tried only by reading: a like, a reply or a follow whose number another host
  gave out before the reader's newest, and which is written after it is read, is taken
  as read.
- The removal of the hand-written layers. More than 70 files name them, so that is a
  change of its own.
