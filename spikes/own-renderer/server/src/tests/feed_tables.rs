//! **The feed over tables it declares** (ADR-0456): what is its own of them, in
//! memory and on PostgreSQL alike. Its pages, and all that they show, are the feed's
//! browser specs' to witness (`playwright.tables.config.mjs`).
use super::tables::Asserted;
use super::*;
use serde_json::json;

/// The feed as `feed-tables.sh` builds it, with what it begins with.
fn on_each(schema: &str, witness: impl Fn(&Server)) {
    let (_dir, out) = super::tables::built(&["examples/feed-tables"], &[]);
    let rows = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../examples/feed-tables/first-rows.json");
    let first = crate::first_rows::FirstRows::at(&rows).asserted("its first rows");
    let served = |database: Option<&crate::tables_pg::Database>| {
        let tables = crate::first_rows::layer(&out, database, Some(&first)).asserted("a layer");
        Server::from_build_served(out.clone(), out.clone(), None, None, tables).asserted("served")
    };
    witness(&served(None));
    if let Some(url) = super::tables_pg::database() {
        let schema = super::tables_pg::Schema::new(&url, schema);
        witness(&served(Some(&schema.database())));
    }
}

fn user(s: &Server, session: &str) -> String {
    s.identity.principals().user_of(session)
}

/// `session` asks for `command`: whether it committed, and what it answered.
fn does(s: &Server, session: &str, command: &str, of: &[serde_json::Value]) -> (bool, String) {
    static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let asked = ASKED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let command = format!("feed.app.{command}");
    match s.command_answer(&command, session, of, Some(&format!("i-{asked}"))) {
        Ok(answered) => (answered.committed, format!("{answered:?}")),
        Err(why) => (false, why),
    }
}

fn did(s: &Server, session: &str, command: &str, of: &[serde_json::Value]) -> String {
    let (committed, said) = does(s, session, command, of);
    assert!(committed, "{command}: {said}");
    said
}

/// The page at `path`, as `session` is shown it.
fn shown(s: &Server, session: &str, path: &str) -> String {
    let answer: String = fetched_as(s, path, Some(session))
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    visible(&answer)
}

/// The posts the page at `path` links to, in its order, each once.
fn linked(s: &Server, session: &str, path: &str) -> Vec<String> {
    let answer: String = fetched_as(s, path, Some(session))
        .into_iter()
        .map(|(_, c)| c)
        .collect();
    let mut found: Vec<String> = Vec::new();
    for after in answer.split("href=\"/post/").skip(1) {
        let id = after.split('"').next().unwrap_or_default().to_string();
        if !found.contains(&id) {
            found.push(id);
        }
    }
    found
}

/// The id of the newest post `session`'s timeline shows.
fn newest(s: &Server, session: &str) -> String {
    let shown = linked(s, session, "/");
    assert!(!shown.is_empty(), "a post");
    shown[0].clone()
}

/// **A person likes a post once**, whatever they press; another's is another's.
#[test]
fn a_person_likes_a_post_once() {
    on_each("feedlikes", |s| {
        did(s, "a", "post", &[json!("Once each")]);
        let id = newest(s, "a");
        let likes = |says: &str| {
            let text = shown(s, "b", &format!("/post/{id}"));
            assert!(text.contains(says), "{says}: {text}");
        };
        for _ in 0..3 {
            did(s, "b", "like", &[json!(id)]);
        }
        likes("0 replies · 1 like ");
        did(s, "c", "like", &[json!(id)]);
        likes("0 replies · 2 likes ");
    });
}

/// **A post is its author's to delete**, and what answers it is shown no more: not
/// its page, nor its place in a notification, nor may it be answered or liked.
#[test]
fn a_deleted_post_takes_its_answers_out_of_sight() {
    on_each("feeddelete", |s| {
        did(s, "a", "post", &[json!("To be gone")]);
        let post = newest(s, "a");
        did(s, "b", "like", &[json!(post)]);
        did(s, "b", "reply", &[json!(post), json!("An answer")]);
        let answer = linked(s, "b", &format!("/post/{post}"))
            .into_iter()
            .find(|id| *id != post);
        assert!(answer.is_some(), "its thread links to its answer");
        let answer = answer.unwrap_or_default();
        did(s, "a", "reply", &[json!(answer), json!("And back")]);
        assert!(shown(s, "a", "/notifications").contains("2 unread"));
        assert!(shown(s, "b", "/notifications").contains("1 unread"));

        let (committed, said) = does(s, "b", "delete", &[json!(post)]);
        assert!(!committed, "another's: {said}");
        assert!(shown(s, "b", "/").contains("To be gone"));
        did(s, "a", "delete", &[json!(post)]);

        for path in [format!("/post/{post}"), format!("/post/{answer}")] {
            let text = shown(s, "b", &path);
            assert!(text.starts_with("HTTP/1.1 404"), "{path}: {text}");
        }
        for (command, of) in [
            ("like", vec![json!(answer)]),
            ("reply", vec![json!(answer), json!("Still here?")]),
        ] {
            let (_, said) = does(s, "c", command, &of);
            assert!(
                said.contains("not-found") || said.contains("NotFound"),
                "{said}"
            );
        }
        for session in ["a", "b"] {
            let told = shown(s, session, "/notifications");
            assert!(told.contains("0 unread"), "{session}: {told}");
            assert!(!told.contains("your post"), "{session}: {told}");
        }
    });
}

/// **A follow told of is a follow there is**: taken back, it is told of no more.
#[test]
fn an_unfollow_takes_its_notification_back() {
    on_each("feedfollow", |s| {
        did(s, "a", "post", &[json!("Follow me")]);
        let of = [json!(user(s, "a"))];
        did(s, "b", "follow", &of);
        assert!(shown(s, "a", "/notifications").contains("1 unread"));
        did(s, "b", "unfollow", &of);
        assert!(shown(s, "a", "/notifications").contains("0 unread"));
    });
}

/// **One mark says what is unread of everything**: what comes after it, of any kind.
#[test]
fn a_mark_reads_what_came_before_it_and_no_more() {
    on_each("feedmark", |s| {
        did(s, "a", "post", &[json!("Read me")]);
        let post = newest(s, "a");
        did(s, "b", "like", &[json!(post)]);
        did(s, "b", "follow", &[json!(user(s, "a"))]);
        assert!(shown(s, "a", "/notifications").contains("2 unread"));
        did(s, "a", "mark_read", &[]);
        assert!(shown(s, "a", "/notifications").contains("0 unread"));
        // A like pressed again is the like it was, and is not told of again.
        did(s, "b", "like", &[json!(post)]);
        assert!(shown(s, "a", "/notifications").contains("0 unread"));
        did(s, "b", "reply", &[json!(post), json!("Later")]);
        assert!(shown(s, "a", "/notifications").contains("1 unread"));
    });
}

/// **A message is between two**: whom the receiver does not follow and never heard
/// from may send none, and no third reader is shown one.
#[test]
fn a_message_is_between_two() {
    on_each("feedmessage", |s| {
        did(s, "a", "post", &[json!("Here")]);
        did(s, "b", "post", &[json!("Here too")]);
        let (a, b) = (user(s, "a"), user(s, "b"));
        let to = |who: &str| [json!(who), json!("Between us")];
        assert!(!does(s, "a", "send", &to(&b)).0, "b follows no one");
        did(s, "b", "follow", &[json!(a)]);
        did(s, "a", "send", &to(&b));
        assert!(!does(s, "a", "send", &to(&a)).0, "to oneself");
        assert!(shown(s, "b", "/messages").contains("Between us"));
        for path in [
            "/messages".to_string(),
            format!("/messages/{a}"),
            format!("/messages/{b}"),
        ] {
            assert!(!shown(s, "c", &path).contains("Between us"), "{path}");
        }
        // Having heard from a, b may answer.
        did(s, "b", "send", &to(&a));
    });
}

/// **The newest first**, on the timeline, on that of whom a reader follows, theirs
/// among them, and on a person's page; and no answer among them.
#[test]
fn posts_are_listed_newest_first() {
    on_each("feedorder", |s| {
        for (who, text) in [("a", "One"), ("b", "Two"), ("a", "Three"), ("c", "Four")] {
            did(s, who, "post", &[json!(text)]);
        }
        let all = linked(s, "a", "/");
        did(s, "c", "reply", &[json!(all[0]), json!("Not listed")]);
        did(s, "b", "follow", &[json!(user(s, "a"))]);
        let order = |path: &str, texts: &[&str]| {
            let text = shown(s, "b", path);
            let at: Vec<Option<usize>> =
                texts.iter().map(|t| text.find(&format!(" {t} "))).collect();
            assert!(at.iter().all(Option::is_some), "{path}: {text}");
            assert!(at.is_sorted(), "{path}: {text}");
            assert!(!text.contains("Not listed"), "{path}: {text}");
        };
        order("/", &["Four", "Three", "Two", "One", "Hello, feed."]);
        order("/following", &["Three", "Two", "One"]);
        order(&format!("/user/{}", user(s, "a")), &["Three", "One"]);
    });
}

/// **Who writes much hides no one**: one message before two hundred and ten from
/// another is still listed, still counted and still there to read.
#[test]
fn who_writes_much_hides_no_one() {
    on_each("feedcrowd", |s| {
        for (who, text) in [("a", "Ada here"), ("b", "Ben here"), ("c", "Cy here")] {
            did(s, who, "post", &[json!(text)]);
        }
        let ben = user(s, "b");
        did(s, "b", "follow", &[json!(user(s, "a"))]);
        did(s, "b", "follow", &[json!(user(s, "c"))]);
        did(s, "a", "send", &[json!(ben), json!("Only once")]);
        for n in 0..210 {
            did(s, "c", "send", &[json!(ben), json!(format!("Again {n}."))]);
        }
        let text = shown(s, "b", "/messages");
        assert!(text.contains("Only once"), "{text}");
        assert!(text.contains("211 unread messages"), "{text}");
        assert!(text.contains("Again 209."), "{text}");
        assert!(!text.contains("Again 208."), "{text}");
    });
}

/// **What is gone takes no one's place**: a deleted post's likes, however many and
/// however new, hide no like of a post that is there, and are not counted.
#[test]
fn a_deleted_posts_likes_take_no_ones_place() {
    on_each("feedplaces", |s| {
        did(s, "a", "post", &[json!("Stays")]);
        let stays = newest(s, "a");
        did(s, "a", "post", &[json!("Goes")]);
        let goes = newest(s, "a");
        did(s, "b", "like", &[json!(stays)]);
        for n in 0..25 {
            did(s, &format!("reader-{n}"), "like", &[json!(goes)]);
        }
        assert!(shown(s, "a", "/notifications").contains("26 unread"));
        did(s, "a", "delete", &[json!(goes)]);
        let text = shown(s, "a", "/notifications");
        assert!(text.contains("1 unread"), "{text}");
        assert!(text.contains("liked your post"), "{text}");
        // Nor do those of an answer whose thread another reader took away.
        did(s, "c", "post", &[json!("Another's")]);
        let anothers = newest(s, "c");
        did(s, "a", "reply", &[json!(anothers), json!("Liked by many")]);
        let answer = linked(s, "a", &format!("/post/{anothers}"));
        let answer = answer.into_iter().find(|id| *id != anothers);
        for n in 0..25 {
            did(s, &format!("reader-{n}"), "like", &[json!(answer)]);
        }
        did(s, "c", "delete", &[json!(anothers)]);
        let text = shown(s, "a", "/notifications");
        assert!(text.contains("1 unread"), "{text}");
        assert!(text.contains("liked your post"), "{text}");
    });
}

/// **What a page counts and lists has room**: the most that each may hold is shown,
/// and a page that shows one is still made.
#[test]
fn the_most_a_page_holds_is_shown() {
    on_each("feedmost", |s| {
        did(s, "a", "post", &[json!("Liked by all")]);
        // Another's page, since one of their own is read again after each command.
        let post = newest(s, "b");
        let me = user(s, "a");
        // Two hundred written to, as many others heard from, and 300 of each kind.
        for n in 0..300 {
            let other = format!("reader-{n}");
            did(s, &other, "like", &[json!(post)]);
            did(s, &other, "reply", &[json!(post), json!("An answer")]);
            did(s, &other, "follow", &[json!(me)]);
        }
        for n in 0..200 {
            let writer = format!("writer-{n}");
            did(s, &writer, "post", &[json!("One of many")]);
            did(s, "a", "follow", &[json!(user(s, &writer))]);
            did(s, &writer, "send", &[json!(me), json!("To you")]);
            let to = user(s, &format!("reader-{n}"));
            did(s, "a", "send", &[json!(to), json!("From me")]);
        }
        assert!(shown(s, "a", "/notifications").contains("900 unread"));
        assert!(shown(s, "a", "/").contains("900 unread"));
        let text = shown(s, "a", "/messages");
        assert!(text.contains("200 unread messages"), "{text}");
        assert_eq!(text.matches("From me").count(), 200, "{text}");
        assert_eq!(text.matches("To you").count(), 200, "{text}");
        // And a timeline as far as anyone reads it.
        for n in 0..800 {
            let writer = format!("writer-{}", n % 200);
            did(s, &writer, "post", &[json!("One of many")]);
        }
        shown(s, "a", "/");
        let doc = latest(&s.pending.lock().asserted("pages"), "a");
        let key = BTreeMap::from([("shown".to_string(), json!(1000))]);
        let read = s.read_keyed("a", "feed", 1, doc.1, &key, &|| false);
        assert!(matches!(read, Ok(KeyOutcome::Applied)), "a longer list");
        let sent = super::notifications::told(s, &doc);
        let more = sent.matches("One of many").count();
        assert!(more >= 980, "the rest of them: {more}");
    });
}

/// **A mark is at what was there to read, and takes no number of its own**: one
/// after a number that another host has given out, and not yet written, would pass
/// over what that host writes.
#[test]
fn a_mark_takes_no_number() {
    on_each("feedseen", |s| {
        let number = |id: String| id[1..].parse::<i64>().unwrap_or_default();
        did(s, "a", "post", &[json!("First")]);
        let first = number(newest(s, "a"));
        did(s, "b", "follow", &[json!(user(s, "a"))]);
        did(s, "a", "send", &[json!(user(s, "b")), json!("Hello")]);
        did(s, "a", "mark_read", &[]);
        did(s, "b", "read_conversation", &[json!(user(s, "a"))]);
        did(s, "b", "read_conversation", &[json!("nobody")]);
        assert!(shown(s, "a", "/notifications").contains("0 unread"));
        assert!(shown(s, "b", "/messages").contains("0 unread messages"));
        did(s, "a", "post", &[json!("Second")]);
        // The follow took one, and the message another.
        assert_eq!(number(newest(s, "a")), first + 3);
    });
}

/// **A post has one address**: its number written another way is no post's.
#[test]
fn a_post_has_one_address() {
    on_each("feedaddress", |s| {
        did(s, "a", "post", &[json!("Here")]);
        let post = newest(s, "a");
        for other in [
            post.replace('p', "p0"),
            "p-09".into(),
            "p0".into(),
            "p".into(),
        ] {
            let text = shown(s, "a", &format!("/post/{other}"));
            assert!(text.starts_with("HTTP/1.1 404"), "{other}: {text}");
            assert!(!does(s, "b", "like", &[json!(other)]).1.contains("Here"));
        }
        assert!(shown(s, "a", &format!("/post/{post}")).starts_with("HTTP/1.1 200"));
    });
}

/// **A thread is always there to read**: it takes 500 posts, and 60 above one, and
/// says that it is full, where a page of more could not be made.
#[test]
fn a_thread_that_is_full_is_still_read() {
    on_each("feedfull", |s| {
        did(s, "a", "post", &[json!("Wide")]);
        let wide = newest(s, "a");
        // The longest a reply may be, in characters of four bytes each.
        let long = format!("An answer.{}", "\u{1F600}".repeat(270));
        let answers = |to: &str| does(s, "b", "reply", &[json!(to), json!(long)]);
        for n in 1..500 {
            assert!(answers(&wide).0, "answer {n}");
        }
        let (committed, said) = answers(&wide);
        assert!(!committed && said.contains("full"), "{said}");
        let page = shown(s, "c", &format!("/post/{wide}"));
        assert!(page.contains("499 replies"), "{page}");

        did(s, "a", "post", &[json!("Deep")]);
        let deep = newest(s, "a");
        let mut last = deep[1..].parse::<i64>().unwrap_or_default();
        for n in 1..=60 {
            assert!(answers(&format!("p{last}")).0, "answer {n}");
            last += 1;
        }
        let (committed, said) = answers(&format!("p{last}"));
        assert!(!committed && said.contains("full"), "{said}");
        let page = shown(s, "c", &format!("/post/{deep}"));
        assert_eq!(page.matches("An answer.").count(), 60);
        // It is the depth that is full, not the thread.
        assert!(answers(&deep).0);
    });
}

/// **An image wants words**, and it is the command that knows of one: a post without
/// them is refused while the session has an image attached, and keeps it there.
#[test]
fn an_attached_image_wants_words() {
    on_each("feedimage", |s| {
        let image = super::uploads::fixture("six-by-four.png");
        let said = super::uploads::attach(s, "a", &image);
        assert!(said.starts_with("http/1.1 303"), "{said}");
        let (committed, said) = does(s, "a", "post", &[json!("No words")]);
        assert!(!committed && said.contains("undescribed"), "{said}");
        // Another reader has none attached.
        did(s, "b", "post", &[json!("No image")]);
        let html = |path: &str| -> String {
            let parts = fetched_as(s, path, Some("a"));
            parts.into_iter().map(|(_, c)| c).collect()
        };
        assert!(!html("/").contains("No words"));
        assert!(!html("/").contains("class=\"photo\""));
        did(
            s,
            "a",
            "post_image",
            &[json!("With words"), json!("Six by four")],
        );
        let home = html("/");
        assert!(home.contains("With words") && home.contains("alt=\"Six by four\""));
        // It went with that post, so the next has none to describe.
        did(s, "a", "post", &[json!("After it")]);
    });
}
