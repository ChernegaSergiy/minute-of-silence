package ua.pp.khvylyna.MinuteOfSilence

import android.media.AudioDeviceInfo
import kotlin.math.pow

/** Chooses player gain without changing Android's system volume or audio route. */
object HeadphoneVolumePolicy {
  /** Maps the headphone slider to -72..0 dB, with zero reserved for mute. */
  fun headphoneGain(level: Float): Float {
    val normalized = level.coerceIn(0f, 1f)
    if (normalized == 0f) return 0f
    return 10.0.pow(72.0 * (normalized - 1.0) / 20.0).toFloat()
  }

  fun gain(normal: Float, headphones: Float?, deviceTypes: List<Int>?): Float {
    val normalGain = normal.coerceIn(0f, 1f)
    val headphoneGain = headphones?.coerceIn(0f, 1f) ?: return normalGain
    if (deviceTypes.isNullOrEmpty()) return minOf(normalGain, headphoneGain)
    if (deviceTypes.any { !usesHeadphoneGain(it) && !isNormalOutput(it) }) {
      return minOf(normalGain, headphoneGain)
    }
    return if (deviceTypes.any { usesHeadphoneGain(it) }) headphoneGain else normalGain
  }

  /** Selects a system volume only when a single supported output is identified. */
  fun priorityLevel(normal: Float, headphones: Float?, deviceTypes: List<Int>?): Float? {
    val type = deviceTypes?.singleOrNull() ?: return null
    return when {
      usesHeadphoneGain(type) -> (headphones ?: normal).coerceIn(0f, 1f)
      isNormalOutput(type) -> normal.coerceIn(0f, 1f)
      else -> null
    }
  }

  private fun usesHeadphoneGain(type: Int): Boolean = when (type) {
    AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
    AudioDeviceInfo.TYPE_WIRED_HEADSET,
    AudioDeviceInfo.TYPE_USB_HEADSET,
    AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
    AudioDeviceInfo.TYPE_BLE_HEADSET -> true
    else -> false
  }

  private fun isNormalOutput(type: Int): Boolean = when (type) {
    AudioDeviceInfo.TYPE_BUILTIN_EARPIECE,
    AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
    AudioDeviceInfo.TYPE_USB_DEVICE,
    AudioDeviceInfo.TYPE_BLE_SPEAKER -> true
    else -> false
  }
}
