package ua.pp.khvylyna.MinuteOfSilence

import android.content.Context
import android.media.AudioManager
import android.media.AudioAttributes
import android.media.AudioRouting
import android.media.MediaPlayer
import android.os.Build
import android.os.Handler
import android.os.Looper

/** One announcement excerpt with its own output-volume snapshots. */
internal class VoicePreviewPlayer(private val context: Context, sessionId: String) : VoicePreviewSessions.Sample {
  private val controller = CeremonyVolumeController(context.getSystemService(Context.AUDIO_SERVICE) as AudioManager)
    .apply { begin(sessionId) }
  private var priority = false
  private var headphoneLevel: Float? = null
  private val player = MediaPlayer()
  private val handler = Handler(Looper.getMainLooper())
  private var closed = false
  private var normalGain = 0f
  private val headphoneGain get() = headphoneLevel?.let { HeadphoneVolumePolicy.headphoneGain(it) }
  private val routeListener = AudioRouting.OnRoutingChangedListener { refreshGain() }

  fun start(name: String, volume: Float, headphones: Float?, priority: Boolean, end: (Boolean) -> Unit) {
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
    headphoneLevel = headphones
    this.priority = priority
    // Android may only identify the output once playback has started.
    val initial = HeadphoneVolumePolicy.gain(normalGain, headphoneGain, null)
    player.setVolume(initial, initial)
    player.start()
    refreshGain()
    handler.postDelayed({ end(false) }, 8_000)
  }

  @Synchronized
  override fun setVolume(volume: Float, headphones: Float?, priority: Boolean) {
    normalGain = volume
    headphoneLevel = headphones
    this.priority = priority
    refreshGain()
  }

  @Synchronized
  private fun refreshGain() {
    if (closed) return
    val outputs = player.ceremonyOutputs()
    val types = outputs.map { it.type }
    val level = if (priority) HeadphoneVolumePolicy.priorityLevel(normalGain, headphoneLevel, types) else null
    val gain = if (priority && level == null) minOf(normalGain, headphoneGain ?: normalGain)
      else HeadphoneVolumePolicy.gain(normalGain, headphoneGain, types)
    player.setVolume(gain, gain)
    if (level != null && controller.apply(outputs.single(), level)) {
      player.setVolume(1f, 1f)
    } else if (!priority) {
      controller.restore(outputs)
    }
  }

  @Synchronized
  override fun close() {
    closed = true
    // At natural completion Android can already have detached the player from its route.
    val outputs = try { player.ceremonyOutputs() } catch (_: IllegalStateException) { emptyList() }
    controller.restore(outputs)
    controller.clear()
    handler.removeCallbacksAndMessages(null)
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      player.removeOnRoutingChangedListener(routeListener)
    }
    player.setOnCompletionListener(null)
    player.setOnErrorListener(null)
    player.release()
  }
}
