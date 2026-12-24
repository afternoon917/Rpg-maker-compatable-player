package android.util;

public class Log {
    public static int i(String tag, String text) {
        return 0;
    }

    public static int w(String tag, String text) {
        return e(tag, text);
    }

    public static int e(String tag, String text) {
        System.err.println(tag + ": " + text);
        return 0;
    }

    public static int e(String tag, String text, Throwable error) {
        return e(tag, text + ": " + error);
    }
}
