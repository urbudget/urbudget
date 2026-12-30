export interface Env {
  ASSETS: Fetcher;
  DB: D1Database;
  REPORT_DB?: D1Database;
  REPORT_ERASURES?: D1Database;
  REPORT_POLICY_LIMIT?: { limit(options:{key:string}): Promise<{success:boolean}> };
  REPORT_DELETE_LIMIT?: { limit(options:{key:string}): Promise<{success:boolean}> };
  REPORT_LIMIT?: { limit(options:{key:string}): Promise<{success:boolean}> };
  REPORT_COLLECT?: string;
  REPORT_UPLOAD?: string;
  REPORT_ADMINS?: string;
  SYNC: R2Bucket;
  RELEASES: R2Bucket;
  /** Set only after the public Microsoft Store listing is verified, never on upload. */
  MICROSOFT_STORE_VERSION?: string;

  APP_URL: string;
  EMAIL_FROM: string;
  SUPPORT_EMAIL: string;
  /** "sandbox" while testing, "production" once the payment provider has approved the account. */
  BILLING_ENV: "sandbox" | "production";
  /** The Polar product id of the monthly Sync plan, the only thing UrBudget sells. */
  POLAR_PRODUCT_SYNC: string;

  POLAR_ACCESS_TOKEN?: string;
  POLAR_WEBHOOK_SECRET?: string;
  RESEND_API_KEY?: string;
  /** Server-only Google service-account JSON, authorized for app.urbudget in Play Console. */
  GOOGLE_PLAY_SERVICE_ACCOUNT?: string;
  /** Authenticated Pub/Sub push identity and exact audience for Play notifications. */
  GOOGLE_PLAY_PUSH_EMAIL?: string;
  GOOGLE_PLAY_PUSH_AUDIENCE?: string;
  /** Optional dedicated synthetic-data review account; never a normal customer's email. */
  PLAY_REVIEW_EMAIL?: string;
  /** SHA-256 of `review:<lowercase email>:<random access code>`; keep as a Worker secret. */
  PLAY_REVIEW_CODE_HASH?: string;
  /**
   * More store review accounts, as a Worker secret: a JSON object of lowercase email to SHA-256 of
   * `review:<email>:<code>`. The PLAY_REVIEW_* pair is App Review's; Google Play's reviewer has its own here.
   */
  REVIEW_ACCOUNTS?: string;
  /** Synthetic QA identities only. Same access-code hashes as REVIEW_ACCOUNTS.
   * Optional reciprocal pairs keep each store's test budgets isolated. */
  SYNC_REVIEW_FIXTURES?: string;
  SYNC_REVIEW_ENABLED?: string;
  /** Request-local constraint set after authentication, never a deployment binding. */
  reviewRecipient?: string;
  /** "1" in local development: sign-in responses include the code, and emails are only logged. */
  DEV_LOGIN_CODES?: string;
  /** Durable Object binding for live sync notifications. */
  SYNC_LIVE?: DurableObjectNamespace;
  SYNC_LIVE_ENABLED?: string;
  SYNC_SHARING_ENABLED?: string;
  /** New sponsoring owners only. Absent, invalid or zero keeps enrollment closed. */
  SYNC_SHARING_PERCENT?: string;
  /** Stop ordinary shared financial writes without stopping reads, rotation or private sync. */
  SYNC_SHARED_WRITES_PAUSED?: string;
  SYNC_ADMISSIONS_ENABLED?: string;
  /** Which budgets may move to the new format: "1" any, "updated" those of an account whose devices
   *  all have an app that opens it, and "0" none. What has moved keeps syncing. */
  SYNC_EFFECTS_ENABLED?: string;
  SYNC_LEGACY_CONVERSION_ENABLED?: string;
  SYNC_EFFECTS_PERCENT?: string;
  SYNC_IMPORT_PERCENT?: string;
  /** Private JSON map of feature names to allowed account IDs. */
  SYNC_ROLLOUT_PILOTS?: string;
  SYNC_ROLLOUT_MONITOR?: string;
  SYNC_ROLLOUT_REVISION?: string;
  SYNC_LIVE_PERCENT?: string;
  SYNC_LIVE_SHADOW?: string;
  SYNC_FAST_SAVES?: string;
  SYNC_FAST_SAVES_PERCENT?: string;
  SYNC_V2_ENABLED?: string;
  /** Emergency compatible rollback: retain v2 reads/receipts/deletion while pausing publication. */
  SYNC_V2_PUBLICATION_PAUSED?: string;

  /** The admin page sits behind Cloudflare Access: the team's domain (`<team>.cloudflareaccess.com`). */
  ACCESS_TEAM_DOMAIN?: string;
  /** The Access application's audience (AUD) tag. */
  ACCESS_AUD?: string;
  /**
   * Who may use the admin page, comma-separated; Access must let them through too. A Worker secret
   * (`npx wrangler secret put ADMIN_EMAILS`), so the addresses stay out of the repository.
   */
  ADMIN_EMAILS?: string;
  /** `owner/name` of the GitHub repository whose releases' download counts the admin page shows. */
  GITHUB_REPO?: string;
  /** Optional read-only GitHub token; unauthenticated requests share a low per-address rate limit. */
  GITHUB_TOKEN?: string;
  /**
   * Optional: the "UrBudget releases" Microsoft Entra application (Manager role in Partner Center),
   * the same one .github/workflows/store.yml signs in with, for the Store's acquisitions and installs.
   */
  MSSTORE_TENANT_ID?: string;
  MSSTORE_CLIENT_ID?: string;
  MSSTORE_CLIENT_SECRET?: string;
  /**
   * Optional: Play Console's Cloud Storage URI for reports (`gs://pubsite_prod_rev_…/`), read with
   * GOOGLE_PLAY_SERVICE_ACCOUNT for the Android app's installs on the admin page.
   */
  PLAY_REPORTS_BUCKET?: string;
  /**
   * Optional: an App Store Connect Team API key with the Sales and Reports role (not the CI key),
   * and the account's vendor number, for the iOS app's downloads on the admin page.
   */
  ASC_ISSUER_ID?: string;
  ASC_KEY_ID?: string;
  /** The whole AuthKey_<id>.p8 file. */
  ASC_PRIVATE_KEY?: string;
  ASC_VENDOR_NUMBER?: string;
}

export interface User {
  id: string;
  email: string;
  billing_customer_id: string | null;
  created_at: string;
}

export interface Session {
  id: string;
  user_id: string;
  kind: "web" | "desktop" | "link";
  device_name: string | null;
  last_seen_at: string;
  expires_at: string;
}

export type AppEnv = {
  Bindings: Env;
  Variables: { user: User; session: Session; viaCookie: boolean; admin: string };
};
