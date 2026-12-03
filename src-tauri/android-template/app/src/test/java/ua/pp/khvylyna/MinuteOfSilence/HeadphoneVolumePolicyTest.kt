package ua.pp.khvylyna.MinuteOfSilence

import android.media.AudioDeviceInfo
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class HeadphoneVolumePolicyTest {
  @Test
  fun prioritySelectsTheHeadphoneLevelForHeadphoneOutputs() {
    listOf(
      AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
      AudioDeviceInfo.TYPE_WIRED_HEADSET,
      AudioDeviceInfo.TYPE_USB_HEADSET,
      AudioDeviceInfo.TYPE_BLUETOOTH_A2DP,
      AudioDeviceInfo.TYPE_BLE_HEADSET
    ).forEach { type ->
      assertEquals(0.25f, HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, listOf(type))!!, 0f)
      assertEquals(0.8f, HeadphoneVolumePolicy.priorityLevel(0.8f, null, listOf(type))!!, 0f)
    }
  }

  @Test
  fun prioritySelectsNormalLevelForOtherRecognizedOutputs() {
    listOf(
      AudioDeviceInfo.TYPE_BUILTIN_EARPIECE,
      AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
      AudioDeviceInfo.TYPE_USB_DEVICE,
      AudioDeviceInfo.TYPE_BLE_SPEAKER
    ).forEach { type ->
      assertEquals(0.8f, HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, listOf(type))!!, 0f)
    }
  }

  @Test
  fun priorityDoesNotOverrideUnknownOrMultipleOutputs() {
    assertNull(HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, null))
    assertNull(HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, emptyList()))
    assertNull(HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, listOf(AudioDeviceInfo.TYPE_UNKNOWN)))
    assertNull(HeadphoneVolumePolicy.priorityLevel(0.8f, 0.25f, listOf(
      AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_WIRED_HEADPHONES
    )))
  }

  @Test
  fun headphoneSliderUsesLogarithmicGain() {
    assertEquals(0.00199526f, HeadphoneVolumePolicy.headphoneGain(0.25f), 0.0000001f)
    assertEquals(0.01584893f, HeadphoneVolumePolicy.headphoneGain(0.5f), 0.0000001f)
    assertEquals(0.12589254f, HeadphoneVolumePolicy.headphoneGain(0.75f), 0.0000001f)
  }

  @Test
  fun equalHeadphoneSliderStepsHaveEqualGainRatios() {
    val lower = HeadphoneVolumePolicy.headphoneGain(0.25f)
    val middle = HeadphoneVolumePolicy.headphoneGain(0.5f)
    val upper = HeadphoneVolumePolicy.headphoneGain(0.75f)
    assertEquals(middle / lower, upper / middle, 0.00001f)
  }

  @Test
  fun headphoneSliderPreservesMuteAndFullVolumeAndClampsBounds() {
    assertEquals(0f, HeadphoneVolumePolicy.headphoneGain(0f), 0f)
    assertEquals(0f, HeadphoneVolumePolicy.headphoneGain(-1f), 0f)
    assertEquals(1f, HeadphoneVolumePolicy.headphoneGain(1f), 0f)
    assertEquals(1f, HeadphoneVolumePolicy.headphoneGain(2f), 0f)
  }

  @Test
  fun headphoneSliderGainIncreasesAtEveryStep() {
    var previous = 0f
    for (level in 1..100) {
      val gain = HeadphoneVolumePolicy.headphoneGain(level / 100f)
      assertTrue(gain > previous)
      previous = gain
    }
  }

  @Test
  fun disabledSettingPreservesNormalGain() {
    assertGain(0.8f, 0.8f, null, listOf(AudioDeviceInfo.TYPE_WIRED_HEADPHONES))
    assertGain(0.8f, 0.8f, null, null)
  }

  @Test
  fun recognizedHeadphonesUseTheirOwnGain() {
    listOf(
      AudioDeviceInfo.TYPE_WIRED_HEADPHONES,
      AudioDeviceInfo.TYPE_WIRED_HEADSET,
      AudioDeviceInfo.TYPE_USB_HEADSET,
      AudioDeviceInfo.TYPE_BLE_HEADSET
    ).forEach { type -> assertGain(0.25f, 0.8f, 0.25f, listOf(type)) }
  }

  @Test
  fun otherRecognizedOutputsUseNormalGain() {
    listOf(
      AudioDeviceInfo.TYPE_BUILTIN_EARPIECE,
      AudioDeviceInfo.TYPE_BUILTIN_SPEAKER,
      AudioDeviceInfo.TYPE_USB_DEVICE,
      AudioDeviceInfo.TYPE_BLE_SPEAKER
    ).forEach { type -> assertGain(0.8f, 0.8f, 0.25f, listOf(type)) }
  }

  @Test
  fun a2dpOutputUsesSeparateGainUnlessDisabled() {
    assertGain(0.14f, 0.8f, 0.14f, null)
    assertGain(0.14f, 0.8f, 0.14f, listOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP))
    assertGain(1f, 0.8f, 1f, listOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP))
    assertGain(0f, 0.8f, 0f, listOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP))
    assertGain(0.8f, 0.8f, null, listOf(AudioDeviceInfo.TYPE_BLUETOOTH_A2DP))
  }

  @Test
  fun unknownRouteNeverStartsLouderThanEitherSetting() {
    assertGain(0.25f, 0.8f, 0.25f, null)
    assertGain(0.2f, 0.2f, 0.9f, emptyList())
  }

  @Test
  fun unrecognizedOutputTypesUseTheLowerConfiguredGain() {
    listOf(AudioDeviceInfo.TYPE_UNKNOWN, -1, Int.MAX_VALUE).forEach { type ->
      assertGain(0.14f, 0.8f, 0.14f, listOf(type))
      assertGain(0.2f, 0.2f, 1f, listOf(type))
      assertGain(0f, 0.8f, 0f, listOf(type))
    }
  }

  @Test
  fun unrecognizedOutputMakesAMixedRouteConservative() {
    assertGain(0.14f, 0.8f, 0.14f, listOf(
      AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_UNKNOWN
    ))
    assertGain(0.2f, 0.2f, 1f, listOf(
      AudioDeviceInfo.TYPE_WIRED_HEADPHONES, AudioDeviceInfo.TYPE_UNKNOWN
    ))
  }

  @Test
  fun disabledSettingPreservesNormalGainForUnrecognizedOutputs() {
    assertGain(0.8f, 0.8f, null, listOf(AudioDeviceInfo.TYPE_UNKNOWN))
    assertGain(0.8f, 0.8f, null, listOf(Int.MAX_VALUE))
  }

  @Test
  fun outputTypeInputsSelectGainIncludingMultipleOutputs() {
    assertGain(0.25f, 0.8f, 0.25f, listOf(AudioDeviceInfo.TYPE_WIRED_HEADPHONES))
    assertGain(0.8f, 0.8f, 0.25f, listOf(AudioDeviceInfo.TYPE_BUILTIN_SPEAKER))
    assertGain(0.25f, 0.8f, 0.25f, listOf(
      AudioDeviceInfo.TYPE_BUILTIN_SPEAKER, AudioDeviceInfo.TYPE_WIRED_HEADPHONES
    ))
  }

  @Test
  fun boundsAndMutedHeadphonesAreRespected() {
    assertGain(0f, 0.8f, 0f, listOf(AudioDeviceInfo.TYPE_USB_HEADSET))
    assertGain(1f, 0.8f, 2f, listOf(AudioDeviceInfo.TYPE_USB_HEADSET))
    assertGain(0f, -1f, null, null)
  }

  private fun assertGain(expected: Float, normal: Float, headphones: Float?, types: List<Int>?) {
    assertEquals(expected, HeadphoneVolumePolicy.gain(normal, headphones, types), 0.0001f)
  }
}
