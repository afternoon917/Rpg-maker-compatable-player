package android.database;

public interface Cursor extends AutoCloseable {
    int getCount();

    boolean moveToFirst();

    boolean moveToNext();

    boolean isNull(int column);

    String getString(int column);

    long getLong(int column);

    @Override
    void close();
}
