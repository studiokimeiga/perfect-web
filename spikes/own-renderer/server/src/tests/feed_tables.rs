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
