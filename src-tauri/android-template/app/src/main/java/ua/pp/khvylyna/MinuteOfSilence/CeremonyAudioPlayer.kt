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
import kotlin.math.roundToInt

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
  private var headphoneLevel: Float? = null
  private val headphoneGain: Float?
    get() = headphoneLevel?.let { HeadphoneVolumePolicy.headphoneGain(it) }
  private var volumePriority = false
  private val audioManager = context.getSystemService(Context.AUDIO_SERVICE) as AudioManager
  private val capturedVolumes = mutableMapOf<Int, Int>()
  private var lastOutput: AudioDeviceInfo? = null
  private var ceremonyId: String? = null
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
      ceremonyId = id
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
      if (ceremonyId != id) return
      player?.let { restoreSystemVolume(it) }
      if (capturedVolumes.isNotEmpty()) {
        Log.w(TAG, "Cannot restore volume for inactive audio outputs")
      }
      capturedVolumes.clear()
      ceremonyId = null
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
      lastOutput = null
      if (capturedVolumes.isNotEmpty()) {
        Log.w(TAG, "Cannot restore volume for inactive audio outputs")
      }
      capturedVolumes.clear()
      ceremonyId = null
      generation = null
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
      val name = queue.pollFirst() ?: return
      lastOutput = null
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
      if (player === finishedPlayer && queue.isEmpty()) {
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
      val devices = routedDevices(target)
      lastOutput = devices.singleOrNull()
      val types = devices.map { it.type }
      val priorityLevel = if (volumePriority && ceremonyId != null) {
        HeadphoneVolumePolicy.priorityLevel(gain, headphoneLevel, types)
      } else null
      val selectedGain = if (volumePriority && priorityLevel == null) {
        minOf(gain, headphoneGain ?: gain)
      } else {
        HeadphoneVolumePolicy.gain(gain, headphoneGain, types)
      }
      target.setVolume(selectedGain, selectedGain)
      if (priorityLevel != null) {
        if (applySystemVolume(devices.single(), priorityLevel)) {
          target.setVolume(1f, 1f)
        }
      } else if (!volumePriority) {
        restoreSystemVolume(target)
      }
    } catch (error: IllegalStateException) {
      Log.w(TAG, "Unable to update gain for the current audio route", error)
    }
  }

  private fun routedDevices(target: MediaPlayer): List<AudioDeviceInfo> = when {
    Build.VERSION.SDK_INT >= 36 -> target.routedDevices
    Build.VERSION.SDK_INT >= Build.VERSION_CODES.P -> listOfNotNull(target.routedDevice)
    else -> emptyList()
  }

  private fun applySystemVolume(device: AudioDeviceInfo, level: Float): Boolean {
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

  private fun restoreSystemVolume(target: MediaPlayer) {
    try {
      val devices = routedDevices(target)
      val device = when {
        devices.size == 1 -> devices.single()
        devices.isEmpty() -> lastOutput
        else -> null
      } ?: return
      val previous = capturedVolumes.remove(device.id) ?: return
      audioManager.setStreamVolume(AudioManager.STREAM_MUSIC, previous, 0)
    } catch (error: IllegalStateException) {
      Log.w(TAG, "Unable to identify the output for volume restoration", error)
    } catch (error: SecurityException) {
      Log.w(TAG, "Unable to restore system volume", error)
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
