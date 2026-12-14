package sh.foki.blayt;

import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.List;

final class AppEvents {
    private static final int MAX = 64;
    private static final ArrayDeque<String> LOGS = new ArrayDeque<>(MAX);

    private AppEvents() { }

    static synchronized void record(String line) {
        if (line == null || line.isEmpty()) return;
        if (LOGS.size() >= MAX) LOGS.removeFirst();
        LOGS.addLast(line);
    }

    static synchronized List<String> snapshot() {
        return new ArrayList<>(LOGS);
    }
}
