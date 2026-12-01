package ua.pp.khvylyna.MinuteOfSilence

import android.app.AlarmManager
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

/** Reschedules the next ceremony alarm when the clock, timezone, or exact-alarm access changes. */
class CeremonyTimeChangedReceiver : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    when (intent.action) {
      Intent.ACTION_TIME_CHANGED,
      Intent.ACTION_TIMEZONE_CHANGED,
      AlarmManager.ACTION_SCHEDULE_EXACT_ALARM_PERMISSION_STATE_CHANGED ->
        CeremonySchedule.schedule(context)
    }
  }
}
