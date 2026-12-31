package id.alun.player;

import android.annotation.SuppressLint;
import android.app.Activity;
import android.content.ActivityNotFoundException;
import android.content.Context;
import android.content.Intent;
import android.graphics.Color;
import android.net.Uri;
import android.os.Bundle;
import android.os.Process;
import android.util.Base64;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.webkit.CookieManager;
import android.webkit.JavascriptInterface;
import android.webkit.PermissionRequest;
import android.webkit.RenderProcessGoneDetail;
import android.webkit.ValueCallback;
import android.webkit.WebChromeClient;
import android.webkit.WebResourceRequest;
import android.webkit.WebSettings;
import android.webkit.WebView;
import android.webkit.WebViewClient;
import android.widget.FrameLayout;
import android.widget.TextView;
import java.security.SecureRandom;

public class MainActivity extends Activity {
    static final String HOME = "http://127.0.0.1:8888/";
    static final int BACKGROUND = 0xFF171A24;
    /** Kunci acak per proses, supaya aplikasi lain tidak bisa memakai server lokal kita. */
    private static String key;
    static MainActivity current;
    private Page web;
    private FrameLayout root;

    /** WebView yang tetap dianggap terlihat, supaya musik tidak berhenti saat layar mati. */
    static class Page extends WebView {
        Page(Context c) { super(c); }
        @Override protected void onWindowVisibilityChanged(int v) { super.onWindowVisibilityChanged(View.VISIBLE); }
    }

    @Override protected void onCreate(Bundle b) {
        super.onCreate(b);
        current = this;
        Window w = getWindow();
        w.setStatusBarColor(Color.TRANSPARENT);
        w.setNavigationBarColor(Color.TRANSPARENT);
        w.getDecorView().setSystemUiVisibility(View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION);
        root = new FrameLayout(this);
        root.setBackgroundColor(BACKGROUND);
        setContentView(root);
        if (!startCore()) {
            TextView t = new TextView(this);
            t.setText("Alunify couldn’t start because another app is using port 8888. Close it, then open Alunify again.");
            t.setTextColor(Color.WHITE);
            t.setTextSize(18);
            t.setPadding(80, 300, 80, 80);
            root.addView(t);
            return;
        }
        openPage();
    }

    private synchronized boolean startCore() {
        boolean first = key == null;
        if (first) {
            byte[] r = new byte[32];
            new SecureRandom().nextBytes(r);
            key = Base64.encodeToString(r, Base64.NO_WRAP | Base64.NO_PADDING | Base64.URL_SAFE);
        }
        final Vault vault = new Vault(getApplicationContext());
        final String saved = first ? vault.load() : "";
        if (!Core.start(saved, key)) { key = null; return false; }
        if (first) {
            Thread t = new Thread("alun-login") {
                @Override public void run() {
                    String seen = saved;
                    while (true) {
                        seen = Core.waitToken(seen);
                        vault.save(seen);
                    }
                }
            };
            t.setDaemon(true);
            t.start();
        }
        return true;
    }

    @SuppressLint("SetJavaScriptEnabled")
    private void openPage() {
        web = new Page(this);
        web.setBackgroundColor(BACKGROUND);
        web.setOverScrollMode(View.OVER_SCROLL_NEVER);
        WebSettings s = web.getSettings();
        s.setJavaScriptEnabled(true);
        s.setDomStorageEnabled(true);
        s.setMediaPlaybackRequiresUserGesture(false);
        s.setAllowFileAccess(false);
        s.setAllowContentAccess(false);
        s.setTextZoom(100);
        web.addJavascriptInterface(new Bridge(), "AlunApp");
        web.setWebChromeClient(new WebChromeClient() {
            // Hanya izin memutar lagu yang dilindungi, dan hanya untuk halaman kita serta pemutar Spotify.
            @Override public void onPermissionRequest(PermissionRequest r) {
                String from = r.getOrigin().toString();
                boolean ours = from.startsWith("http://127.0.0.1:8888") || from.startsWith("https://sdk.scdn.co");
                for (String what : r.getResources()) {
                    if (ours && PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID.equals(what)) {
                        r.grant(new String[] {what});
                        return;
                    }
                }
                r.deny();
            }
        });
        web.setWebViewClient(new WebViewClient() {
            @Override public boolean shouldOverrideUrlLoading(WebView v, WebResourceRequest r) {
                if (!r.isForMainFrame() || r.getUrl().toString().startsWith(HOME)) return false;
                open(r.getUrl());
                return true;
            }
            @Override public boolean onRenderProcessGone(WebView v, RenderProcessGoneDetail d) {
                root.removeView(web);
                web.destroy();
                openPage();
                return true;
            }
            @Override public void onPageFinished(WebView v, String url) { root.requestApplyInsets(); }
        });
        root.addView(web, new FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT));
        root.setOnApplyWindowInsetsListener(new View.OnApplyWindowInsetsListener() {
            @Override public WindowInsets onApplyWindowInsets(View v, WindowInsets i) {
                float d = getResources().getDisplayMetrics().density;
                int bottom = i.getSystemWindowInsetBottom(), bar = i.getStableInsetBottom();
                boolean keyboard = bottom > bar + 80 * d;
                FrameLayout.LayoutParams p = (FrameLayout.LayoutParams) web.getLayoutParams();
                int margin = keyboard ? bottom : 0;
                if (p.bottomMargin != margin) { p.bottomMargin = margin; web.setLayoutParams(p); }
                js("window.alunInsets&&alunInsets(" + Math.round(i.getSystemWindowInsetTop() / d) + "," + (keyboard ? 0 : Math.round(bar / d)) + ")");
                return i;
            }
        });
        CookieManager.getInstance().setCookie(HOME, "alun=" + key + "; HttpOnly; SameSite=Strict");
        CookieManager.getInstance().flush();
        web.loadUrl(HOME);
    }

    void js(String code) { if (web != null) web.evaluateJavascript(code, null); }

    private void open(Uri u) {
        String s = u.getScheme();
        if (!"https".equals(s) && !"http".equals(s)) return;
        try { startActivity(new Intent(Intent.ACTION_VIEW, u)); } catch (ActivityNotFoundException ignored) {}
    }

    @Override protected void onNewIntent(Intent i) { super.onNewIntent(i); setIntent(i); }

    @Override protected void onResume() {
        super.onResume();
        js("window.alunResume&&alunResume()");
    }

    @Override public void onBackPressed() {
        if (web == null) { finish(); return; }
        web.evaluateJavascript("window.alunBack?alunBack():false", new ValueCallback<String>() {
            @Override public void onReceiveValue(String v) { if (!"true".equals(v)) moveTaskToBack(true); }
        });
    }

    @Override protected void onDestroy() {
        if (current == this) current = null;
        if (web != null) { root.removeView(web); web.destroy(); web = null; }
        super.onDestroy();
        if (isFinishing()) {
            stopService(new Intent(this, PlayService.class));
            Process.killProcess(Process.myPid());
        }
    }

    /** Dipanggil dari halaman. Semuanya datang di luar utas utama. */
    private class Bridge {
        @JavascriptInterface public void login(final String url) {
            if (!url.startsWith("https://accounts.spotify.com/")) return;
            runOnUiThread(new Runnable() { @Override public void run() {
                // Tanpa ini Android bisa membekukan Alunify selagi Anda login di browser.
                PlayService.keep(MainActivity.this);
                open(Uri.parse(url));
            } });
        }
        @JavascriptInterface public void state(final String title, final String artist, final String art, final boolean on, final double pos, final double ms) {
            runOnUiThread(new Runnable() { @Override public void run() {
                PlayService.show(MainActivity.this, title, artist, art, on, (long) pos, (long) ms);
            } });
        }
        @JavascriptInterface public void idle() {
            runOnUiThread(new Runnable() { @Override public void run() { stopService(new Intent(MainActivity.this, PlayService.class)); } });
        }
        @JavascriptInterface public void openSpotify() {
            runOnUiThread(new Runnable() { @Override public void run() {
                Intent i = getPackageManager().getLaunchIntentForPackage("com.spotify.music");
                if (i != null) startActivity(i); else open(Uri.parse("https://open.spotify.com/"));
            } });
        }
    }
}
