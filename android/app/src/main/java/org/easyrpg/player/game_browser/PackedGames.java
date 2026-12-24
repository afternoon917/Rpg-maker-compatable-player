package org.easyrpg.player.game_browser;

import android.content.Context;
import android.content.SharedPreferences;
import android.net.Uri;
import android.util.Log;

import androidx.documentfile.provider.DocumentFile;

import org.easyrpg.player.Helper;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/**
 * Games that come with the app: the archives in assets/games are copied into the games folder.
 * Each one is copied once, so a game that the player has removed does not come back.
 */
class PackedGames {
    private static final String ASSET_FOLDER = "games";
    private static final String UNFINISHED = ".part";

    static void copyTo(Context context, DocumentFile gamesFolder) {
        SharedPreferences done = context.getSharedPreferences("packed_games", Context.MODE_PRIVATE);
        try {
            for (String name : context.getAssets().list(ASSET_FOLDER)) {
                String key = gamesFolder.getUri() + "/" + name;
                if (!done.getBoolean(key, false)) {
                    copy(context, name, gamesFolder);
                    done.edit().putBoolean(key, true).apply();
                }
            }
        } catch (IOException | RuntimeException e) {
            // The other games can still be played. The next scan tries again
            Log.e("EasyRPG", "Cannot copy the games of the app", e);
        }
    }

    private static void copy(Context context, String name, DocumentFile gamesFolder) throws IOException {
        if (Helper.findFileUri(context, gamesFolder.getUri(), name) != null) {
            return;
        }
        // From a copy that was not finished
        DocumentFile old = Helper.findFile(context, gamesFolder.getUri(), name + UNFINISHED);
        if (old != null) {
            old.delete();
        }
        DocumentFile file = gamesFolder.createFile("application/octet-stream", name + UNFINISHED);
        if (file == null) {
            throw new IOException("Cannot create " + name);
        }
        boolean isDone = false;
        try {
            write(context, name, file.getUri());
            // Android 9 renames it and fails after that
            isDone = file.renameTo(name)
                    || !file.exists() && Helper.findFileUri(context, gamesFolder.getUri(), name) != null;
        } finally {
            if (!isDone) {
                // With a full storage no game could be saved otherwise
                file.delete();
            }
        }
        if (!isDone) {
            throw new IOException("Cannot rename " + name);
        }
    }

    private static void write(Context context, String name, Uri uri) throws IOException {
        try (InputStream in = context.getAssets().open(ASSET_FOLDER + "/" + name);
             OutputStream out = context.getContentResolver().openOutputStream(uri)) {
            byte[] buffer = new byte[1 << 16];
            for (int count; (count = in.read(buffer)) > 0; ) {
                out.write(buffer, 0, count);
            }
        }
    }
}
