package ua.pp.khvylyna.MinuteOfSilence

import android.content.Context
import android.content.res.AssetFileDescriptor
import android.media.AudioAttributes
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.AudioRouting
import android.media.MediaMetadataRetriever
import android.media.MediaPlayer
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import java.io.IOException
import java.util.ArrayDeque

/**
 * Plays the bundled ceremony recordings one after another.
 *
 * The Rust side decides what plays and when: it queues files, waits until the
 * player is idle and stops it. The files are read from the APK assets.
 */
class CeremonyAudioPlayer(private val context: Context) {
  private val lock = Any()
  private val queue = ArrayDeque<String>()
  private var player: MediaPlayer? = null
  private var gain = 1f
  private var headphoneGain: Float? = null
  private val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val mainHandler = Handler(Looper.getMainLooper())
  private var watchingDevices = false
  private val routingListener = AudioRouting.OnRoutingChangedListener { routing ->
    synchronized(lock) {
      player?.takeIf { it === routing }?.let { applyVolume(it) }
    }
  }
  private val deviceCallback = object : AudioDeviceCallback() {
    override fun onAudioDevicesAdded(addedDevices: Array<AudioDeviceInfo>) = refreshVolume()
    override fun onAudioDevicesRemoved(removedDevices: Array<AudioDeviceInfo>) = refreshVolume()
  }

  /** Queues a recording behind the ones already queued and starts playing if idle. */
  fun enqueue(name: String, volume: Float, headphoneVolume: Float? = null) {
    synchronized(lock) {
      updateVolume(volume, headphoneVolume)
      queue.addLast(name)
      if (player == null) {
        playNext()
      }
    }
  }

  /** Applies saved player gains without restarting the current recording. */
  fun updateVolume(volume: Float, headphoneVolume: Float?) {
    synchronized(lock) {
      gain = volume.coerceIn(0f, 1f)
      headphoneGain = headphoneVolume?.coerceIn(0f, 1f)
      if (headphoneGain == null) {
        stopWatchingDevices()
      }
      player?.let {
        watchDevicesIfNeeded()
        applyVolume(it)
      }
    }
  }

  /** True when nothing is playing and nothing is queued. */
  fun isIdle(): Boolean = synchronized(lock) { player == null && queue.isEmpty() }

  /** Drops the queue and stops the current recording. */
  fun stop() {
    synchronized(lock) {
      queue.clear()
      player?.let { release(it) }
      player = null
      stopWatchingDevices()
    }
  }

  /** The length of a recording in milliseconds. */
  fun durationMs(name: String): Long {
    val retriever = MediaMetadataRetriever()
    try {
      open(name).use { fd ->
        retriever.setDataSource(fd.fileDescriptor, fd.startOffset, fd.length)
      }
      val value = retriever.extractMetadata(MediaMetadataRetriever.METADATA_KEY_DURATION)
      return value?.toLongOrNull() ?: throw IOException("No duration for $name")
    } finally {
      retriever.release()
    }
  }

  // Callers hold the lock.
  private fun playNext() {
    while (true) {
      val name = queue.pollFirst() ?: run {
        stopWatchingDevices()
        return
      }
      try {
        val next = MediaPlayer()
        try {
          next.setAudioAttributes(
            AudioAttributes.Builder()
              .setUsage(AudioAttributes.USAGE_MEDIA)
              .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
              .build()
          )
          open(name).use { fd ->
            next.setDataSource(fd.fileDescriptor, fd.startOffset, fd.length)
          }
          val initialGain = HeadphoneVolumePolicy.gain(gain, headphoneGain, null)
          next.setVolume(initialGain, initialGain)
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            next.addOnRoutingChangedListener(routingListener, mainHandler)
          } else {
            watchDevicesIfNeeded()
          }
          next.setOnCompletionListener { finished(it) }
          next.setOnErrorListener { finishedPlayer, _, _ ->
            finished(finishedPlayer)
            true
          }
          next.prepare()
          next.start()
        } catch (e: Exception) {
          release(next)
          throw e
        }
        player = next
        applyVolume(next)
        return
      } catch (e: Exception) {
        // A recording that cannot play must not block the ones behind it.
        Log.e(TAG, "Failed to play $name", e)
      }
    }
  }

  private fun finished(finishedPlayer: MediaPlayer) {
    synchronized(lock) {
      release(finishedPlayer)
      if (player === finishedPlayer) {
        player = null
        playNext()
      }
    }
  }

  private fun release(target: MediaPlayer) {
    try {
      if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
        target.removeOnRoutingChangedListener(routingListener)
      }
      target.setOnCompletionListener(null)
      target.setOnErrorListener(null)
      target.release()
    } catch (e: Exception) {
      Log.w(TAG, "Failed to release the player", e)
    }
  }

  private fun refreshVolume() {
    synchronized(lock) { player?.let { applyVolume(it) } }
  }

  private fun applyVolume(target: MediaPlayer) {
    try {
      val types = when {
        Build.VERSION.SDK_INT >= 36 -> target.routedDevices.map { it.type }
        Build.VERSION.SDK_INT >= Build.VERSION_CODES.P -> listOfNotNull(target.routedDevice?.type)
        else -> audioManager.getDevices(AudioManager.GET_DEVICES_OUTPUTS).map { it.type }
      }
      val selectedGain = HeadphoneVolumePolicy.gain(gain, headphoneGain, types)
      target.setVolume(selectedGain, selectedGain)
    } catch (error: IllegalStateException) {
      Log.w(TAG, "Unable to update gain for the current audio route", error)
    }
  }

  private fun watchDevicesIfNeeded() {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.P && headphoneGain != null && !watchingDevices) {
      audioManager.registerAudioDeviceCallback(deviceCallback, mainHandler)
      watchingDevices = true
    }
  }

  private fun stopWatchingDevices() {
    if (watchingDevices) {
      audioManager.unregisterAudioDeviceCallback(deviceCallback)
      watchingDevices = false
    }
  }

  private fun open(name: String): AssetFileDescriptor {
    require(name.isNotEmpty() && !name.contains('/') && !name.contains("..")) {
      "Invalid recording name: $name"
    }
    return try {
      context.assets.openFd("audio/$name")
    } catch (e: IOException) {
      context.assets.openFd(name)
    }
  }

  private companion object {
    const val TAG = "CeremonyAudioPlayer"
  }
}
