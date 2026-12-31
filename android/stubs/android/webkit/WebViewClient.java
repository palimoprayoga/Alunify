package android.webkit;

/** Hanya untuk kompilasi: fungsi yang belum ada di android.jar 23. Tidak ikut masuk APK. */
public class WebViewClient {
    public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) { return false; }
    public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) { return false; }
    public void onPageFinished(WebView v, String url) {}
}
