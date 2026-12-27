//! **How a database failed is known, and that it did** (ADR-0396): what a
//! failure says is text by the time a server logs it, and a reader's own words
//! may look like one. A process of its own, where nothing else has failed.

use pw_table_postgres::{failed_lately, note_failure, pg};

#[test]
fn a_failure_is_one_only_where_a_database_failed_so() {
    let is_known = || [failed_lately(""), failed_lately("53300")];
    assert_eq!(is_known(), [false, false]);
    // Nothing listens at port 1.
    let at_none = "host=127.0.0.1 port=1 user=none";
    let Err(e) = postgres::Client::connect(at_none, postgres::NoTls) else {
        panic!("a database at port 1")
    };
    assert!(pg(&e).starts_with("PostgreSQL: "), "{}", pg(&e));
    assert_eq!(is_known(), [true, false]);
    note_failure("53300");
    assert_eq!(is_known(), [true, true]);
}
