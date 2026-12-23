package com.example.app

import android.graphics.Bitmap
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient

// wry's webview client with the two things it lacks: the page's renderer
// gone, crashed or ended by the system for memory, handed to `gone`, where
// unhandled Android's WebView ends the whole app (an islands app on this
// stack, WebView 134's crash at a turn, 2026-11-23; wry#1901, open); and a
// page that failed to load, the app's start page in its place, where
// Android's own error page has no way on. Every method wry's client
// overrides passed on to it unchanged, a test in src/lib.rs holding the
// two lists the same (`the_render_guard_passes_on_all_of_wrys_client`).
class RenderGuard(
  private val wry: WebViewClient,
  private val gone: (WebView, RenderProcessGoneDetail) -> Boolean,
) : WebViewClient() {
  override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? =
    wry.shouldInterceptRequest(view, request)

  override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean =
    wry.shouldOverrideUrlLoading(view, request)

  // The app's start page: the first a webview of the app's loads.
  private var start: String? = null

  override fun onPageStarted(view: WebView, url: String, favicon: Bitmap?) {
    if (start == null) start = url.substringBefore('#')
    wry.onPageStarted(view, url, favicon)
  }

  override fun doUpdateVisitedHistory(view: WebView, url: String, isReload: Boolean) =
    wry.doUpdateVisitedHistory(view, url, isReload)

  override fun onPageFinished(view: WebView, url: String) = wry.onPageFinished(view, url)

  // The site's page not loaded (no network, no server): the start page says
  // why and tries again by itself, `#failed` telling it not to at once
  // (src-tauri/offline/start.js). Posted, so wry and the webview are done
  // with the failed load first.
  override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
    wry.onReceivedError(view, request, error)
    val back = start ?: return
    val url = request.url
    if (!request.isForMainFrame || url.scheme !in SITE_SCHEMES || url.toString().startsWith(back)) return
    view.post { view.loadUrl("$back#failed") }
  }

  override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean =
    gone(view, detail)

  private companion object {
    val SITE_SCHEMES = setOf("http", "https")
  }
}
