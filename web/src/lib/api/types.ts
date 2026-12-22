// JSON shapes of /api/v1 (docs/design.md §9). Mirrors the Rust structs in
// src/store/* and src/web/*; the API integration tests pin these shapes.

export type View = 'all' | 'unread' | 'starred';
export type ProxyMode = 'inherit' | 'direct' | 'proxy';
export type ProxyScheme = 'http' | 'https' | 'socks5' | 'socks5h';

export interface AuthState {
  needs_setup: boolean;
  authenticated: boolean;
  username?: string;
  csrf_token?: string;
  https: boolean;
}

export interface Folder {
  id: number;
  name: string;
  position: number;
}

export interface Feed {
  id: number;
  kind: 'feed' | 'github';
  url: string;
  site_url: string | null;
  title: string;
  source_title: string;
  user_title: string | null;
  description: string | null;
  folder_id: number | null;
  proxy_mode: ProxyMode;
  proxy_id: number | null;
  enabled: boolean;
  interval_override: number | null;
  next_fetch_at: number;
  last_fetched_at: number | null;
  last_success_at: number | null;
  error_count: number;
  last_error: string | null;
  paused_reason: string | null;
  redirect_to: string | null;
  created_at: number;
  github: GithubRef | null;
  /** Version of the stored site icon (see ui/FeedIcon.svelte); null: none. */
  icon: number | null;
  /** Fetch the full text of every new entry from the article's own page. */
  fulltext: boolean;
  /** This feed's own User-Agent; null follows the global setting. */
  user_agent: string | null;
  /** This feed's own Chinese conversion at read time; null follows the global setting. */
  zh_convert: ZhConvert | null;
  /** Public output may use this feed's translations. */
  public_translation: boolean;
  /** The feed's health as the server decides it; older servers leave it out (see `health()` in model/feeds.ts). */
  status?: FeedStatus;
  /** In the answer to a save: the server queued a fetch of this feed because of it. */
  refetch_scheduled?: boolean;
}

export type FeedStatus =
  | { is: 'pending' }
  | { is: 'ok' }
  | { is: 'failing'; errors: number; retry_at: number }
  | { is: 'auto_paused'; errors: number; reason: string }
  | { is: 'disabled' };

export type GithubKind = 'releases' | 'commits' | 'tags';

export interface GithubRef {
  owner: string;
  name: string;
  kind: GithubKind;
  branch: string | null;
  private: boolean;
}

export interface GithubToken {
  configured: boolean;
  last4: string | null;
  login: string | null;
  state: 'valid' | 'invalid' | 'unchecked' | null;
  validated_at: number | null;
  rate: { limit: number; remaining: number; reset_at: number } | null;
  cooldown_until: number | null;
}

export interface Enclosure {
  url: string;
  type?: string | null;
  length?: number | null;
}

export interface EntrySummary {
  id: number;
  feed_id: number;
  title: string;
  url: string | null;
  author: string | null;
  summary_text: string | null;
  published_at: number | null;
  sort_at: number;
  read: boolean;
  starred: boolean;
  enclosures: Enclosure[] | null;
  /** The kept translation of the title, when the list shows them. */
  title_translated?: string;
}

export interface EntryDetail extends EntrySummary {
  updated_at: number | null;
  feed_title: string;
  /** Sanitised by the server; with full_html, the only fields rendered as HTML. */
  content_html: string | null;
  /** The article's own page reduced to its text, when it was fetched. */
  full_html: string | null;
  /** Fetching the full text was already tried for this entry (and found nothing better than what the feed sent). */
  fulltext_tried?: boolean;
  /** The kept translation for the configured language and service. */
  translation?: Translation;
}

export type TranslateProvider = 'off' | 'azure' | 'openai' | 'anthropic';

/** A piece of a translated body: the translation, or the original it still is. `html` is sanitised by the server. */
export interface TranslationPart {
  html: string;
  translated: boolean;
  /** characters left to translate in it */
  chars: number;
}

/** A translation the reader asked for. */
export interface Translation {
  title: string;
  /** the body in order; a complete one is a single part. Empty: no body, or (`pending`) nothing that fits any more */
  parts: TranslationPart[];
  /** parts not translated yet */
  pending: number;
  target: string;
  provider: TranslateProvider;
  /** the model of an AI service */
  model?: string;
  /** which body was translated: what the feed sent, or the full text */
  body: 'content' | 'full';
  /** the entry changed after it was translated */
  stale: boolean;
  /** another model is set now: the reader may ask for its translation */
  model_changed: boolean;
  created_at: number;
}

/** The answer to `POST /entries/{id}/translation`: `parts` is empty when `part` says what is new. */
export interface Translated extends Translation {
  part?: { idx: number; html: string };
  /** how long the service took, when it was asked */
  elapsed_ms?: number;
}

/** What one service used this month: characters sent, and the tokens an AI service reported. */
export interface TranslationUsage {
  provider: TranslateProvider;
  chars: number;
  tokens_in: number;
  tokens_out: number;
}

/** The translation services' state: saved keys (an AI service's bound to an endpoint origin), this month's use. */
export interface TranslationStatus {
  keys: { provider: TranslateProvider; last4: string; updated_at: number; origin: string | null }[];
  month: string;
  usage: TranslationUsage[];
  cached: number;
}

/** A connection test's answer. */
export interface TranslationTest {
  text: string;
  elapsed_ms: number;
  model?: string;
  tokens_in: number;
  tokens_out: number;
}

export interface EntryPage {
  items: EntrySummary[];
  next_cursor: string | null;
  newest_cursor: string | null;
}

export interface Count {
  id: number;
  unread: number;
}

export interface Counters {
  unread: number;
  starred: number;
  feeds: Count[];
  folders: Count[];
}

export interface Proxy {
  id: number;
  name: string;
  scheme: ProxyScheme;
  host: string;
  port: number;
  username: string | null;
  has_password: boolean;
  feeds_using: number;
  is_default: boolean;
  updated_at: number;
}

export interface ProxyTest {
  ok: boolean;
  status: number | null;
  elapsed_ms: number;
  error: string | null;
}

export interface Settings {
  default_interval: number;
  default_proxy_id: number | null;
  retain_read_days: number;
  retain_unread_days: number;
  tombstone_days: number;
  keyboard_shortcuts: boolean;
  mark_read_on_open: boolean;
  page_size: number;
  fetch_favicons: boolean;
  /** null: the built-in one. */
  user_agent: string | null;
  /** Chinese conversion of titles and text at read time; a feed may name its own. */
  zh_convert: ZhConvert;
  /** Translation on request: the service (`off` hides the button), the language, Azure's region (null: global). */
  translate_provider: TranslateProvider;
  translate_target: string;
  translate_region: string | null;
  /** the list shows translated titles */
  translate_titles: boolean;
  /** The AI services: endpoint (normalised by the server) and model ('' = not set up). */
  translate_openai_base: string;
  translate_openai_model: string;
  translate_anthropic_base: string;
  translate_anthropic_model: string;
  /** What is sent while `user_agent` is null. Read-only: a PATCH must not name it. */
  default_user_agent: string;
}

/** Simplified/Traditional Chinese conversion (OpenCC tables) applied as entries are read; stored text never changes. */
export type ZhConvert = 'off' | 's2t' | 's2tw' | 's2twp' | 's2hk' | 't2s' | 'tw2sp';
export type PublicZh = ZhConvert | 'follow';
/** Whether public output uses kept translations: instead of the original, or after it. */
export type TranslateMode = 'off' | 'replace' | 'bilingual';
export type TranslateFields = 'title' | 'body' | 'both';

/** One fetch of a feed with settings to try; nothing is saved. */
export interface FeedTest {
  ok: boolean;
  status: number | null;
  elapsed_ms: number;
  /** The network error, or what is wrong with the document; null for a plain HTTP error status. */
  error: string | null;
  user_agent: string;
}

export interface Candidate {
  url: string;
  title: string | null;
}

export interface RefreshResult {
  outcome: 'updated' | 'not_modified' | 'failed' | 'skipped';
  inserted: number;
  updated: number;
  error: string | null;
  feed: Feed;
}

export interface ImportStats {
  imported: number;
  existing: number;
  failed: { url: string; error: string }[];
}

export interface SystemStatus {
  version: string;
  started_at: number;
  db_size_bytes: number;
  https: boolean;
  fetching: number;
  /** Enabled feeds that are due: waiting for a fetch slot or being fetched. */
  queued: number;
  warnings: ('kek_in_data_dir' | 'no_https')[];
}

export interface Backup {
  file: string;
  size_bytes: number;
}

export type ShowContent = 'title' | 'summary' | 'full';

export interface Collection {
  id: number;
  slug: string;
  title: string;
  description: string | null;
  enabled: boolean;
  show_content: ShowContent;
  hide_source_urls: boolean;
  noindex: boolean;
  publish_opml: boolean;
  publish_feeds: boolean;
  max_items: number;
  /** Chinese conversion of the original text: 'follow' converts as the reader does. */
  zh_convert: PublicZh;
  translate_page: TranslateMode;
  translate_feeds: TranslateMode;
  translate_fields: TranslateFields;
  feed_ids: number[];
  folder_ids: number[];
  created_at: number;
  updated_at: number;
}
