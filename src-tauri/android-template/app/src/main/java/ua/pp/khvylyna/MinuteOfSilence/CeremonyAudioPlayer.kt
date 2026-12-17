package ua.pp.khvylyna.MinuteOfSilence

import android.content.Context
import android.content.res.AssetFileDescriptor
import android.media.AudioAttributes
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
  internal val previews = VoicePreviewSessions()
  private val lock = Any()
  private val queue = ArrayDeque<String>()
  private var player: MediaPlayer? = null
  private var gain = 1f
  private var headphoneLevel: Float? = null
  private val headphoneGain: Float?
    get() = headphoneLevel?.let { HeadphoneVolumePolicy.headphoneGain(it) }
  private var volumePriority = false
  private val volumeController = CeremonyVolumeController(
    context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  )
  private var generation: ULong? = null
  private var lastStartedGeneration: ULong? = null
  private var lastStoppedGeneration: ULong? = null
  private var lastEndedCeremony: ULong? = null
  private val mainHandler = Handler(Looper.getMainLooper())
  private val routingListener = AudioRouting.OnRoutingChangedListener { routing ->
    synchronized(lock) {
      player?.takeIf { it === routing }?.let { applyVolume(it) }
    }
  }

  /** Queues a recording behind the ones already queued and starts playing if idle. */
  fun enqueue(
    name: String,
    volume: Float,
    headphoneVolume: Float? = null,
    priority: Boolean = false,
    playbackGeneration: ULong? = null
  ) {
    synchronized(lock) {
      if (playbackGeneration != null && generation != playbackGeneration) return
      updateVolume(volume, headphoneVolume, priority)
      queue.addLast(name)
      if (player == null) {
        playNext()
      }
    }
  }

  /** Applies saved player gains without restarting the current recording. */
  fun updateVolume(volume: Float, headphoneVolume: Float?, priority: Boolean = false) {
    synchronized(lock) {
      gain = volume.coerceIn(0f, 1f)
      headphoneLevel = headphoneVolume?.coerceIn(0f, 1f)
      volumePriority = priority
      player?.let { applyVolume(it) }
    }
  }

  /** Starts volume ownership for a ceremony, rejecting obsolete playback generations. */
  fun beginCeremony(id: String, playbackGeneration: ULong) {
    synchronized(lock) {
      if (id.toULongOrNull()?.let { lastEndedCeremony?.let { ended -> it <= ended } } == true) return
      if (lastStartedGeneration?.let { playbackGeneration <= it } == true) return
      if (lastStoppedGeneration?.let { playbackGeneration < it } == true) return
      stop()
      previews.beginCeremony(id)
      volumeController.begin(id)
      generation = playbackGeneration
      lastStartedGeneration = playbackGeneration
    }
  }

  /** Ends only the matching ceremony and discards inactive output snapshots. */
  fun endCeremony(id: String) {
    synchronized(lock) {
      id.toULongOrNull()?.let {
        lastEndedCeremony = maxOf(lastEndedCeremony ?: it, it)
      }
      previews.endCeremony(id)
      if (volumeController.ceremonyId != id) return
      player?.let { restoreSystemVolume(it) }
      volumeController.clear()
      volumePriority = false
      player?.let { applyVolume(it) }
    }
  }

  /** True when nothing is playing and nothing is queued. */
  fun isIdle(): Boolean = synchronized(lock) { player == null && queue.isEmpty() }

  /** Drops the queue and stops the current recording. */
  fun stop(playbackGeneration: ULong? = null) {
    synchronized(lock) {
      if (playbackGeneration != null && lastStartedGeneration?.let { playbackGeneration < it } == true) return
      if (playbackGeneration != null) {
        lastStoppedGeneration = maxOf(lastStoppedGeneration ?: playbackGeneration, playbackGeneration)
      }
      queue.clear()
      player?.let {
        restoreSystemVolume(it)
        release(it)
      }
      player = null
      volumeController.clear()
      generation = null
    }
  }

  /** The length of a recording in milliseconds. */
  fun durationMs(name: String): Long {
    val retriever = MediaMetadataRetriever()
    try {
      context.openCeremonyRecording(name).use { fd ->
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
      val name = queue.pollFirst() ?: return
      try {
        val next = MediaPlayer()
        try {
          next.setAudioAttributes(
            AudioAttributes.Builder()
              .setUsage(AudioAttributes.USAGE_MEDIA)
              .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
              .build()
          )
          context.openCeremonyRecording(name).use { fd ->
            next.setDataSource(fd.fileDescriptor, fd.startOffset, fd.length)
          }
          val initialGain = HeadphoneVolumePolicy.gain(gain, headphoneGain, null)
          next.setVolume(initialGain, initialGain)
          if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            next.addOnRoutingChangedListener(routingListener, mainHandler)
          }
          next.setOnCompletionListener { finished(it) }
          next.setOnErrorListener { finishedPlayer, what, extra ->
            Log.e(TAG, "Playback of $name failed: what=$what extra=$extra")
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
      if (player === finishedPlayer) {
        restoreSystemVolume(finishedPlayer)
      }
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

  private fun applyVolume(target: MediaPlayer) {
    try {
      val devices = target.ceremonyOutputs()
      val types = devices.map { it.type }
      val priorityLevel = if (volumePriority && volumeController.ceremonyId != null) {
        HeadphoneVolumePolicy.priorityLevel(gain, headphoneLevel, types)
      } else null
      val selectedGain = if (volumePriority && priorityLevel == null) {
        minOf(gain, headphoneGain ?: gain)
      } else {
        HeadphoneVolumePolicy.gain(gain, headphoneGain, types)
      }
      target.setVolume(selectedGain, selectedGain)
      if (priorityLevel != null) {
        if (volumeController.apply(devices.single(), priorityLevel)) {
          target.setVolume(1f, 1f)
        }
      } else if (!volumePriority) {
        restoreSystemVolume(target)
      }
    } catch (error: IllegalStateException) {
      Log.w(TAG, "Unable to update gain for the current audio route", error)
    }
  }

  private fun restoreSystemVolume(target: MediaPlayer) {
    try {
      volumeController.restore(target.ceremonyOutputs())
    } catch (error: IllegalStateException) {
      Log.w(TAG, "Unable to identify the output for volume restoration", error)
    }
  }

  private companion object {
    const val TAG = "CeremonyAudioPlayer"
  }
}

internal fun MediaPlayer.ceremonyOutputs(): List<AudioDeviceInfo> = when {
  Build.VERSION.SDK_INT >= 36 -> routedDevices
  Build.VERSION.SDK_INT >= Build.VERSION_CODES.P -> listOfNotNull(routedDevice)
  else -> emptyList()
}

internal fun Context.openCeremonyRecording(name: String): AssetFileDescriptor {
  require(name.isNotEmpty() && !name.contains('/') && !name.contains("..")) {
    "Invalid recording name: $name"
  }
  return try {
    assets.openFd("audio/$name")
  } catch (e: IOException) {
    assets.openFd(name)
  }
}
