import { useState } from "react";
import { Button } from "@fluentui/react-components";
import { Play20Regular, Stop20Regular } from "@fluentui/react-icons";
import { t } from "../utils/i18n";

export default function VoicePreview() {
  const [previewActive, setPreviewActive] = useState(false);

  return (
    <Button
      type="button"
      appearance="subtle"
      icon={previewActive ? <Stop20Regular /> : <Play20Regular />}
      onClick={() => setPreviewActive((active) => !active)}
    >
      {t(previewActive ? "controls.preview.stop" : "controls.preview.listen")}
    </Button>
  );
}
