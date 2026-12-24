package android.graphics;

import java.io.IOException;
import java.io.OutputStream;

/** The bytes of an image file */
public class Bitmap {
    public enum CompressFormat { PNG }

    public final byte[] file;

    Bitmap(byte[] file) {
        this.file = file;
    }

    public boolean compress(CompressFormat format, int quality, OutputStream output) {
        try {
            output.write(file);
            return true;
        } catch (IOException e) {
            return false;
        }
    }
}
