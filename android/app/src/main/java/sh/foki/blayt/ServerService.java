package sh.foki.blayt;

import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.os.IBinder;
import android.os.PowerManager;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.io.RandomAccessFile;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.util.Comparator;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.stream.Stream;
import java.util.zip.ZipEntry;
import java.util.zip.ZipInputStream;

public final class ServerService extends Service {
    static final int HTTP_PORT = 3000;
    static final int TCP_PORT = 32011;
    static final String LOG = "server.log";
    private static final int LOG_LIMIT = 1 << 20;
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    static volatile int state = ProgressSteps.OFF;
    private volatile boolean cancelled;
    private boolean started;
    private Process process;
    private PowerManager.WakeLock wakeLock;

    @Override public IBinder onBind(Intent intent) { return null; }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (!started) {
            started = true;
            state = ProgressSteps.BOOT;
            PowerManager pm = getSystemService(PowerManager.class);
            if (pm != null && wakeLock == null) {
                wakeLock = pm.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "blayt:server");
                wakeLock.acquire();
            }
            ServiceNotice.start(this, 1, "server", R.string.server_service);
            WORKER.execute(this::supervise);
        }
        return START_NOT_STICKY;
    }

    private void supervise() {
        File log = new File(getFilesDir(), LOG);
        boolean updateChecked = false;
        while (!cancelled) {
            state = ProgressSteps.BOOT;
            Process child = null;
            Thread reader = null;
            try {
                Path files = getFilesDir().toPath();
                Path data = prepareData(this, files, () -> cancelled);
                if (cancelled) break;
                if (!updateChecked && settings(this).getBoolean("auto_update_data", true)) {
                    updateChecked = true;
                    GameDataUpdater.run(data, files.resolve("gamedata-update"), () -> cancelled);
                    if (cancelled) break;
                }
                ProcessBuilder command = command(files, data);
                synchronized (this) {
                    if (cancelled) break;
                    process = child = command.start();
                }
                Process running = child;
                reader = new Thread(() -> capture(running, log), "blayt-server-output");
                reader.start();
                while (!cancelled && child.isAlive() && !ready()) Thread.sleep(100);
                if (!cancelled && child.isAlive()) state = ProgressSteps.UP;
                int status = child.waitFor();
                if (!cancelled) AppEvents.record("Server exited: " + status);
            } catch (IOException | RuntimeException ex) {
                if (!cancelled) AppEvents.record("Server: " + ex);
            } catch (InterruptedException ex) {
                Thread.currentThread().interrupt();
                break;
            } finally {
                synchronized (this) {
                    if (child != null && child.isAlive()) child.destroyForcibly();
                    process = null;
                }
                if (reader != null) {
                    try {
                        reader.join();
                    } catch (InterruptedException ex) {
                        Thread.currentThread().interrupt();
                    }
                }
            }
            if (cancelled) break;
            state = ProgressSteps.BAD;
            try {
                Thread.sleep(2000);
            } catch (InterruptedException ex) {
                Thread.currentThread().interrupt();
                break;
            }
        }
        state = ProgressSteps.OFF;
        stopSelf();
    }

    private ProcessBuilder command(Path files, Path data) {
        String executable = new File(getApplicationInfo().nativeLibraryDir, "libblayt_server.so").getPath();
        ProcessBuilder pb = new ProcessBuilder(executable);
        pb.directory(files.toFile());
        pb.redirectErrorStream(true);
        Map<String, String> env = pb.environment();
        env.put("BLAYT_DB_PATH", files.resolve("blayt.redb").toString());
        env.put("BLAYT_MASTER_DIR", data.toString());
        env.put("BLAYT_HTTP_ADDR", "127.0.0.1:" + HTTP_PORT);
        env.put("BLAYT_TCP_ADDR", "127.0.0.1:" + TCP_PORT);
        env.put("BLAYT_GRANT_ALL_MAXED", settings(this).getBoolean("grant_all_maxed", true) ? "1" : "0");
        return pb;
    }

    static SharedPreferences settings(Context context) {
        return context.getSharedPreferences("blayt_settings", Context.MODE_PRIVATE);
    }

    private static boolean ready() {
        return portOpen(TCP_PORT) && portOpen(HTTP_PORT);
    }

    private static boolean portOpen(int port) {
        try (Socket socket = new Socket()) {
            socket.connect(new InetSocketAddress("127.0.0.1", port), 150);
            return true;
        } catch (IOException ex) {
            return false;
        }
    }

    static Path prepareData(Context context, Path files, java.util.function.BooleanSupplier cancelled)
        throws IOException {
        String version;
        try (InputStream in = context.getAssets().open("gamedata.version")) {
            byte[] bytes = new byte[64];
            int n = 0;
            for (int read; n < bytes.length && (read = in.read(bytes, n, bytes.length - n)) > 0; ) {
                n += read;
            }
            if (n <= 0 || n == bytes.length) throw new IOException("Invalid GameData version");
            version = new String(bytes, 0, n, StandardCharsets.US_ASCII).trim();
        }
        Path data = files.resolve("gamedata");
        Path marker = data.resolve(".version");
        if (Files.isRegularFile(marker)
            && version.equals(new String(Files.readAllBytes(marker), StandardCharsets.US_ASCII))) {
            Path commit = data.resolve(GameDataUpdater.COMMIT);
            if (!Files.exists(commit)) {
                try (InputStream in = context.getAssets().open("gamedata.commit")) {
                    Files.copy(in, commit);
                } catch (IOException ignored) {
                }
            }
            return data;
        }
        Path staging = files.resolve("gamedata-staging");
        deleteTree(staging);
        Files.createDirectories(staging);
        try (ZipInputStream zip = new ZipInputStream(context.getAssets().open("gamedata.zip"))) {
            byte[] buffer = new byte[65536];
            for (ZipEntry entry; (entry = zip.getNextEntry()) != null; ) {
                Path target = staging.resolve(entry.getName()).normalize();
                if (!target.startsWith(staging)) throw new IOException("Invalid GameData archive");
                if (entry.isDirectory()) {
                    Files.createDirectories(target);
                } else {
                    Files.createDirectories(target.getParent());
                    try (var out = Files.newOutputStream(target)) {
                        for (int n; (n = zip.read(buffer)) != -1; ) {
                            if (cancelled.getAsBoolean()) throw new IOException("GameData extraction stopped");
                            out.write(buffer, 0, n);
                        }
                    }
                }
            }
        }
        Files.write(staging.resolve(".version"), version.getBytes(StandardCharsets.US_ASCII));
        try (InputStream in = context.getAssets().open("gamedata.commit")) {
            Files.copy(in, staging.resolve(GameDataUpdater.COMMIT));
        } catch (IOException ignored) {
        }
        deleteTree(data);
        return Files.move(staging, data, StandardCopyOption.ATOMIC_MOVE);
    }

    private static void deleteTree(Path path) throws IOException {
        if (!Files.exists(path)) return;
        try (Stream<Path> paths = Files.walk(path)) {
            for (Path item : paths.sorted(Comparator.reverseOrder()).toArray(Path[]::new)) Files.delete(item);
        }
    }

    private static void capture(Process child, File log) {
        try (InputStream in = child.getInputStream(); RandomAccessFile out = new RandomAccessFile(log, "rw")) {
            byte[] buffer = new byte[8192];
            for (int n; (n = in.read(buffer)) != -1; ) {
                long len = out.length();
                if (len + n > LOG_LIMIT) {
                    byte[] tail = new byte[(int) Math.min(len, LOG_LIMIT / 2)];
                    out.seek(len - tail.length);
                    out.readFully(tail);
                    out.seek(0);
                    out.write(tail);
                    out.setLength(tail.length);
                } else {
                    out.seek(len);
                }
                out.write(buffer, 0, n);
            }
        } catch (IOException ex) {
            if (child.isAlive()) AppEvents.record("Server log: " + ex);
        }
    }

    @Override public synchronized void onDestroy() {
        cancelled = true;
        if (process != null) process.destroyForcibly();
        if (wakeLock != null && wakeLock.isHeld()) {
            wakeLock.release();
        }
        wakeLock = null;
        state = ProgressSteps.OFF;
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
}
