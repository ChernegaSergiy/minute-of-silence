import { useEffect, useRef, useState } from "react";
import { Button, Caption1 } from "@fluentui/react-components";
import { Play20Regular, Stop20Regular } from "@fluentui/react-icons";
import bohdan from "../../src-tauri/audio/announcement.ogg";
import sonia from "../../src-tauri/audio/announcement_sotnyk.ogg";
import dania from "../../src-tauri/audio/announcement_khomutovskyi.ogg";
import radio from "../../src-tauri/audio/announcement_radio_bg.ogg";
import vinnytsia from "../../src-tauri/audio/announcement_vinnytsia.ogg";
import type { AnnouncementVoice } from "../types";
import { t } from "../utils/i18n";

const recordings: Record<AnnouncementVoice, string> = {
  bohdan_hdal: bohdan,
  sonia_sotnyk: sonia,
  dania_khomutovskyi: dania,
  radio_bg: radio,
  vinnytsia_city: vinnytsia,
};

interface VoicePreviewProps {
  voice?: AnnouncementVoice;
  volume?: number;
  disabled?: boolean;
}

export default function VoicePreview({
  voice = "bohdan_hdal",
  volume = 80,
  disabled = false,
}: VoicePreviewProps) {
  const player = useRef<HTMLAudioElement>(null);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (player.current) player.current.volume = volume / 100;
  }, [volume]);

  useEffect(() => {
    const audio = player.current;
    return () => audio?.pause();
  }, []);

  const toggle = () => {
    const audio = player.current;
    if (!audio || disabled) return;
    if (!audio.paused) {
      audio.pause();
      return;
    }
    setFailed(false);
    audio.currentTime = 0;
    void audio.play().catch((error: unknown) => {
      if (!(error instanceof DOMException && error.name === "AbortError")) setFailed(true);
    });
  };

  return (
    <>
      <audio
        ref={player}
        src={recordings[voice]}
        preload="none"
        onPlay={() => setPlaying(true)}
        onPause={() => setPlaying(false)}
        onEnded={() => setPlaying(false)}
        onTimeUpdate={(event) => {
          if (event.currentTarget.currentTime >= 8) event.currentTarget.pause();
        }}
      />
      <Button
        type="button"
        appearance="subtle"
        icon={playing ? <Stop20Regular /> : <Play20Regular />}
        disabled={disabled}
        onClick={toggle}
      >
        {t(playing ? "controls.preview.stop" : "controls.preview.listen")}
      </Button>
      {failed && <Caption1 role="alert">{t("controls.preview.error")}</Caption1>}
    </>
  );
}
