package sh.foki.blayt;

import android.Manifest;
import android.app.Activity;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.graphics.Color;
import android.graphics.Typeface;
import android.net.VpnService;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.View;
import android.view.ViewGroup;
import android.view.WindowManager;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.Switch;
import android.widget.TextView;

import java.io.File;
import java.io.IOException;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

public final class MainActivity extends Activity {
    private static final int REQUEST_VPN = 1001;
    private static final int REQUEST_NOTIFY = 1002;
    private static final ExecutorService UPDATER = Executors.newSingleThreadExecutor();
    private final Handler handler = new Handler(Looper.getMainLooper());
    private TextView statusText;
    private TextView gameText;
    private TextView logText;
    private Button playButton;
    private Button stopButton;
    private Button updateButton;
    private boolean launchPending;
    private boolean launching;

    private final Runnable poller = new Runnable() {
        @Override public void run() {
            refreshUi();
            handler.postDelayed(this, 500);
        }
    };

    @Override protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        getWindow().addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON);
        buildUi();
        if (Build.VERSION.SDK_INT >= 33
            && checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED) {
            requestPermissions(new String[] { Manifest.permission.POST_NOTIFICATIONS }, REQUEST_NOTIFY);
        }
    }

    @Override protected void onResume() {
        super.onResume();
        handler.post(poller);
    }

    @Override protected void onPause() {
        handler.removeCallbacks(poller);
        super.onPause();
    }

    private void buildUi() {
        ScrollView scroll = new ScrollView(this);
        scroll.setBackgroundColor(Color.parseColor("#14161A"));
        LinearLayout root = new LinearLayout(this);
        root.setOrientation(LinearLayout.VERTICAL);
        int pad = dp(20);
        root.setPadding(pad, dp(36), pad, pad);
        scroll.addView(root, new ViewGroup.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        ));

        TextView title = new TextView(this);
        title.setText(R.string.app_name);
        title.setTextColor(Color.WHITE);
        title.setTextSize(TypedValue.COMPLEX_UNIT_SP, 28);
        title.setTypeface(Typeface.DEFAULT_BOLD);
        root.addView(title);

        statusText = new TextView(this);
        statusText.setTextColor(Color.parseColor("#B8C0CC"));
        statusText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 15);
        root.addView(statusText, marginTop(8));

        gameText = new TextView(this);
        gameText.setTextColor(Color.parseColor("#8A94A6"));
        gameText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 13);
        root.addView(gameText, marginTop(4));

        LinearLayout actions = new LinearLayout(this);
        actions.setOrientation(LinearLayout.HORIZONTAL);
        root.addView(actions, marginTop(16));

        playButton = new Button(this);
        playButton.setText(R.string.play);
        playButton.setBackgroundColor(Color.parseColor("#FF7A64"));
        playButton.setTextColor(Color.parseColor("#14161A"));
        playButton.setTypeface(Typeface.DEFAULT_BOLD);
        playButton.setOnClickListener(v -> onPlayClicked());
        LinearLayout.LayoutParams playLp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        playLp.rightMargin = dp(8);
        actions.addView(playButton, playLp);

        stopButton = new Button(this);
        stopButton.setText(R.string.stop);
        stopButton.setBackgroundColor(Color.parseColor("#2A2F3A"));
        stopButton.setTextColor(Color.WHITE);
        stopButton.setOnClickListener(v -> stopServices());
        LinearLayout.LayoutParams stopLp = new LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f);
        stopLp.leftMargin = dp(8);
        actions.addView(stopButton, stopLp);

        Switch maxSwitch = new Switch(this);
        maxSwitch.setText(R.string.grant_all_maxed);
        maxSwitch.setTextColor(Color.WHITE);
        maxSwitch.setChecked(ServerService.settings(this).getBoolean("grant_all_maxed", true));
        maxSwitch.setOnCheckedChangeListener((btn, checked) ->
            ServerService.settings(this).edit().putBoolean("grant_all_maxed", checked).apply()
        );
        root.addView(maxSwitch, marginTop(20));

        Switch updateSwitch = new Switch(this);
        updateSwitch.setText(R.string.auto_update_data);
        updateSwitch.setTextColor(Color.WHITE);
        updateSwitch.setChecked(ServerService.settings(this).getBoolean("auto_update_data", true));
        updateSwitch.setOnCheckedChangeListener((btn, checked) ->
            ServerService.settings(this).edit().putBoolean("auto_update_data", checked).apply()
        );
        root.addView(updateSwitch, marginTop(12));

        updateButton = new Button(this);
        updateButton.setText(R.string.check_data_update);
        updateButton.setBackgroundColor(Color.parseColor("#232832"));
        updateButton.setTextColor(Color.WHITE);
        updateButton.setOnClickListener(v -> updateMasterDataNow());
        root.addView(updateButton, marginTop(16));

        TextView logHeader = new TextView(this);
        logHeader.setText(R.string.log_tail);
        logHeader.setTextColor(Color.parseColor("#8A94A6"));
        logHeader.setTextSize(TypedValue.COMPLEX_UNIT_SP, 12);
        root.addView(logHeader, marginTop(20));

        logText = new TextView(this);
        logText.setTextColor(Color.parseColor("#D5DCE6"));
        logText.setTextSize(TypedValue.COMPLEX_UNIT_SP, 11);
        logText.setTypeface(Typeface.MONOSPACE);
        logText.setBackgroundColor(Color.parseColor("#0D0F12"));
        int lpad = dp(10);
        logText.setPadding(lpad, lpad, lpad, lpad);
        logText.setGravity(Gravity.TOP | Gravity.START);
        root.addView(logText, marginTop(6));

        setContentView(scroll);
    }

    private void onPlayClicked() {
        Intent prepare = VpnService.prepare(this);
        if (prepare != null) {
            launchPending = true;
            startActivityForResult(prepare, REQUEST_VPN);
        } else {
            startServicesAndLaunch();
        }
    }

    @Override protected void onActivityResult(int requestCode, int resultCode, Intent data) {
        super.onActivityResult(requestCode, resultCode, data);
        if (requestCode == REQUEST_VPN && resultCode == RESULT_OK && launchPending) {
            launchPending = false;
            startServicesAndLaunch();
        } else if (requestCode == REQUEST_VPN) {
            launchPending = false;
            AppEvents.record(getString(R.string.err_vpn));
        }
    }

    private void startServicesAndLaunch() {
        launching = true;
        startForegroundService(new Intent(this, ServerService.class));
        startForegroundService(new Intent(this, GameVpnService.class));
        refreshUi();
    }

    private void stopServices() {
        launching = false;
        stopService(new Intent(this, GameVpnService.class));
        stopService(new Intent(this, ServerService.class));
        refreshUi();
    }

    private void updateMasterDataNow() {
        updateButton.setEnabled(false);
        UPDATER.execute(() -> {
            try {
                Path files = getFilesDir().toPath();
                Path data = ServerService.prepareData(this, files, () -> false);
                String res = GameDataUpdater.run(data, files.resolve("gamedata-update"), () -> false);
                if (res == null) AppEvents.record("MasterData: already up to date");
            } catch (IOException ex) {
                AppEvents.record("MasterData error: " + ex.getMessage());
            } finally {
                handler.post(() -> {
                    updateButton.setEnabled(true);
                    refreshUi();
                });
            }
        });
    }

    private void refreshUi() {
        int overall = ProgressSteps.overall(ServerService.state, GameVpnService.state);
        int statusRes = switch (overall) {
            case ProgressSteps.UP -> R.string.status_running;
            case ProgressSteps.BOOT -> R.string.status_starting;
            case ProgressSteps.BAD -> R.string.status_error;
            default -> R.string.status_stopped;
        };
        statusText.setText(getString(statusRes)
            + " (Server:" + ServerService.state + " VPN:" + GameVpnService.state + ")");

        PackageInfo info = installedGame();
        if (info == null) {
            gameText.setText(R.string.game_missing);
        } else {
            gameText.setText(getString(R.string.game_detected, info.versionName == null ? "" : info.versionName));
        }

        playButton.setEnabled(overall != ProgressSteps.BOOT && info != null);
        stopButton.setEnabled(overall != ProgressSteps.OFF);

        if (launching && overall == ProgressSteps.UP) {
            launching = false;
            launchGame();
        } else if (overall == ProgressSteps.BAD) {
            launching = false;
        }

        StringBuilder sb = new StringBuilder();
        List<String> events = AppEvents.snapshot();
        for (String e : events) sb.append(e).append('\n');
        File logFile = new File(getFilesDir(), ServerService.LOG);
        if (logFile.isFile()) {
            try {
                byte[] all = Files.readAllBytes(logFile.toPath());
                int start = Math.max(0, all.length - 4096);
                sb.append(new String(all, start, all.length - start, StandardCharsets.UTF_8));
            } catch (IOException ignored) {
            }
        }
        String text = sb.toString().trim();
        logText.setText(text.isEmpty() ? getString(R.string.log_empty) : text);
    }

    private PackageInfo installedGame() {
        try {
            return getPackageManager().getPackageInfo(GameVpnService.GAME, 0);
        } catch (PackageManager.NameNotFoundException ex) {
            return null;
        }
    }

    private void launchGame() {
        Intent launch = getPackageManager().getLaunchIntentForPackage(GameVpnService.GAME);
        if (launch != null) {
            launch.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            startActivity(launch);
        } else {
            AppEvents.record(getString(R.string.err_launch));
        }
    }

    private LinearLayout.LayoutParams marginTop(int dpValue) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(
            ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT
        );
        lp.topMargin = dp(dpValue);
        return lp;
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }
}
