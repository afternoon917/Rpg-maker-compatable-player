package android.os;

import java.io.Closeable;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.lang.reflect.Field;
import java.util.ArrayList;
import java.util.List;

public class ParcelFileDescriptor implements Closeable {
    /** Else the garbage collector closes them, which is up to the native code */
    private static final List<Closeable> DETACHED = new ArrayList<>();

    private Closeable stream;
    private final FileDescriptor descriptor;

    public ParcelFileDescriptor(File file, String mode) throws IOException {
        if (mode.equals("r")) {
            FileInputStream input = new FileInputStream(file);
            stream = input;
            descriptor = input.getFD();
        } else {
            FileOutputStream output = new FileOutputStream(file, mode.equals("wa"));
            stream = output;
            descriptor = output.getFD();
        }
    }

    public int detachFd() {
        DETACHED.add(stream);
        stream = null;
        try {
            Field number = FileDescriptor.class.getDeclaredField("fd");
            number.setAccessible(true);
            return number.getInt(descriptor);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    @Override
    public void close() throws IOException {
        if (stream != null) {
            stream.close();
        }
    }
}
