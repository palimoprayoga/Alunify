package id.alun.player;

import android.app.Notification;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.PowerManager;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URL;

/** Notifikasi dan tombol layar kunci, sekaligus menjaga musik tetap hidup saat layar mati. */
public class PlayService extends Service {
    private static final String CHANNEL = "music";
    private static final int MEDIA = 2, IMMUTABLE = 0x04000000;
    private static PlayService me;
    private static String title = "", artist = "", art = "";
    private static boolean on;
    private static long pos, ms, at;
    private final Handler ui = new Handler(Looper.getMainLooper());
    private MediaSession session;
    private PowerManager.WakeLock awake;
    private Bitmap cover;
    private String coverOf = "";
    private final Runnable rest = new Runnable() { @Override public void run() { if (!on) stopSelf(); } };

    static void show(Context c, String t, String a, String img, boolean playing, long p, long d) {
        title = t; artist = a; art = img; on = playing; pos = p; ms = d;
        at = android.os.SystemClock.elapsedRealtime();
        if (me != null) me.refresh(); else if (playing) keep(c);
    }

    static void keep(Context c) {
        try {
            Intent i = new Intent(c, PlayService.class);
            if (Build.VERSION.SDK_INT >= 26) Context.class.getMethod("startForegroundService", Intent.class).invoke(c, i);
            else c.startService(i);
        } catch (Exception ignored) {
            // Android menolak kalau Alunify sedang tidak di depan. Musiknya tetap jalan.
        }
    }

    @Override public IBinder onBind(Intent i) { return null; }

    @Override public void onCreate() {
        super.onCreate();
        me = this;
        if (Build.VERSION.SDK_INT >= 26) {
            try {
                Class<?> ch = Class.forName("android.app.NotificationChannel");
                Object o = ch.getConstructor(String.class, CharSequence.class, int.class).newInstance(CHANNEL, "Now playing", 2);
                NotificationManager.class.getMethod("createNotificationChannel", ch).invoke(getSystemService(NOTIFICATION_SERVICE), o);
            } catch (Exception ignored) {}
        }
        session = new MediaSession(this, "Alunify");
        session.setFlags(MediaSession.FLAG_HANDLES_MEDIA_BUTTONS | MediaSession.FLAG_HANDLES_TRANSPORT_CONTROLS);
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { ask("play", 0); }
            @Override public void onPause() { ask("pause", 0); }
            @Override public void onSkipToNext() { ask("next", 0); }
            @Override public void onSkipToPrevious() { ask("prev", 0); }
            @Override public void onSeekTo(long p) { ask("seek", p); }
        });
        awake = ((PowerManager) getSystemService(POWER_SERVICE)).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "alun:play");
        awake.setReferenceCounted(false);
    }

    @Override public int onStartCommand(Intent i, int flags, int id) {
        if (i != null && i.getAction() != null) ask(i.getAction(), 0);
        refresh();
        return START_NOT_STICKY;
    }

    private void ask(String what, long p) {
        MainActivity a = MainActivity.current;
        if (a != null) a.js("window.alunDo&&alunDo('" + what + "'," + p + ")");
    }

    private Notification.Action button(int icon, String name, String what) {
        PendingIntent p = PendingIntent.getService(this, what.hashCode(), new Intent(this, PlayService.class).setAction(what),
                PendingIntent.FLAG_UPDATE_CURRENT | IMMUTABLE);
        return new Notification.Action.Builder(icon, name, p).build();
    }

    private void refresh() {
        ui.removeCallbacks(rest);
        if (on) awake.acquire(); else { if (awake.isHeld()) awake.release(); ui.postDelayed(rest, 10 * 60 * 1000); }
        boolean song = !title.isEmpty();
        if (song) {
            MediaMetadata.Builder m = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
                    .putLong(MediaMetadata.METADATA_KEY_DURATION, ms);
            if (cover != null && coverOf.equals(art)) m.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, cover);
            session.setMetadata(m.build());
            session.setPlaybackState(new PlaybackState.Builder()
                    .setActions(PlaybackState.ACTION_PLAY | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_PLAY_PAUSE
                            | PlaybackState.ACTION_SKIP_TO_NEXT | PlaybackState.ACTION_SKIP_TO_PREVIOUS | PlaybackState.ACTION_SEEK_TO)
                    .setState(on ? PlaybackState.STATE_PLAYING : PlaybackState.STATE_PAUSED, pos, on ? 1f : 0f, at).build());
            session.setActive(true);
            if (!coverOf.equals(art)) fetch(art);
        }
        Notification n = build(song);
        try {
            if (Build.VERSION.SDK_INT >= 29)
                Service.class.getMethod("startForeground", int.class, Notification.class, int.class).invoke(this, 1, n, MEDIA);
            else startForeground(1, n);
        } catch (Exception e) {
            ((NotificationManager) getSystemService(NOTIFICATION_SERVICE)).notify(1, n);
        }
    }

    private Notification build(boolean song) {
        Notification.Builder b = null;
        if (Build.VERSION.SDK_INT >= 26) {
            try { b = Notification.Builder.class.getConstructor(Context.class, String.class).newInstance(this, CHANNEL); } catch (Exception ignored) {}
        }
        if (b == null) b = new Notification.Builder(this);
        Intent open = new Intent(this, MainActivity.class).setFlags(Intent.FLAG_ACTIVITY_NEW_TASK | Intent.FLAG_ACTIVITY_SINGLE_TOP);
        b.setSmallIcon(R.drawable.note).setContentIntent(PendingIntent.getActivity(this, 0, open, IMMUTABLE))
                .setVisibility(Notification.VISIBILITY_PUBLIC).setOngoing(on).setShowWhen(false)
                .setContentTitle(song ? title : "Alunify").setContentText(song ? artist : "Waiting for you to sign in");
        if (song) {
            if (cover != null && coverOf.equals(art)) b.setLargeIcon(cover);
            b.addAction(button(android.R.drawable.ic_media_previous, "Previous", "prev"))
                    .addAction(on ? button(android.R.drawable.ic_media_pause, "Pause", "pause") : button(android.R.drawable.ic_media_play, "Play", "play"))
                    .addAction(button(android.R.drawable.ic_media_next, "Next", "next"))
                    .setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken()).setShowActionsInCompactView(0, 1, 2));
        }
        return b.build();
    }

    private void fetch(final String url) {
        coverOf = url;
        cover = null;
        if (!url.startsWith("https://")) return;
        new Thread() {
            @Override public void run() {
                Bitmap got = null;
                try {
                    HttpURLConnection c = (HttpURLConnection) new URL(url).openConnection();
                    c.setConnectTimeout(8000);
                    c.setReadTimeout(8000);
                    InputStream in = c.getInputStream();
                    try { got = BitmapFactory.decodeStream(in); } finally { in.close(); }
                } catch (Exception ignored) {}
                final Bitmap b = got;
                ui.post(new Runnable() { @Override public void run() {
                    if (b != null && me == PlayService.this && coverOf.equals(url)) { cover = b; refresh(); }
                } });
            }
        }.start();
    }

    @Override public void onTaskRemoved(Intent i) {
        // Digeser dari daftar aplikasi terbuka berarti berhenti.
        stopSelf();
        MainActivity a = MainActivity.current;
        if (a != null) a.finish();
    }

    @Override public void onDestroy() {
        me = null;
        ui.removeCallbacksAndMessages(null);
        if (awake.isHeld()) awake.release();
        session.release();
        super.onDestroy();
    }
}
