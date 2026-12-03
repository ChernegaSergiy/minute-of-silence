package ua.pp.khvylyna.MinuteOfSilence

import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.util.Log
import kotlin.math.roundToInt

/** Owns system volume snapshots for one ceremony; callers serialize access with playback. */
internal class CeremonyVolumeController(private val audioManager: AudioManager) {
  var ceremonyId: String? = null
    private set
  private val capturedVolumes = mutableMapOf<Int, Int>()

  fun begin(id: String) {
    clear()
    ceremonyId = id
  }

  fun apply(device: AudioDeviceInfo, level: Float): Boolean {
    if (ceremonyId == null) return false
    try {
      if (audioManager.isVolumeFixed) return false
      val maximum = audioManager.getStreamMaxVolume(AudioManager.STREAM_MUSIC)
      if (maximum <= 0) return false
      val desired = (level * maximum).roundToInt().coerceIn(0, maximum)
      val previous = audioManager.getStreamVolume(AudioManager.STREAM_MUSIC)
      if (previous != desired) {
        capturedVolumes.putIfAbsent(device.id, previous)
        audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, desired, 0)
      }
      return audioManager.getStreamVolume(AudioManager.STREAM_MUSIC) == desired
    } catch (error: SecurityException) {
      Log.w(TAG, "Unable to apply priority volume", error)
      return false
    }
  }

  fun restore(devices: List<AudioDeviceInfo>) {
    val device = devices.singleOrNull() ?: return
    val previous = capturedVolumes.remove(device.id) ?: return
    try {
      audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, previous, 0)
    } catch (error: SecurityException) {
      Log.w(TAG, "Unable to restore system volume", error)
    }
  }

  fun clear() {
    if (capturedVolumes.isNotEmpty()) {
      Log.w(TAG, "Discarding volume snapshots without a confirmed active output")
    }
    capturedVolumes.clear()
    ceremonyId = null
  }

  private companion object {
    const val TAG = "CeremonyVolumeController"
  }
}
