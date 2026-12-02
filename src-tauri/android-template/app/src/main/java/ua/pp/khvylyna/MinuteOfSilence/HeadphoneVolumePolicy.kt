package ua.pp.khvylyna.MinuteOfSilence

import android.media.AudioDeviceInfo

/** Chooses player gain without changing Android's system volume or audio route. */
object HeadphoneVolumePolicy {
  fun gain(normal: Float, headphones: Float?, deviceTypes: List<Int>?): Float {
    val normalGain = normal.coerceIn(0f, 1f)
    val headphoneGain = headphones?.coerceIn(0f, 1f) ?: return normalGain
    if (deviceTypes.isNullOrEmpty()) return minOf(normalGain, headphoneGain)
    return if (deviceTypes.any { isHeadphone(it) }) headphoneGain else normalGain
  }

  private fun isHeadphone(type: Int): Boolean = when (type) {
    AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
    AudioDeviceInfo.TYPE_WIRED_HEADSET,
    AudioDeviceInfo.TYPE_USB_HEADSET,
    AudioDeviceInfo.TYPE_BLE_HEADSET -> true
    else -> false
  }
}
