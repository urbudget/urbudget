-- Feature requests and problems: what people asked for (or we found ourselves) and where each
-- one stands. The admin page's Requests tab and `npm run requests` read and change them.
-- Short numeric ids, so a request can be named in a commit or a chat: "request 3".
CREATE TABLE requests (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL DEFAULT 'feature' CHECK (kind IN ('feature', 'problem')),
  title TEXT NOT NULL CHECK (length(title) BETWEEN 1 AND 200),
  details TEXT NOT NULL DEFAULT '' CHECK (length(details) <= 4000),
  -- Comma-separated, in this order: desktop, android, ios, web. Empty when it isn't known.
  platforms TEXT NOT NULL DEFAULT '' CHECK (length(platforms) <= 40),
  status TEXT NOT NULL DEFAULT 'new' CHECK (status IN ('new', 'planned', 'building', 'shipped', 'declined')),
  -- The release it went out in, such as "iOS 1.0.9, Android 1.0.10".
  shipped_in TEXT NOT NULL DEFAULT '' CHECK (length(shipped_in) <= 200),
  created_at TEXT NOT NULL,
  updated_at TEXT NOT NULL
);
CREATE INDEX requests_status ON requests(status, updated_at);

-- One person asking once. Their email is kept only to tell them when it ships (told_at), and
-- support removes an ask when its person asks (the privacy policy says so). Nothing here is
-- linked to an account.
CREATE TABLE request_asks (
  id INTEGER PRIMARY KEY,
  request_id INTEGER NOT NULL REFERENCES requests(id) ON DELETE CASCADE,
  asked_at TEXT NOT NULL,
  source TEXT NOT NULL CHECK (source IN ('email', 'app_store', 'google_play', 'us', 'other')),
  name TEXT NOT NULL DEFAULT '' CHECK (length(name) <= 200),
  contact TEXT NOT NULL DEFAULT '' CHECK (length(contact) <= 320),
  -- Which app they were using, such as "iOS 1.0.8".
  app_version TEXT NOT NULL DEFAULT '' CHECK (length(app_version) <= 100),
  words TEXT NOT NULL DEFAULT '' CHECK (length(words) <= 4000),
  told_at TEXT
);
CREATE INDEX request_asks_request ON request_asks(request_id, asked_at);
