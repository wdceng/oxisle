// The page's `theme-color` that holds now, for the Android app's status bar
// (MainActivity.kt, `paintStatusBar`): the site's one, or, in an app with a
// dark scheme, the one whose media query matches. None where no tag does.

/**
 * @returns {string | null}
 */
function themeColor() {
  for (const tag of document.querySelectorAll('meta[name="theme-color"]')) {
    if (
      tag instanceof HTMLMetaElement &&
      (!tag.media || matchMedia(tag.media).matches)
    ) {
      return tag.content;
    }
  }
  return null;
}
