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
  const pending = useRef(false);
  const levels = useRef({ volume, headphoneVolume, volumePriority });
  const session = useRef<string | null>(null);
  // Sessions that ended before their ID reached the component.
  const endedEarly = useRef(new Map<string, boolean>());
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);
  const [listenerReady, setListenerReady] = useState(false);
  const unavailable = disabled || !listenerReady;

  useEffect(() => {
    let disposed = false;
    let unlisten: (() => void) | undefined;
    void onVoicePreviewFinished(({ id, failed: error }) => {
      if (disposed) return;
      if (id !== session.current) {
        if (pending.current) endedEarly.current.set(id, error);
        return;
      }
      session.current = null;
      setPlaying(false);
      setFailed(error);
    }).then((stop) => {
      if (disposed) {
        stop();
        return;
      }
      unlisten = stop;
      setListenerReady(true);
    }).catch(() => {
      if (!disposed) setFailed(true);
    });
    return () => {
      disposed = true;
      unlisten?.();
      pending.current = false;
      const id = session.current;
      session.current = null;
      if (id) void stopVoicePreview(id).catch(() => undefined);
    };
  }, []);

  useEffect(() => {
    const id = session.current;
    levels.current = { volume, headphoneVolume, volumePriority };
    if (id) void updateVoicePreviewVolume(id, volume, headphoneVolume, volumePriority).catch(() => undefined);
  }, [volume, headphoneVolume, volumePriority]);

  const toggle = async () => {
    if (unavailable || pending.current) return;
    const current = session.current;
    if (current) {
      await stopVoicePreview(current).catch(() => undefined);
      return;
    }
    pending.current = true;
    setFailed(false);
    try {
      const id = await startVoicePreview(voice, volume, headphoneVolume, volumePriority);
      if (!pending.current) {
        await stopVoicePreview(id);
        return;
      }
      const earlyFailure = endedEarly.current.get(id);
      if (earlyFailure !== undefined) {
        setFailed(earlyFailure);
        return;
      }
      session.current = id;
      setPlaying(true);
      const latest = levels.current;
      if (latest.volume !== volume || latest.headphoneVolume !== headphoneVolume ||
          latest.volumePriority !== volumePriority) {
        await updateVoicePreviewVolume(id, latest.volume, latest.headphoneVolume, latest.volumePriority)
          .catch(() => undefined);
      }
    } catch {
      if (pending.current) setFailed(true);
    } finally {
      endedEarly.current.clear();
      pending.current = false;
    }
  };

  return (
    <>
      <Button
        type="button"
        appearance="subtle"
        icon={playing ? <Stop20Regular /> : <Play20Regular />}
        disabled={unavailable}
        onClick={() => void toggle()}
      >
        {t(playing ? "controls.preview.stop" : "controls.preview.listen")}
      </Button>
      {failed && <Caption1 role="alert">{t("controls.preview.error")}</Caption1>}
    </>
  );
}
