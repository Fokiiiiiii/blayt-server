package sh.foki.blayt;

import android.content.Intent;
import android.net.VpnService;
import android.os.Handler;
import android.os.Looper;
import android.os.ParcelFileDescriptor;
import android.os.Process;
import android.system.OsConstants;

import java.io.IOException;
import java.net.InetAddress;
import java.net.UnknownHostException;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class GameVpnService extends VpnService {
    static final String GAME = "com.genmugame.cedar";
    static volatile int state = ProgressSteps.OFF;
    private static final ExecutorService WORKER = Executors.newSingleThreadExecutor();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private ParcelFileDescriptor tun;
    private volatile boolean stopped;
    private boolean nativeActive;

    private static native void nativePrepare();
    private static native int nativeRun(int tunFd, int tcpPort, int httpPort, Resolver resolver);
    private static native void nativeStop();

    static final class Resolver {
        public byte[][] resolve(String name) {
            try {
                InetAddress[] addresses = InetAddress.getAllByName(name);
                byte[][] result = new byte[addresses.length][];
                for (int i = 0; i < addresses.length; i++) result[i] = addresses[i].getAddress();
                return result;
            } catch (UnknownHostException ex) {
                return null;
            }
        }
    }

    @Override public int onStartCommand(Intent intent, int flags, int startId) {
        if (tun != null) return START_NOT_STICKY;
        state = ProgressSteps.BOOT;
        try {
            ServiceNotice.start(this, 2, "vpn", R.string.vpn_service);
            tun = new Builder()
                .setSession(getString(R.string.app_name))
                .addAllowedApplication(GAME)
                .addAddress("10.99.0.1", 32)
                .addDnsServer("10.99.0.2")
                .addRoute("0.0.0.0", 0)
                .allowFamily(OsConstants.AF_INET6)
                .setBlocking(true)
                .setMtu(1500)
                .establish();
            if (tun == null) throw new IOException("VPN consent unavailable");
            ParcelFileDescriptor workerFd = ParcelFileDescriptor.dup(tun.getFileDescriptor());
            WORKER.execute(() -> run(workerFd));
        } catch (Exception ex) {
            failed(ex.toString());
        }
        return START_NOT_STICKY;
    }

    private void run(ParcelFileDescriptor workerFd) {
        try (workerFd) {
            Process.setThreadPriority(Process.THREAD_PRIORITY_DEFAULT);
            synchronized (this) {
                if (stopped) return;
                System.loadLibrary("blayt_android");
                nativePrepare();
                nativeActive = true;
                state = ProgressSteps.UP;
            }
            int code = nativeRun(workerFd.getFd(), ServerService.TCP_PORT, ServerService.HTTP_PORT, new Resolver());
            MAIN.post(() -> {
                if (!stopped) failed("VPN loop exited: " + code);
            });
        } catch (IOException | RuntimeException | LinkageError ex) {
            MAIN.post(() -> {
                if (!stopped) failed(ex.toString());
            });
        } finally {
            synchronized (this) {
                nativeActive = false;
            }
        }
    }

    private void failed(String error) {
        AppEvents.record(error);
        state = ProgressSteps.BAD;
        stopService(new Intent(this, ServerService.class));
        stopSelf();
    }

    @Override public void onRevoke() {
        stopService(new Intent(this, ServerService.class));
        stopSelf();
    }

    @Override public void onDestroy() {
        synchronized (this) {
            stopped = true;
            if (nativeActive) nativeStop();
        }
        if (tun != null) {
            try {
                tun.close();
            } catch (IOException ignored) {
            }
            tun = null;
        }
        state = ProgressSteps.OFF;
        stopForeground(STOP_FOREGROUND_REMOVE);
        super.onDestroy();
    }
}
