package android.provider;

import android.content.ContentResolver;
import android.content.Context;
import android.net.Uri;

import java.io.File;
import java.io.FileNotFoundException;
import java.io.IOException;

public class DocumentsContract {
    public static class Document {
        public static final String COLUMN_DOCUMENT_ID = "document_id";
        public static final String COLUMN_DISPLAY_NAME = "_display_name";
        public static final String COLUMN_MIME_TYPE = "mime_type";
        public static final String COLUMN_SIZE = "_size";
        public static final String COLUMN_FLAGS = "flags";
        public static final String MIME_TYPE_DIR = ContentResolver.FOLDER;
    }

    public static boolean isDocumentUri(Context context, Uri uri) {
        return uri.toString().contains("/document/");
    }

    public static String getTreeDocumentId(Uri uri) {
        return Uri.decode(uri.toString().split("/")[4]);
    }

    public static String getDocumentId(Uri uri) {
        return Uri.decode(uri.toString().split("/")[6]);
    }

    public static Uri buildDocumentUriUsingTree(Uri uri, String document) {
        String tree = uri.toString().replaceFirst("(/tree/[^/]*).*", "$1");
        return Uri.parse(tree + "/document/" + Uri.encode(document));
    }

    public static Uri buildChildDocumentsUriUsingTree(Uri uri, String document) {
        return Uri.parse(buildDocumentUriUsingTree(uri, document) + "/children");
    }

    public static Uri createDocument(ContentResolver resolver, Uri folder, String type, String name)
            throws IOException {
        ContentResolver.count("create " + name, folder);
        File file = unique(ContentResolver.file(folder), name);
        boolean isDone = type.equals(Document.MIME_TYPE_DIR) ? file.mkdir() : file.createNewFile();
        return isDone ? buildDocumentUriUsingTree(folder, getDocumentId(folder) + "/" + file.getName()) : null;
    }

    public static Uri renameDocument(ContentResolver resolver, Uri uri, String name) throws IOException {
        ContentResolver.count("rename " + name, uri);
        if (!ContentResolver.canRename) {
            throw new UnsupportedOperationException("Rename not supported");
        }
        File file = ContentResolver.file(uri);
        File target = unique(file.getParentFile(), name);
        if (!file.renameTo(target)) {
            throw new IllegalStateException("Failed to rename to " + target);
        }
        if (ContentResolver.failsAfterRename) {
            throw new FileNotFoundException("Missing file for " + uri);
        }
        return buildDocumentUriUsingTree(uri, getDocumentId(uri).replaceFirst("[^/]*$", "") + target.getName());
    }

    public static boolean deleteDocument(ContentResolver resolver, Uri uri) throws IOException {
        ContentResolver.count("delete", uri);
        if (!ContentResolver.file(uri).delete()) {
            throw new IllegalStateException("Failed to delete " + uri);
        }
        return true;
    }


    /** Android never replaces a file, it takes another name. */
    private static File unique(File folder, String name) {
        File file = new File(folder, name);
        for (int i = 1; file.exists(); ++i) {
            int dot = name.lastIndexOf('.');
            int end = dot < 0 ? name.length() : dot;
            file = new File(folder, name.substring(0, end) + " (" + i + ")" + name.substring(end));
        }
        return file;
    }
}
