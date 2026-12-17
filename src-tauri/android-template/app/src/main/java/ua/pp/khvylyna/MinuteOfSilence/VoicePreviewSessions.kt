package ua.pp.khvylyna.MinuteOfSilence

import java.util.UUID

/** Owns at most one sample. All callbacks, including ceremony starts, share this lock. */
internal class VoicePreviewSessions {
  interface Sample {
    fun setVolume(volume: Float, headphones: Float?, priority: Boolean)
    fun close()
  }

  private data class Active(val id: String, val sample: Sample, val onEnd: (String, Boolean) -> Unit)

  private var active: Active? = null
  private var ceremony: String? = null
  private var lastEndedCeremony: ULong? = null

  @Synchronized
  fun start(open: (String) -> Sample, onEnd: (String, Boolean) -> Unit): String {
    check(ceremony == null) { "A ceremony is playing" }
    active?.let { finish(it.id) }
    val id = UUID.randomUUID().toString()
    active = Active(id, open(id), onEnd)
    return id
  }

  @Synchronized
  fun volume(id: String, volume: Float, headphones: Float?, priority: Boolean) {
    active?.takeIf { it.id == id }?.sample?.setVolume(volume, headphones, priority)
  }

  @Synchronized
  fun finish(id: String, failed: Boolean = false) {
    val session = active?.takeIf { it.id == id } ?: return
    active = null
    runCatching { session.sample.close() }
      .onFailure { android.util.Log.w("VoicePreview", "Failed to release the sample", it) }
    session.onEnd(id, failed)
  }

  @Synchronized
  fun beginCeremony(id: String) {
    // Setup may arrive after cancellation. Never reopen an ended ceremony.
    id.toULongOrNull()?.let { if (it <= (lastEndedCeremony ?: 0uL)) return }
    ceremony = id
    active?.let { finish(it.id) }
  }

  @Synchronized
  fun endCeremony(id: String) {
    id.toULongOrNull()?.let { lastEndedCeremony = maxOf(lastEndedCeremony ?: it, it) }
    if (ceremony == id) ceremony = null
  }
}
