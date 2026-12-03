package ua.pp.khvylyna.MinuteOfSilence

import android.media.AudioDeviceInfo

/** Chooses player gain without changing Android's system volume or audio route. */
object HeadphoneVolumePolicy {
  fun gain(normal: Float, headphones: Float?, deviceTypes: List<Int>?): Float {
    val normalGain = normal.coerceIn(0f, 1f)
    val headphoneGain = headphones?.coerceIn(0f, 1f) ?: return normalGain
    if (deviceTypes.isNullOrEmpty()) return minOf(normalGain, headphoneGain)
    if (deviceTypes.any { !usesHeadphoneGain(it) && !isNormalOutput(it) }) {
      return minOf(normalGain, headphoneGain)
    }
    return if (deviceTypes.any { usesHeadphoneGain(it) }) headphoneGain else normalGain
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
