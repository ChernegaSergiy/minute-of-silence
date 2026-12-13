package ua.pp.khvylyna.MinuteOfSilence

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioRouting
import android.media.MediaPlayer
import android.os.Build
import android.os.Handler
import android.os.Looper

/** One announcement excerpt, with gain applied only to its own media player. */
internal class VoicePreviewPlayer : VoicePreviewSessions.Sample {
  private val player = MediaPlayer()
  private val handler = Handler(Looper.getMainLooper())
  private var closed = false
  private var normalGain = 0f
  private var headphoneGain: Float? = null
  private val routeListener = AudioRouting.OnRoutingChangedListener { refreshGain() }

  fun start(context: Context, name: String, volume: Float, headphones: Float?, end: (Boolean) -> Unit) {
    player.setAudioAttributes(AudioAttributes.Builder()
      .setUsage(AudioAttributes.USAGE_MEDIA)
      .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
      .build())
    context.openCeremonyRecording(name).use { fd ->
      player.setDataSource(fd.fileDescriptor, fd.startOffset, fd.length)
    }
    player.setOnCompletionListener { end(false) }
    player.setOnErrorListener { _, _, _ -> end(true); true }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      player.addOnRoutingChangedListener(routeListener, handler)
    }
    player.prepare()
    normalGain = volume
    headphoneGain = headphones?.let { HeadphoneVolumePolicy.headphoneGain(it) }
    // Android may only identify the output once playback has started.
    val initial = HeadphoneVolumePolicy.gain(normalGain, headphoneGain, null)
    player.setVolume(initial, initial)
    player.start()
    refreshGain()
    handler.postDelayed({ end(false) }, 8_000)
  }

  @Synchronized
  override fun setVolume(volume: Float, headphones: Float?) {
    normalGain = volume
    headphoneGain = headphones?.let { HeadphoneVolumePolicy.headphoneGain(it) }
    refreshGain()
  }

  @Synchronized
  private fun refreshGain() {
    if (closed) return
    val types = player.ceremonyOutputs().map { it.type }
    val gain = HeadphoneVolumePolicy.gain(normalGain, headphoneGain, types)
    player.setVolume(gain, gain)
  }

  @Synchronized
  override fun close() {
    closed = true
    handler.removeCallbacksAndMessages(null)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      player.removeOnRoutingChangedListener(routeListener)
    }
    player.setOnCompletionListener(null)
    player.setOnErrorListener(null)
    player.release()
  }
}
