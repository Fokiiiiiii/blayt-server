package sh.foki.blayt;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.ByteArrayOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.net.HttpURLConnection;
import java.net.URI;
import java.net.URISyntaxException;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.function.BooleanSupplier;
import java.util.stream.Stream;

final class GameDataUpdater {
    static final String COMMIT = ".commit";
    private static final String PREFIX = "data/master/";
    private static final int MAX_FILE = 64 << 20;

    private GameDataUpdater() { }

    static String run(Path data, Path staging, BooleanSupplier cancelled) {
        try {
            String message = update(data, staging, cancelled);
            if (message != null) record("MasterData: " + message);
            return message;
        } catch (IOException | org.json.JSONException | URISyntaxException ex) {
            String msg = "MasterData update skipped: " + ex.getMessage();
            record(msg);
            return msg;
        } finally {
            try {
                deleteTree(staging);
            } catch (IOException ignored) {
            }
        }
    }

    private static void record(String message) {
        AppEvents.record(message);
        android.util.Log.w("Blayt", message);
    }

    private static String update(Path data, Path staging, BooleanSupplier cancelled)
        throws IOException, org.json.JSONException, URISyntaxException {
        String repo = BuildConfig.UPDATE_REPOSITORY;
        Path marker = data.resolve(COMMIT);
        if (!Files.isRegularFile(marker)) return null;
        String current = new String(Files.readAllBytes(marker), StandardCharsets.US_ASCII).trim();
        String latest = new String(get(
            "https://api.github.com/repos/" + repo + "/commits/main",
            "application/vnd.github.sha",
            256
        ), StandardCharsets.US_ASCII).trim();
        if (latest.length() != 40 || latest.equals(current)) return null;

        Map<String, String> before = tree(repo, current);
        Map<String, String> after = tree(repo, latest);
        List<String> removed = new ArrayList<>();
        List<String> changed = new ArrayList<>();
        for (Map.Entry<String, String> entry : after.entrySet()) {
            if (!entry.getValue().equals(before.get(entry.getKey()))) changed.add(entry.getKey());
        }
        for (String path : before.keySet()) {
            if (!after.containsKey(path)) removed.add(path);
        }
        if (changed.isEmpty() && removed.isEmpty()) {
            Files.write(marker, latest.getBytes(StandardCharsets.US_ASCII));
            return null;
        }

        deleteTree(staging);
        Files.createDirectories(staging);
        for (String relative : changed) {
            if (cancelled.getAsBoolean()) throw new IOException("Stopped");
            Path target = staging.resolve(relative).normalize();
            if (!target.startsWith(staging)) throw new IOException("Invalid path");
            Files.createDirectories(target.getParent());
            String url = new URI(
                "https",
                "raw.githubusercontent.com",
                "/" + repo + "/" + latest + "/" + PREFIX + relative,
                null
            ).toASCIIString();
            byte[] body = get(url, "application/octet-stream", MAX_FILE);
            if (!blobSha(body).equals(after.get(relative))) {
                throw new IOException("Hash mismatch: " + relative);
            }
            Files.write(target, body);
        }
        for (String relative : removed) {
            Path target = data.resolve(relative).normalize();
            if (target.startsWith(data) && !target.equals(marker)) Files.deleteIfExists(target);
        }
        for (String relative : changed) {
            Path target = data.resolve(relative).normalize();
            Files.createDirectories(target.getParent());
            Files.move(staging.resolve(relative), target, StandardCopyOption.REPLACE_EXISTING);
        }
        Files.write(marker, latest.getBytes(StandardCharsets.US_ASCII));
        return current.substring(0, 7) + " -> " + latest.substring(0, 7) + " (" + changed.size() + " files)";
    }

    private static Map<String, String> tree(String repo, String commit) throws IOException, org.json.JSONException {
        String url = "https://api.github.com/repos/" + repo + "/git/trees/" + commit + "?recursive=1";
        JSONObject root = new JSONObject(new String(get(url, "application/vnd.github+json", 8 << 20), StandardCharsets.UTF_8));
        if (root.optBoolean("truncated", false)) throw new IOException("Tree truncated");
        JSONArray items = root.getJSONArray("tree");
        Map<String, String> result = new HashMap<>();
        for (int i = 0; i < items.length(); i++) {
            JSONObject item = items.getJSONObject(i);
            if (!"blob".equals(item.optString("type"))) continue;
            String path = item.getString("path");
            if (path.startsWith(PREFIX)) {
                result.put(path.substring(PREFIX.length()), item.getString("sha"));
            }
        }
        return result;
    }

    private static byte[] get(String url, String accept, int limit) throws IOException {
        HttpURLConnection conn = (HttpURLConnection) new URL(url).openConnection();
        conn.setConnectTimeout(8000);
        conn.setReadTimeout(15000);
        conn.setRequestProperty("Accept", accept);
        conn.setRequestProperty("User-Agent", "BlaytAndroid/0.1");
        int code = conn.getResponseCode();
        if (code < 200 || code >= 300) throw new IOException("HTTP " + code);
        try (InputStream in = conn.getInputStream(); ByteArrayOutputStream out = new ByteArrayOutputStream()) {
            byte[] buf = new byte[16384];
            for (int n; (n = in.read(buf)) != -1; ) {
                if (out.size() + n > limit) throw new IOException("Response too large");
                out.write(buf, 0, n);
            }
            return out.toByteArray();
        } finally {
            conn.disconnect();
        }
    }

    private static String blobSha(byte[] body) {
        try {
            MessageDigest md = MessageDigest.getInstance("SHA-1");
            md.update(("blob " + body.length + "\0").getBytes(StandardCharsets.US_ASCII));
            byte[] digest = md.digest(body);
            StringBuilder sb = new StringBuilder(digest.length * 2);
            for (byte b : digest) sb.append(String.format("%02x", b & 0xff));
            return sb.toString();
        } catch (NoSuchAlgorithmException ex) {
            throw new IllegalStateException(ex);
        }
    }

    private static void deleteTree(Path path) throws IOException {
        if (!Files.exists(path)) return;
        try (Stream<Path> paths = Files.walk(path)) {
            for (Path item : paths.sorted(Comparator.reverseOrder()).toArray(Path[]::new)) Files.delete(item);
        }
    }
}
