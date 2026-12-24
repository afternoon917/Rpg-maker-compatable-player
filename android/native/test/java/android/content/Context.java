package android.content;

import android.content.res.AssetManager;
import android.net.Uri;

import java.io.File;
import java.lang.reflect.Proxy;
import java.util.HashMap;
import java.util.Map;

public class Context {
    public static final int MODE_PRIVATE = 0;

    public static File files;
    public static Intent started;
    private static final Map<String, Object> PREFERENCES = new HashMap<>();
    private final ContentResolver resolver = new ContentResolver();

    public Context getApplicationContext() {
        return this;
    }

    public ContentResolver getContentResolver() {
        return resolver;
    }

    public AssetManager getAssets() {
        return new AssetManager();
    }

    public File getExternalFilesDir(String type) {
        return files;
    }

    public String getString(int id) {
        return "text " + id;
    }

    public int checkCallingOrSelfUriPermission(Uri uri, int mode) {
        return 0;
    }

    public void startActivity(Intent intent) {
        started = intent;
    }

    /** One set of values, in memory */
    public SharedPreferences getSharedPreferences(String name, int mode) {
        return proxy(SharedPreferences.class);
    }

    @SuppressWarnings("unchecked")
    private static <T> T proxy(Class<T> type) {
        ClassLoader loader = Context.class.getClassLoader();
        return (T) Proxy.newProxyInstance(loader, new Class[] {type}, (self, method, arguments) -> {
            String name = method.getName();
            if (name.equals("edit")) {
                return proxy(SharedPreferences.Editor.class);
            } else if (name.startsWith("get")) {
                return PREFERENCES.getOrDefault((String) arguments[0], arguments[1]);
            } else if (name.startsWith("put")) {
                PREFERENCES.put((String) arguments[0], arguments[1]);
                return self;
            }
            return name.equals("commit") ? true : null;
        });
    }
}
