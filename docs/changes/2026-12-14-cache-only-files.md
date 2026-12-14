# The year's cache only on a file's own answers

A review of Loco 1.4.0's new `spa` middleware against our static files
(2026-12-14) found that ours put production's `static.cache_control`
(`public, max-age=31536000, immutable`) on every answer the files'
router gave, not only on files. Fixed here first.

## Why

- **`SetResponseHeaderLayer::if_not_present` with a plain value sets it on
  every answer** that has no Cache-Control of its own. The miss handler
  sets `no-store`, so a 404 was safe, but three answers were not:
  - a wrong method on a file (a POST to `/favicon.ico`): ServeDir's 405;
  - a folder without its slash (`/pkg`): ServeDir's 307 to `/pkg/`;
  - an error answered by the files' router itself (a file that could not
    be read): our 500.
- **A cache between** (a CDN, a company proxy) may keep a 405 or a 307
  for a year, `immutable`, long after the cause is fixed. A browser was
  mostly saved by the error page, which replaces a non-HTML error with
  `no-store`; a 307 and a non-browser client were not.
- Loco's `spa` sets its cache only on a success or a 304, which showed it.

## What changed

| File | Change |
|---|---|
| `src/controllers/not_found.rs` | The cache layer is handed a closure: the configured value only on 200, 206 and 304, none otherwise (tower-http's `MakeHeaderValue` takes `FnMut(&Response) -> Option<HeaderValue>`) |
| `config/production.yaml` | The comment says only a file's own answers carry the value |
| `tests/requests/files.rs` | `site_over`, the site over a test folder, shared by both tests; `only_a_files_answer_is_cached_a_year` |

## Gotchas

- **206 and 304 keep the value.** A range of a file and a revalidation are
  the file's own answers; dropping the header there would let a cache
  revalidate an immutable file.
- **Not a config change.** The value and its tests in `tests/config.rs`
  stay; only which answers carry it changed.

## Tests

- `only_a_files_answer_is_cached_a_year`: 200, 206 and 304 carry the
  value; a POST's 405 and a folder's 307 carry none. Red before the fix
  (the 405 cached a year), green after.
- `a_file_is_cached_as_configured_and_its_bucket_refuses_uncached`: as
  before, through `site_over`.
