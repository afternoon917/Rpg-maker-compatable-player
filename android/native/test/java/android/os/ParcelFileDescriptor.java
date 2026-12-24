package android.os;

import android.content.ContentResolver;

import java.io.Closeable;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileInputStream;
import java.io.FileOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.lang.reflect.Field;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.List;

public class ParcelFileDescriptor implements Closeable {
    /** Else the garbage collector closes them, which is up to the native code */
    private static final List<Closeable> DETACHED = new ArrayList<>();

    /** Files are written through a pipe, as by apps that have them somewhere else */
    public static boolean pipes;

    private Closeable stream;
    private final FileDescriptor descriptor;

    public ParcelFileDescriptor(File file, String mode) throws IOException {
        if (mode.equals("r")) {
            FileInputStream input = new FileInputStream(file);
            stream = input;
            descriptor = input.getFD();
        } else {
            FileOutputStream output = new FileOutputStream(file, mode.equals("wa"));
            if (pipes) {
                output = pipeTo(output);
            }
            stream = output;
            descriptor = output.getFD();
        }
    }

    private static FileOutputStream pipeTo(OutputStream target) throws IOException {
        Path pipe = Files.createTempDirectory("pipe").resolve("pipe");
        try {
            new ProcessBuilder("mkfifo", pipe.toString()).start().waitFor();
        } catch (InterruptedException e) {
            throw new IOException(e);
        }
        new Thread(() -> {
            try (target; InputStream input = Files.newInputStream(pipe)) {
                int free = ContentResolver.freeBytes;
                for (int next; (next = input.read()) >= 0; ) {
                    if (free != 0) {
                        target.write(next);
                        --free;
                    }
                }
            } catch (IOException e) {
                throw new AssertionError(e);
            }
        }).start();
        FileOutputStream output = new FileOutputStream(pipe.toFile());
        Files.delete(pipe);
        Files.delete(pipe.getParent());
        return output;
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
