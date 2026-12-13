package ua.pp.khvylyna.MinuteOfSilence

import android.Manifest
import android.app.Activity
import android.app.AlarmManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.app.NotificationManagerCompat
import app.tauri.annotation.Command
import app.tauri.PermissionState
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.Channel
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class AutostartArgs {
  var enabled: Boolean = false
}

@InvokeArg
class ScheduleArgs {
  var enabled: Boolean = false
  var weekdaysOnly: Boolean = false
  var skipDate: String? = null
}

@InvokeArg
class NotificationRequestArgs {
  var onlyOnce: Boolean = false
}

@InvokeArg
class NotificationActionHandlerArgs {
  lateinit var handler: Channel
}

@InvokeArg
class StartVoicePreviewArgs {
  lateinit var name: String
  var volume: Int = 0
  var headphoneVolume: Int? = null
  var volumePriority: Boolean = false
  lateinit var finished: Channel
}

@InvokeArg
class VoicePreviewVolumeArgs {
  lateinit var id: String
  var volume: Int = 0
  var headphoneVolume: Int? = null
  var volumePriority: Boolean = false
}

@InvokeArg
class StopVoicePreviewArgs {
  lateinit var id: String
}

private const val NOTIFICATIONS_ALIAS = "notifications"
private const val PERMISSION_PREFS = "ceremony_permissions"
private const val KEY_NOTIFICATIONS_ASKED = "notificationsAsked"

/**
 * Native half of the ceremony backend. The Rust side registers this class as
 * the `ceremony` plugin and calls its commands through the Tauri bridge.
 */
@TauriPlugin(
  permissions = [
    Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = NOTIFICATIONS_ALIAS)
  ]
)
class CeremonyPlugin(private val activity: Activity) : Plugin(activity) {
  private val previews get() = CeremonyDevice.install(activity).previews

  /** Returns the session ID on start; the channel reports its terminal state. */
  @Command
  fun startVoicePreview(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(StartVoicePreviewArgs::class.java)
      val sessions = previews
      val id = sessions.start({ sessionId ->
        val sample = VoicePreviewPlayer(activity.applicationContext, sessionId)
        try {
          sample.start(args.name, args.volume / 100f,
            args.headphoneVolume?.div(100f), args.volumePriority) { failed -> sessions.finish(sessionId, failed) }
          sample
        } catch (error: Exception) {
          sample.close()
          throw error
        }
      }) { sessionId, failed ->
        // A closed WebView must never interrupt native ceremony startup.
        runCatching { args.finished.sendObject(mapOf("id" to sessionId, "failed" to failed)) }
          .onFailure { android.util.Log.w("VoicePreview", "Failed to notify the WebView", it) }
      }
      invoke.resolve(JSObject().apply { put("id", id) })
    } catch (error: Exception) {
      invoke.reject("Failed to start voice preview", error)
    }
  }

  /** Updates the levels of the matching preview while it is playing. */
  @Command
  fun updateVoicePreviewVolume(invoke: Invoke) {
    val args = invoke.parseArgs(VoicePreviewVolumeArgs::class.java)
    previews.volume(args.id, args.volume / 100f, args.headphoneVolume?.div(100f), args.volumePriority)
    invoke.resolve()
  }

  /** Releases the matching sample, including its routing listener and timeout. */
  @Command
  fun stopVoicePreview(invoke: Invoke) {
    previews.finish(invoke.parseArgs(StopVoicePreviewArgs::class.java).id)
    invoke.resolve()
  }

  /** Stores the ceremony schedule, sets the wake-up alarm and runs the service while it is on. */
  @Command
  fun configureSchedule(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(ScheduleArgs::class.java)
      CeremonySchedule.configure(
        activity.applicationContext,
        args.enabled,
        args.weekdaysOnly,
        args.skipDate
      )
      if (args.enabled) {
        CeremonyService.start(activity.applicationContext)
      } else {
        CeremonyService.stop(activity.applicationContext)
      }
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Failed to set the wake-up alarm: ${e.message}")
    }
  }

  /** Connects notification actions to the Rust settings owner. */
  @Command
  fun registerNotificationActionHandler(invoke: Invoke) {
    val args = invoke.parseArgs(NotificationActionHandlerArgs::class.java)
    val callback: (String, String) -> Unit = { action, targetDate ->
      val payload = JSObject()
      payload.put("action", action)
      payload.put("targetDate", targetDate)
      args.handler.sendObject(payload)
    }
    CeremonyNotificationActions.attach(callback)
    invoke.resolve()
  }

  /** Switches the alarm re-arming after a reboot on or off. */
  @Command
  fun setAutostart(invoke: Invoke) {
    try {
      val args = invoke.parseArgs(AutostartArgs::class.java)
      BootReceiver.setEnabled(activity.applicationContext, args.enabled)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Failed to change the autostart: ${e.message}")
    }
  }

  /**
   * Asks the user to allow notifications, which Android 13 and newer require.
   * Without them the reminder and the service notification stay hidden.
   * With `onlyOnce` it asks only if the app never asked before. Answers
   * whether the permission is granted.
   */
  @Command
  fun requestNotificationPermission(invoke: Invoke) {
    val args = invoke.parseArgs(NotificationRequestArgs::class.java)
    val notificationsEnabled = NotificationManagerCompat.from(activity).areNotificationsEnabled()

    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) {
      resolveNotificationPermission(invoke, notificationsEnabled)
      return
    }

    if (getPermissionState(NOTIFICATIONS_ALIAS) == PermissionState.GRANTED) {
      resolveNotificationPermission(invoke, notificationsEnabled)
      return
    }

    val prefs = activity.getSharedPreferences(PERMISSION_PREFS, Context.MODE_PRIVATE)
    if (args.onlyOnce && prefs.getBoolean(KEY_NOTIFICATIONS_ASKED, false)) {
      resolveNotificationPermission(invoke, false)
      return
    }
    prefs.edit().putBoolean(KEY_NOTIFICATIONS_ASKED, true).apply()
    requestPermissionForAlias(NOTIFICATIONS_ALIAS, invoke, "notificationPermissionResult")
  }

  @PermissionCallback
  private fun notificationPermissionResult(invoke: Invoke) {
    val granted = getPermissionState(NOTIFICATIONS_ALIAS) == PermissionState.GRANTED &&
      NotificationManagerCompat.from(activity).areNotificationsEnabled()
    resolveNotificationPermission(invoke, granted)
  }

  private fun resolveNotificationPermission(invoke: Invoke, granted: Boolean) {
    val result = JSObject()
    result.put("granted", granted)
    invoke.resolve(result)
  }

  /**
   * The state of the notification permission: `granted`, `prompt` when the
   * system dialog can still be shown, or `denied` when it was refused for good.
   */
  @Command
  fun getNotificationPermission(invoke: Invoke) {
    val notificationsEnabled = NotificationManagerCompat.from(activity).areNotificationsEnabled()
    val state = if (!notificationsEnabled) {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU &&
        getPermissionState(NOTIFICATIONS_ALIAS) == PermissionState.PROMPT
      ) {
        "prompt"
      } else {
        "denied"
      }
    } else {
      "granted"
    }
    val result = JSObject()
    result.put("state", state)
    invoke.resolve(result)
  }

  /**
   * Opens the system notification settings of the app. The permission dialog
   * no longer shows after it was refused for good, so this is the way back.
   */
  @Command
  fun openNotificationSettings(invoke: Invoke) {
    try {
      val intent = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
          .putExtra(Settings.EXTRA_APP_PACKAGE, activity.packageName)
      } else {
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS)
          .setData(Uri.fromParts("package", activity.packageName, null))
      }
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Failed to open the notification settings: ${e.message}")
    }
  }

  /** Returns whether this app can currently schedule exact alarms. */
  @Command
  fun getExactAlarmPermission(invoke: Invoke) {
    val granted = Build.VERSION.SDK_INT < Build.VERSION_CODES.S ||
      (activity.getSystemService(Context.ALARM_SERVICE) as AlarmManager).canScheduleExactAlarms()
    val result = JSObject()
    result.put("granted", granted)
    invoke.resolve(result)
  }

  /** Opens Android's exact-alarm access screen when the access is missing. */
  @Command
  fun openExactAlarmSettings(invoke: Invoke) {
    try {
      val alarmManager = activity.getSystemService(Context.ALARM_SERVICE) as AlarmManager
      if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarmManager.canScheduleExactAlarms()) {
        invoke.resolve()
        return
      }

      val intent = Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM)
        .setData(Uri.parse("package:${activity.packageName}"))
      activity.startActivity(intent)
      invoke.resolve()
    } catch (e: Exception) {
      invoke.reject("Failed to open the exact-alarm settings: ${e.message}")
    }
  }
}
