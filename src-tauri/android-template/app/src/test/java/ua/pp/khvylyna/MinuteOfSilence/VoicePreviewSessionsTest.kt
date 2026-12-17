package ua.pp.khvylyna.MinuteOfSilence

import org.junit.Assert.*
import org.junit.Test

class VoicePreviewSessionsTest {
  private class Sample : VoicePreviewSessions.Sample {
    var closed = false
    var levels: Triple<Float, Float?, Boolean>? = null
    override fun close() { closed = true }
    override fun setVolume(volume: Float, headphones: Float?, priority: Boolean) {
      levels = Triple(volume, headphones, priority)
    }
  }

  private val sessions = VoicePreviewSessions()
  private val events = mutableListOf<Pair<String, Boolean>>()
  private fun start(sample: Sample) =
    sessions.start({ sample }) { id, failed -> events.add(Pair(id, failed)) }

  @Test
  fun replacingPreviewIgnoresStaleTimeoutsAndVolumeChanges() {
    val first = Sample()
    val oldId = start(first)
    val next = Sample()
    val id = start(next)
    sessions.volume(id, 0.8f, 0.5f, true)
    sessions.volume(oldId, 0f, null, false)
    sessions.finish(oldId)
    assertTrue(first.closed)
    assertFalse(next.closed)
    assertEquals(Triple(0.8f, 0.5f, true), next.levels)
    sessions.finish(id, true)
    sessions.finish(id)
    assertTrue(next.closed)
    assertEquals(listOf(Pair(oldId, false), Pair(id, true)), events)
  }

  @Test
  fun cancelledSetupStopsPreviewAndIgnoresLateActivation() {
    val sample = Sample()
    val id = start(sample)
    sessions.beginCeremony("1")
    assertTrue(sample.closed)
    assertThrows(IllegalStateException::class.java) { start(Sample()) }
    // No audio playback begins before cancellation.
    sessions.endCeremony("1")
    val next = Sample()
    start(next)
    sessions.beginCeremony("1")
    assertFalse(next.closed)
    assertEquals(listOf(Pair(id, false)), events)
    start(Sample())
  }

  @Test
  fun ceremonyPreemptsPreviewAndBlocksNewSamplesUntilMatchingEnd() {
    val sample = Sample()
    val id = start(sample)
    sessions.beginCeremony("1")
    sessions.beginCeremony("2")
    sessions.endCeremony("1")
    assertTrue(sample.closed)
    assertEquals(listOf(Pair(id, false)), events)
    assertThrows(IllegalStateException::class.java) { start(Sample()) }
    sessions.endCeremony("2")
    start(Sample())
  }
}
