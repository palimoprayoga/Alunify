package id.alun.player;

import android.content.Context;
import android.content.SharedPreferences;
import android.security.keystore.KeyGenParameterSpec;
import android.security.keystore.KeyProperties;
import android.util.Base64;
import java.security.KeyStore;
import javax.crypto.Cipher;
import javax.crypto.KeyGenerator;
import javax.crypto.SecretKey;
import javax.crypto.spec.GCMParameterSpec;

/** Menyimpan login dalam bentuk terenkripsi. Kuncinya ada di Android Keystore dan tidak bisa disalin keluar. */
final class Vault {
    private static final String ALIAS = "alun-login";
    private final SharedPreferences prefs;

    Vault(Context c) { prefs = c.getSharedPreferences("login", Context.MODE_PRIVATE); }

    private static SecretKey key() throws Exception {
        KeyStore ks = KeyStore.getInstance("AndroidKeyStore");
        ks.load(null);
        SecretKey k = (SecretKey) ks.getKey(ALIAS, null);
        if (k != null) return k;
        KeyGenerator g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore");
        g.init(new KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT | KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE).build());
        return g.generateKey();
    }

    void save(String text) {
        if (text.isEmpty()) { prefs.edit().clear().commit(); return; }
        try {
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.ENCRYPT_MODE, key());
            String data = Base64.encodeToString(c.doFinal(text.getBytes("UTF-8")), Base64.NO_WRAP);
            prefs.edit().putString("iv", Base64.encodeToString(c.getIV(), Base64.NO_WRAP)).putString("data", data).commit();
        } catch (Exception e) {
            // Lebih baik minta login lagi daripada menyimpan tanpa enkripsi.
            prefs.edit().clear().commit();
        }
    }

    String load() {
        String iv = prefs.getString("iv", null), data = prefs.getString("data", null);
        if (iv == null || data == null) return "";
        try {
            Cipher c = Cipher.getInstance("AES/GCM/NoPadding");
            c.init(Cipher.DECRYPT_MODE, key(), new GCMParameterSpec(128, Base64.decode(iv, Base64.NO_WRAP)));
            return new String(c.doFinal(Base64.decode(data, Base64.NO_WRAP)), "UTF-8");
        } catch (Exception e) {
            prefs.edit().clear().commit();
            return "";
        }
    }
}
