-- Money and star ratings from the stores' own reports, for the admin page.
--
-- store_sales: the App Store's daily Summary Sales Reports (the same ones store_counts' 'appstore'
-- downloads come from), their rows of the Sync subscription added up per day, country, kind and
-- currencies. kind is 'new' (a first paid period), 'renewal', 'free' (a period at no charge, such
-- as an offer code) or 'refund' (units given back; their amounts are negative). `sales` is what
-- people paid (Customer Price, tax included where Apple collects it) in customer_currency, and
-- `proceeds` what Apple pays after its commission and those taxes (Developer Proceeds) in
-- proceeds_currency. The *_usd columns are the same amounts in US cents at that day's exchange
-- rate (Frankfurter), null when no rate was found. A day fetched again replaces its rows, since
-- Apple may correct a day. store_counts' 'appstore' 'sync' row marks a day as read for these.
CREATE TABLE store_sales (
  store TEXT NOT NULL,
  day TEXT NOT NULL,
  country TEXT NOT NULL,
  kind TEXT NOT NULL,
  customer_currency TEXT NOT NULL,
  proceeds_currency TEXT NOT NULL,
  units INTEGER NOT NULL,
  sales REAL NOT NULL,
  proceeds REAL NOT NULL,
  sales_usd INTEGER,
  proceeds_usd INTEGER,
  PRIMARY KEY (store, day, country, kind, customer_currency, proceeds_currency)
);

-- store_ratings: the apps' star ratings as the stores show them. 'appstore': one row per App
-- Store country (storefront), from Apple's public lookup (averageUserRating, userRatingCount),
-- checked a few countries an hour; `count` is 0 and `average` null where the app has no ratings
-- or isn't sold. 'play': one row, country '', from Play Console's monthly ratings report: the
-- "Total Average Rating" on its latest day (`as_of`), with no count, since the report has none.
CREATE TABLE store_ratings (
  store TEXT NOT NULL,
  country TEXT NOT NULL,
  average REAL,
  count INTEGER,
  as_of TEXT,
  checked_at TEXT NOT NULL,
  PRIMARY KEY (store, country)
);
