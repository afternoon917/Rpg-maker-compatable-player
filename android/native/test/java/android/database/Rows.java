package android.database;

import java.util.List;

public class Rows implements Cursor {
    private final List<Object[]> rows;
    private int row = -1;

    public Rows(List<Object[]> rows) {
        this.rows = rows;
    }

    @Override
    public int getCount() {
        return rows.size();
    }

    @Override
    public boolean moveToFirst() {
        row = 0;
        return !rows.isEmpty();
    }

    @Override
    public boolean moveToNext() {
        return ++row < rows.size();
    }

    @Override
    public boolean isNull(int column) {
        return rows.get(row)[column] == null;
    }

    @Override
    public String getString(int column) {
        return rows.get(row)[column].toString();
    }

    @Override
    public long getLong(int column) {
        return (long) rows.get(row)[column];
    }

    @Override
    public void close() {
    }
}
