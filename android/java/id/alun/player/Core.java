package id.alun.player;

/** Pintu ke inti Rust (libalun.so). */
final class Core {
    static { System.loadLibrary("alun"); }
    static native boolean start(String saved, String key);
    static native String waitToken(String seen);
    private Core() {}
}
