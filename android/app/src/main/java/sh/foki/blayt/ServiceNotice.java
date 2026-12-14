package sh.foki.blayt;

import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Intent;
import android.content.pm.ServiceInfo;

final class ServiceNotice {
    private static final String CHANNEL = "blayt_service";

    private ServiceNotice() { }

    static void start(Service service, int id, String title, int textRes) {
        NotificationManager manager = service.getSystemService(NotificationManager.class);
        if (manager != null && manager.getNotificationChannel(CHANNEL) == null) {
            NotificationChannel channel = new NotificationChannel(
                CHANNEL,
                service.getString(R.string.app_name),
                NotificationManager.IMPORTANCE_LOW
            );
            manager.createNotificationChannel(channel);
        }
        Intent open = new Intent(service, MainActivity.class);
        PendingIntent pending = PendingIntent.getActivity(
            service, 0, open, PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT
        );
        Notification notification = new Notification.Builder(service, CHANNEL)
            .setSmallIcon(R.drawable.ic_service)
            .setContentTitle(service.getString(R.string.app_name))
            .setContentText(service.getString(textRes))
            .setContentIntent(pending)
            .setOngoing(true)
            .build();
        service.startForeground(id, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE);
    }
}
