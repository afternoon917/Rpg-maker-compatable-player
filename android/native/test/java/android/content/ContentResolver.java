package android.content;

import android.database.Cursor;
import android.database.Rows;
import android.net.Uri;
import android.os.ParcelFileDescriptor;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.FilterOutputStream;
import java.io.IOException;
import java.io.OutputStream;
import java.nio.file.Files;
import java.util.ArrayList;
import java.util.List;

/**
 * The storage of a phone as the provider of Android shows it, in a folder of the PC: the document
 * "primary:easyrpg/games" is the folder primary/easyrpg/games there.
 */
public class ContentResolver {
    public static final String FOLDER = "vnd.android.document/directory";

    public static File storage;
    /** Every call to the provider */
    public static final List<String> calls = new ArrayList<>();
    /** The call after so many others throws an exception, negative for never. */
    public static int callsUntilError = -1;
    /** All after it, too, as if the app had been closed there */
    public static boolean isLast;
    /** Not every provider can give a file another name. */
    public static boolean canRename = true;
    /** Android 9 gives a file its new name, then looks for the old one and throws. */
    public static boolean failsAfterRename;
    /** How much fits into {@link #openOutputStream} and pipes, negative for everything */
    public static int freeBytes = -1;

    public static void count(String call, Uri uri) {
        calls.add(call + " " + Uri.decode(uri.toString().replaceAll(".*/document/", "")));
        if (callsUntilError >= 0 && callsUntilError-- == 0) {
            callsUntilError = isLast ? 0 : -1;
            throw new IllegalStateException("The provider has gone");
        }
    }

    /** Like FileSystemProvider: outside of the tree or missing is an error of the caller. */
    public static File file(Uri uri) {
        String[] parts = uri.toString().split("/");
        String tree = Uri.decode(parts[4]);
        String document = parts.length > 6 ? Uri.decode(parts[6]) : tree;
        File file = new File(storage, document.replaceFirst(":", "/"));
        boolean isBelow = document.equals(tree) || tree.endsWith(":") && document.startsWith(tree)
                || document.startsWith(tree + "/");
        if (!isBelow) {
            throw new SecurityException(document + " is not a descendant of " + tree);
        }
        if (!file.exists() || parts.length > 8 || document.contains("//")) {
            throw new IllegalArgumentException("Failed to determine if " + document + " is child");
        }
        return file;
    }

    public Cursor query(Uri uri, String[] columns, String where, String[] values, String order) {
        count("query", uri);
        File[] files = {file(uri)};
        if (uri.toString().endsWith("/children")) {
            files = files[0].listFiles();
        }
        List<Object[]> rows = new ArrayList<>();
        for (File file : files == null ? new File[0] : files) {
            rows.add(row(file, columns));
        }
        return new Rows(rows);
    }

    private static Object[] row(File file, String[] columns) {
        Object[] row = new Object[columns.length];
        for (int i = 0; i < columns.length; ++i) {
            row[i] = switch (columns[i]) {
                case "document_id" -> storage.toPath().relativize(file.toPath()).toString()
                        .replaceFirst("/", ":");
                case "_display_name" -> file.getName();
                case "mime_type" -> file.isDirectory() ? FOLDER : "application/octet-stream";
                case "_size" -> file.length();
                case "flags" -> 0xFFL;
                default -> throw new IllegalArgumentException(columns[i]);
            };
        }
        return row;
    }

    public ParcelFileDescriptor openFileDescriptor(Uri uri, String mode) throws IOException {
        count("open " + mode, uri);
        File file = file(uri);
        if (!mode.equals("r") && !file.exists()) {
            throw new FileNotFoundException();
        }
        return new ParcelFileDescriptor(file, mode);
    }

    public OutputStream openOutputStream(Uri uri) throws IOException {
        count("open w", uri);
        OutputStream file = Files.newOutputStream(file(uri).toPath());
        return freeBytes < 0 ? file : new FilterOutputStream(file) {
            private int free = freeBytes;

            @Override
            public void write(byte[] bytes, int offset, int length) throws IOException {
                out.write(bytes, offset, Math.min(length, free));
                if (free < length) {
                    throw new IOException("No space left on device");
                }
                free -= length;
            }
        };
    }
}
