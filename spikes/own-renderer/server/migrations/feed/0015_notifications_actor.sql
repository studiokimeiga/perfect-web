-- Who acted is someone the feed knows (ADR-0274, amended 2026-12-24): a
-- notification links to their page, so each reading of a page asks whether
-- any names its user as its actor.
CREATE INDEX notifications_actor ON notifications (actor);
