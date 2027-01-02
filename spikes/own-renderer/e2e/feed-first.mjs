// Where the posts the feed begins with are: `p1` and `p3` of the feed whose data is the
// host's Rust, and below zero, where no reader's post is ever numbered, on the feed
// over its own tables (ADR-0456), which `PW_E2E_TABLES_APP=feed` runs.
const onTables = process.env.PW_E2E_TABLES_APP === "feed";

/** "Hello, feed.", which is answered. */
export const FIRST_POST = onTables ? "/post/p-9" : "/post/p1";
/** The answer to its answer. */
export const THIRD_POST = onTables ? "/post/p-7" : "/post/p3";
