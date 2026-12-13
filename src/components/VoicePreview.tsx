import { useEffect, useRef, useState } from "react";
import { Button, Caption1 } from "@fluentui/react-components";
import { Play20Regular, Stop20Regular } from "@fluentui/react-icons";
import type { AnnouncementVoice } from "../types";
import {
  onVoicePreviewFinished,
  startVoicePreview,
  stopVoicePreview,
  updateVoicePreviewVolume,
} from "../utils/api";
import { t } from "../utils/i18n";

interface VoicePreviewProps {
  voice: AnnouncementVoice;
  volume: number;
  /** Separate headphone level, or null when it does not apply. */
  headphoneVolume: number | null;
  volumePriority: boolean;
  disabled: boolean;
}

export default function VoicePreview({
  voice,
  volume,
  headphoneVolume,
  volumePriority,
  disabled,
}: VoicePreviewProps) {
  const session = useRef<string | null>(null);
  // Sessions that ended before their ID reached the component.
  const endedEarly = useRef(new Set<string>());
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    const unlisten = onVoicePreviewFinished(({ id, failed: error }) => {
      if (id !== session.current) {
        endedEarly.current.add(id);
        return;
      }
      session.current = null;
      setPlaying(false);
      setFailed(error);
    });
    return () => {
      void unlisten.then((stop) => stop());
      const id = session.current;
      session.current = null;
      if (id) void stopVoicePreview(id).catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    const id = session.current;
    if (id) void updateVoicePreviewVolume(id, volume, headphoneVolume, volumePriority).catch(() => undefined);
  }, [volume, headphoneVolume, volumePriority]);

  const toggle = async () => {
    if (disabled) return;
    const current = session.current;
    if (current) {
      await stopVoicePreview(current).catch(() => undefined);
      return;
    }
    setFailed(false);
    try {
      const id = await startVoicePreview(voice, volume, headphoneVolume, volumePriority);
      if (endedEarly.current.delete(id)) return;
      session.current = id;
      setPlaying(true);
    } catch {
      setFailed(true);
    }
  };

  return (
    <>
      <Button
        type="button"
        appearance="subtle"
        icon={playing ? <Stop20Regular /> : <Play20Regular />}
        disabled={disabled}
        onClick={() => void toggle()}
      >
        {t(playing ? "controls.preview.stop" : "controls.preview.listen")}
      </Button>
      {failed && <Caption1 role="alert">{t("controls.preview.error")}</Caption1>}
    </>
  );
}
