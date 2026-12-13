import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Caption1,
  Card,
  CardHeader,
  Dropdown,
  Divider,
  Option,
  Slider,
  Switch,
  Text,
  makeStyles,
  mergeClasses,
  tokens,
} from "@fluentui/react-components";
import {
  ArrowSync20Regular,
  CalendarCancel20Regular,
  ClipboardCheckmarkRegular,
  ClipboardRegular,
  Clock20Regular,
  Warning20Regular,
  ClockDismiss20Regular,
} from "@fluentui/react-icons";
import { writeText, readText } from "@tauri-apps/plugin-clipboard-manager";
import type {
  AnnouncementVoice,
  AnthemVoice,
  NotificationPermission,
  PersonalDate,
  Settings,
  StatusSnapshot,
  VoiceCapabilities,
} from "../types";
import {
  exportSettings,
  getExactAlarmPermission,
  getNotificationPermission,
  importSettings,
  openExactAlarmSettings,
  openNotificationSettings,
  skipNext,
  unskipNext,
} from "../utils/api";
import { t } from "../utils/i18n";
import VoicePreview from "./VoicePreview";
import DeviceDiscoveryCard from "./DeviceDiscoveryCard";
import {
  blocksToSlots,
  normalizeSlots,
  slotAvailability,
  slotsToBlocks,
  type BodyBlock,
  type ClosingBlock,
  type PresetSlots,
} from "../utils/presetBlocks";

const bodyBlocks: BodyBlock[] = ["metronome", "silence"];
const bodyLabel = (block: BodyBlock) => t(`controls.constructor.body.${block}`);

const closingBlocks: ClosingBlock[] = ["none", "ending", "bell", "anthem"];
const closingLabel = (block: ClosingBlock) => t(`controls.constructor.closing.${block}`);

const announcementVoices: AnnouncementVoice[] = [
  "bohdan_hdal",
  "sonia_sotnyk",
  "dania_khomutovskyi",
  "radio_bg",
  "vinnytsia_city",
];

const announcementVoiceLabel = (voice: AnnouncementVoice) => t(`controls.voice.${voice}`);

const anthemVoices: AnthemVoice[] = ["default", "mykhailo_khoma", "oleksandr_ponomarov"];

const anthemVoiceLabel = (voice: AnthemVoice) => t(`controls.anthem_voice.${voice}`);

const uiThemes = ["light", "dark"];
const uiThemeLabel = (v: string) => t(`controls.ui_theme.${v}`);

const renderOptions = <T extends string>(values: readonly T[], getLabel: (v: T) => string) =>
  values.map((v) => (
    <Option key={v} value={v} text={getLabel(v)}>
      {getLabel(v)}
    </Option>
  ));

type UpdateSetting = <K extends keyof Settings>(key: K, value: Settings[K]) => void;

interface SettingsTabProps {
  settings: Settings;
  isAndroid: boolean;
  supportsVisualOverlay: boolean;
  supportsMediaResumption: boolean;
  status: StatusSnapshot;
  voices: VoiceCapabilities[];
  volumeValue: number;
  syncing: boolean;
  onUpdateSetting: UpdateSetting;
  onVolumeChange: (value: number) => void;
  onSyncNtp: () => void;
  onSettingsImported: (imported: Settings) => void;
  onPersonalDatesImported: (dates: PersonalDate[]) => void;
}

const useStyles = makeStyles({
  notificationsRow: {
    display: "flex",
    alignItems: "center",
    columnGap: tokens.spacingHorizontalM,
    flexWrap: "wrap",
  },
  notificationsIcon: {
    color: tokens.colorPaletteYellowForeground1,
    fontSize: "20px",
    display: "flex",
  },
  notificationsText: {
    flex: "1 1 160px",
    minWidth: 0,
    color: tokens.colorNeutralForeground2,
  },
  scheduleCard: {
    marginBottom: tokens.spacingVerticalM,
  },
  scheduleIcon: {
    color: tokens.colorNeutralForeground2,
    fontSize: "24px",
    display: "flex",
    alignItems: "center",
    justifyContent: "center",
  },
  scheduleIconSkipped: {
    color: tokens.colorPaletteYellowForeground1,
  },
  scheduleDesc: {
    color: tokens.colorNeutralForeground3,
  },
  card: {
    marginBottom: tokens.spacingVerticalM,
  },
  statusCard: {
    marginBottom: tokens.spacingVerticalM,
  },
  statusValue: {
    fontSize: tokens.fontSizeBase600,
    fontWeight: tokens.fontWeightSemibold,
    marginTop: tokens.spacingVerticalXS,
  },
  switchRow: {
    display: "flex",
    justifyContent: "space-between",
    alignItems: "center",
    paddingTop: tokens.spacingVerticalSNudge,
    paddingBottom: tokens.spacingVerticalSNudge,
  },
  switchLabel: {
    flex: 1,
    marginRight: tokens.spacingHorizontalM,
    minWidth: 0,
  },
  dataRow: {
    flexWrap: "wrap",
    columnGap: tokens.spacingHorizontalM,
    rowGap: tokens.spacingVerticalS,
    "& > div": {
      flex: "1 1 240px",
      minWidth: "min(100%, 240px)",
      marginRight: 0,
    },
    "& > button": {
      flexGrow: 1,
      flexShrink: 0,
      maxWidth: "100%",
    },
    "@media (max-width: 600px)": {
      flexDirection: "column",
      alignItems: "stretch",
      "& > div": {
        flex: "0 1 auto",
        minWidth: 0,
      },
      "& > button": {
        width: "100%",
      },
    },
  },
  switchDesc: {
    fontSize: tokens.fontSizeBase100,
    color: tokens.colorNeutralForeground3,
    marginTop: tokens.spacingVerticalXXS,
  },
  selectRow: {
    marginBottom: tokens.spacingVerticalM,
  },
  selectLabel: {
    fontSize: tokens.fontSizeBase200,
    marginBottom: tokens.spacingVerticalXS,
  },
  dropdown: {
    flex: 1,
  },
  volumeRow: {
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalM,
  },
  previewRow: {
    display: "grid",
    gridTemplateColumns: "minmax(0, 1fr) auto",
    alignItems: "center",
    columnGap: tokens.spacingHorizontalM,
    rowGap: tokens.spacingVerticalS,
    "& > [role=alert]": {
      gridColumn: "1 / -1",
    },
    "@media (max-width: 600px)": {
      gridTemplateColumns: "minmax(0, 1fr)",
      "& > button": {
        minHeight: "44px",
      },
    },
  },
  previewDropdown: {
    minWidth: 0,
  },
  volumeSlider: {
    flex: 1,
  },
  volumeValue: {
    fontSize: tokens.fontSizeBase200,
    minWidth: "45px",
    textAlign: "right",
  },
  infoRow: {
    fontSize: tokens.fontSizeBase100,
    color: tokens.colorNeutralForeground3,
  },
  ntpRow: {
    marginTop: tokens.spacingVerticalS,
    display: "flex",
    alignItems: "center",
    gap: tokens.spacingHorizontalS,
  },
  spinIcon: {
    animationName: {
      from: { transform: "rotate(0deg)" },
      to: { transform: "rotate(360deg)" },
    },
    animationDuration: "1s",
    animationIterationCount: "infinite",
    animationTimingFunction: "linear",
  },
});

function SwitchRow({
  id,
  label,
  desc,
  checked,
  onChange,
  disabled = false,
}: {
  id: string;
  label: string;
  desc: string;
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
}) {
  const styles = useStyles();
  return (
    <div className={styles.switchRow}>
      <div className={styles.switchLabel}>
        <Text size={200} id={`${id}-label`}>{label}</Text>
        <div className={styles.switchDesc} id={`${id}-desc`}>{desc}</div>
      </div>
      <Switch
        id={id}
        aria-labelledby={`${id}-label`}
        aria-describedby={`${id}-desc`}
        checked={checked}
        disabled={disabled}
        onChange={(_, data) => onChange(data.checked as boolean)}
      />
    </div>
  );
}

export default function SettingsTab({
  settings,
  isAndroid,
  supportsVisualOverlay,
  supportsMediaResumption,
  status,
  voices,
  volumeValue,
  syncing,
  onUpdateSetting,
  onVolumeChange,
  onSyncNtp,
  onSettingsImported,
  onPersonalDatesImported,
}: SettingsTabProps) {
  const styles = useStyles();
  const voice = voices.find((v) => v.voice === settings.announcementVoice);
  const slots = blocksToSlots(settings.blocks);
  const available = slotAvailability(slots, voice);

  const updateSlots = (changes: Partial<PresetSlots>) => {
    onUpdateSetting("blocks", slotsToBlocks(normalizeSlots({ ...slots, ...changes }, voice)));
  };

  const changeVoice = (next: AnnouncementVoice) => {
    onUpdateSetting("announcementVoice", next);
    const nextVoice = voices.find((v) => v.voice === next);
    onUpdateSetting("blocks", slotsToBlocks(normalizeSlots(slots, nextVoice)));
  };
  const [notificationPermission, setNotificationPermission] =
    useState<NotificationPermission>("unsupported");
  const [exactAlarmPermission, setExactAlarmPermission] = useState<boolean | null>(null);

  // The permission changes outside of the app, in the system dialog or settings,
  // so it is read again whenever the app comes back to the foreground.
  useEffect(() => {
    let active = true;
    const refresh = () => {
      getNotificationPermission()
        .then((permission) => {
          if (active) setNotificationPermission(permission);
        })
        .catch((err) => console.error("Failed to read the notification permission:", err));
      getExactAlarmPermission()
        .then((granted) => {
          if (active) setExactAlarmPermission(granted);
        })
        .catch((err) => console.error("Failed to read exact-alarm access:", err));
    };
    refresh();
    window.addEventListener("focus", refresh);
    document.addEventListener("visibilitychange", refresh);
    return () => {
      active = false;
      window.removeEventListener("focus", refresh);
      document.removeEventListener("visibilitychange", refresh);
    };
  }, [settings.ceremonyEnabled]);

  const [copyExportState, setCopyExportState] = useState<"idle" | "copied" | "error">("idle");
  const [importState, setImportState] = useState<"idle" | "success" | "error" | "empty">("idle");
  const [exporting, setExporting] = useState(false);
  const [importing, setImporting] = useState(false);

  const handleExportSettings = useCallback(async () => {
    if (exporting) return;
    setExporting(true);
    try {
      const json = await exportSettings();
      await writeText(json);
      setCopyExportState("copied");
      window.setTimeout(() => setCopyExportState("idle"), 2000);
    } catch {
      setCopyExportState("error");
      window.setTimeout(() => setCopyExportState("idle"), 2000);
    } finally {
      setExporting(false);
    }
  }, [exporting]);

  const handleImportSettings = useCallback(async () => {
    if (importing) return;
    setImporting(true);
    try {
      const text = await readText();
      if (!text || !text.trim()) {
        setImportState("empty");
        window.setTimeout(() => setImportState("idle"), 2000);
        return;
      }
      const bundle = await importSettings(text.trim());
      onSettingsImported(bundle.settings);
      onPersonalDatesImported(bundle.personalDates);
      setImportState("success");
      window.setTimeout(() => setImportState("idle"), 2000);
    } catch (err) {
      console.error("Failed to import settings:", err);
      setImportState("error");
      window.setTimeout(() => setImportState("idle"), 2000);
    } finally {
      setImporting(false);
    }
  }, [importing, onSettingsImported, onPersonalDatesImported]);

  return (
    <>
      <Card className={styles.scheduleCard}>
        <CardHeader
          image={
            <div
              className={mergeClasses(
                styles.scheduleIcon,
                settings.ceremonyEnabled && status.skipTomorrow && styles.scheduleIconSkipped
              )}
            >
              {!settings.ceremonyEnabled ? (
                <ClockDismiss20Regular />
              ) : status.skipTomorrow ? (
                <CalendarCancel20Regular />
              ) : (
                <Clock20Regular />
              )}
            </div>
          }
          header={
            <Text weight="semibold">
              {!settings.ceremonyEnabled
                ? t("controls.schedule_card.disabled_title")
                : status.skipTomorrow
                ? t("controls.schedule_card.skipped_title")
                : t("controls.schedule_card.scheduled_title")}
            </Text>
          }
          description={
            <Caption1 className={styles.scheduleDesc}>
              {!settings.ceremonyEnabled
                ? t("controls.schedule_card.disabled_desc")
                : status.skipTomorrow
                ? t("controls.schedule_card.skipped_desc")
                : settings.weekdaysOnly
                ? t("controls.schedule_card.scheduled_desc_weekdays")
                : t("controls.schedule_card.scheduled_desc_daily")}
            </Caption1>
          }
          action={
            settings.ceremonyEnabled ? (
              <Button
                appearance={status.skipTomorrow ? "primary" : "secondary"}
                onClick={status.skipTomorrow ? unskipNext : skipNext}
              >
                {status.skipTomorrow
                  ? t("controls.schedule_card.resume_button")
                  : t("controls.schedule_card.skip_button")}
              </Button>
            ) : undefined
          }
        />
        {settings.ceremonyEnabled && notificationPermission === "denied" && (
          <>
            <Divider />
            <div className={styles.notificationsRow}>
              <span className={styles.notificationsIcon}>
                <Warning20Regular />
              </span>
              <div className={styles.notificationsText}>
                <Text size={200} weight="semibold" block>
                  {t("controls.notifications_blocked.title")}
                </Text>
                <Caption1>{t("controls.notifications_blocked.description")}</Caption1>
              </div>
              <Button
                appearance="subtle"
                size="small"
                onClick={() =>
                  openNotificationSettings().catch((err) =>
                    console.error("Failed to open the notification settings:", err),
                  )
                }
              >
                {t("controls.notifications_blocked.action")}
              </Button>
            </div>
          </>
        )}
        {settings.ceremonyEnabled && exactAlarmPermission === false && (
          <>
            <Divider />
            <div className={styles.notificationsRow}>
              <span className={styles.notificationsIcon}>
                <Warning20Regular />
              </span>
              <div className={styles.notificationsText}>
                <Text size={200} weight="semibold" block>
                  {t("controls.exact_alarm_blocked.title")}
                </Text>
                <Caption1>{t("controls.exact_alarm_blocked.description")}</Caption1>
              </div>
              <Button
                appearance="subtle"
                size="small"
                onClick={() =>
                  openExactAlarmSettings().catch((err) =>
                    console.error("Failed to open exact-alarm settings:", err),
                  )
                }
              >
                {t("controls.exact_alarm_blocked.action")}
              </Button>
            </div>
          </>
        )}
      </Card>

      <Card className={styles.card}>
        <Text size={100} weight="semibold" block>
          {t("sections.general")}
        </Text>
        <SwitchRow
          id="ceremonyToggle"
          label={t("controls.ceremony.label")}
          desc={t("controls.ceremony.description")}
          checked={settings.ceremonyEnabled}
          onChange={(v) => onUpdateSetting("ceremonyEnabled", v)}
        />
        <Divider />
        <SwitchRow
          id="autostartToggle"
          label={t("controls.autostart.label")}
          desc={t("controls.autostart.description")}
          checked={settings.autostartEnabled}
          onChange={(v) => onUpdateSetting("autostartEnabled", v)}
        />
        <Divider />
        <SwitchRow
          id="weekdaysToggle"
          label={t("controls.weekdays.label")}
          desc={t("controls.weekdays.description")}
          checked={settings.weekdaysOnly}
          onChange={(v) => onUpdateSetting("weekdaysOnly", v)}
        />
        <Divider />
        <SwitchRow
          id="useSystemThemeToggle"
          label={t("controls.use_system_theme.label")}
          desc={t("controls.use_system_theme.description")}
          checked={settings.useSystemTheme ?? true}
          onChange={(v) => onUpdateSetting("useSystemTheme", v)}
        />
        {!settings.useSystemTheme && (
          <>
            <Divider />
            <div className={styles.selectRow}>
              <div className={styles.selectLabel}>{t("controls.ui_theme.label")}</div>
              <div className={styles.volumeRow}>
                <Dropdown
                  className={styles.dropdown}
                  value={uiThemeLabel(settings.uiTheme ?? "light")}
                  selectedOptions={[settings.uiTheme ?? "light"]}
                  onOptionSelect={(_, data) => onUpdateSetting("uiTheme", data.optionValue as "light" | "dark")}
                >
                  {renderOptions(uiThemes, uiThemeLabel)}
                </Dropdown>
              </div>
            </div>
          </>
        )}
        <Divider />
        <div>
          <div className={styles.selectLabel}>{t("controls.grace.label")}</div>
          <div className={styles.volumeRow}>
            <Slider
              className={styles.volumeSlider}
              min={0}
              max={5}
              value={settings.lateStartGraceMinutes}
              onChange={(_, data) => {
                onUpdateSetting("lateStartGraceMinutes", data.value);
              }}
            />
            <Text size={200} className={styles.volumeValue}>
              {settings.lateStartGraceMinutes}{t("controls.grace.unit")}
            </Text>
          </div>
        </div>
        <Divider />
        <SwitchRow
          id="systemTimeToggle"
          label={t("controls.system_time.label")}
          desc={t("controls.system_time.description")}
          checked={settings.systemTimeOnly}
          onChange={(v) => onUpdateSetting("systemTimeOnly", v)}
        />
        <Divider />
        <SwitchRow
          id="showNearbyPersonalDatesToggle"
          label={t("controls.show_nearby_personal_dates.label")}
          desc={t("controls.show_nearby_personal_dates.description")}
          checked={settings.showNearbyPersonalDates}
          onChange={(v) => onUpdateSetting("showNearbyPersonalDates", v)}
        />
      </Card>

      <Card className={styles.card}>
        <Text size={100} weight="semibold" block>
          {t("sections.reminder")}
        </Text>
        <SwitchRow
          id="reminderToggle"
          label={t("controls.reminder.label")}
          desc={t("controls.reminder.description")}
          checked={settings.reminderEnabled}
          onChange={(v) => onUpdateSetting("reminderEnabled", v)}
        />
        {settings.reminderEnabled && (
          <>
            <Divider />
            <div className={styles.volumeRow}>
              <Dropdown
                className={styles.dropdown}
                value={
                  settings.reminderMinutesBefore === 0
                    ? t("controls.reminder.immediately")
                    : `${t("controls.reminder.in")} ${settings.reminderMinutesBefore} ${t("controls.grace.unit")}`
                }
                selectedOptions={[String(settings.reminderMinutesBefore)]}
                onOptionSelect={(_, data) =>
                  onUpdateSetting("reminderMinutesBefore", Number(data.optionValue))
                }
              >
                <Option value="0" text={t("controls.reminder.immediately")}>
                  {t("controls.reminder.immediately")}
                </Option>
                {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => (
                  <Option
                    key={n}
                    value={String(n)}
                    text={`${t("controls.reminder.in")} ${n} ${t("controls.grace.unit")}`}
                  >
                    {t("controls.reminder.in")} {n} {t("controls.grace.unit")}
                  </Option>
                ))}
              </Dropdown>
            </div>
          </>
        )}
        {supportsVisualOverlay && (
          <>
            <Divider />
            <SwitchRow
              id="overlayToggle"
              label={t("controls.overlay.label")}
              desc={t("controls.overlay.description")}
              checked={settings.showVisualOverlay}
              onChange={(v) => onUpdateSetting("showVisualOverlay", v)}
            />
            {settings.showVisualOverlay && (
              <>
                <Divider />
                <SwitchRow
                  id="flagAnimationToggle"
                  label={t("controls.flag_animation.label")}
                  desc={t("controls.flag_animation.description")}
                  checked={settings.showFlagAnimation}
                  onChange={(v) => onUpdateSetting("showFlagAnimation", v)}
                />
              </>
            )}
          </>
        )}
      </Card>

      <Card className={styles.card}>
        <Text size={100} weight="semibold" block>
          {t("sections.audio_mode")}
        </Text>
        <div className={styles.selectRow}>
          <div className={styles.selectLabel}>{t("controls.voice.label")}</div>
          <div className={styles.previewRow}>
            <Dropdown
              className={styles.previewDropdown}
              value={announcementVoiceLabel(settings.announcementVoice)}
              selectedOptions={[settings.announcementVoice]}
              onOptionSelect={(_, data) =>
                changeVoice(data.optionValue as AnnouncementVoice)
              }
            >
              {renderOptions(announcementVoices, announcementVoiceLabel)}
            </Dropdown>
            <VoicePreview
              key={settings.announcementVoice + String(status.ceremonyActive)}
              voice={settings.announcementVoice}
              volume={volumeValue}
              volumePriority={settings.volumePriority}
              headphoneVolume={
                isAndroid && settings.headphoneVolumeEnabled ? settings.headphoneVolume : null
              }
              disabled={status.ceremonyActive}
            />
          </div>
        </div>
        <div className={styles.selectLabel}>{t("controls.constructor.description")}</div>
        <Divider />
        <SwitchRow
          id="openingBellToggle"
          label={t("controls.constructor.opening_bell.label")}
          desc={
            available.openingBell
              ? t("controls.constructor.opening_bell.description")
              : t("controls.constructor.opening_bell.unavailable")
          }
          checked={slots.openingBell}
          disabled={!available.openingBell}
          onChange={(v) => updateSlots({ openingBell: v })}
        />
        <Divider />
        <SwitchRow
          id="announcementToggle"
          label={t("controls.constructor.announcement.label")}
          desc={t("controls.constructor.announcement.description")}
          checked={slots.announcement}
          onChange={(v) => updateSlots({ announcement: v })}
        />
        <Divider />
        <div className={styles.selectRow}>
          <div className={styles.selectLabel}>{t("controls.constructor.body.label")}</div>
          <div className={styles.volumeRow}>
            <Dropdown
              className={styles.dropdown}
              value={bodyLabel(slots.body)}
              selectedOptions={[slots.body]}
              onOptionSelect={(_, data) => updateSlots({ body: data.optionValue as BodyBlock })}
            >
              {renderOptions(bodyBlocks, bodyLabel)}
            </Dropdown>
          </div>
        </div>
        <div className={styles.selectRow}>
          <div className={styles.selectLabel}>{t("controls.constructor.closing.label")}</div>
          <div className={styles.volumeRow}>
            <Dropdown
              className={styles.dropdown}
              value={closingLabel(slots.closing)}
              selectedOptions={[slots.closing]}
              onOptionSelect={(_, data) => updateSlots({ closing: data.optionValue as ClosingBlock })}
            >
              {closingBlocks.map((block) => (
                <Option
                  key={block}
                  value={block}
                  text={closingLabel(block)}
                  disabled={block === "ending" && !available.ending}
                >
                  {closingLabel(block)}
                </Option>
              ))}
            </Dropdown>
          </div>
        </div>
        {slots.closing === "anthem" && (
          <div className={styles.selectRow}>
            <div className={styles.selectLabel}>{t("controls.anthem_voice.label")}</div>
            <div className={styles.volumeRow}>
              <Dropdown
                className={styles.dropdown}
                value={anthemVoiceLabel(settings.anthemVoice)}
                selectedOptions={[settings.anthemVoice]}
                onOptionSelect={(_, data) =>
                  onUpdateSetting("anthemVoice", data.optionValue as AnthemVoice)
                }
              >
                {renderOptions(anthemVoices, anthemVoiceLabel)}
              </Dropdown>
            </div>
          </div>
        )}
        <div>
          <div className={styles.selectLabel}>{t("controls.volume.label")}</div>
          <div className={styles.volumeRow}>
            <Slider
              className={styles.volumeSlider}
              min={0}
              max={100}
              value={volumeValue}
              onChange={(_, data) => {
                onVolumeChange(data.value);
                onUpdateSetting("volume", data.value);
              }}
            />
            <Text size={200} className={styles.volumeValue}>
              {volumeValue}%
            </Text>
          </div>
        </div>
        {isAndroid && (
          <>
            <Divider />
            <SwitchRow
              id="headphoneVolumeToggle"
              label={t("controls.headphone_volume.label")}
              desc={t("controls.headphone_volume.description")}
              checked={settings.headphoneVolumeEnabled}
              onChange={(enabled) => onUpdateSetting("headphoneVolumeEnabled", enabled)}
            />
            {settings.headphoneVolumeEnabled && (
              <div>
                <div className={styles.selectLabel}>{t("controls.headphone_volume.level")}</div>
                <div className={styles.volumeRow}>
                  <Slider
                    className={styles.volumeSlider}
                    min={0}
                    max={100}
                    value={settings.headphoneVolume}
                    aria-label={t("controls.headphone_volume.level")}
                    onChange={(_, data) => onUpdateSetting("headphoneVolume", data.value)}
                  />
                  <Text size={200} className={styles.volumeValue}>
                    {settings.headphoneVolume}%
                  </Text>
                </div>
              </div>
            )}
          </>
        )}
      </Card>

      <Card className={styles.card}>
        <Text size={100} weight="semibold" block>
          {t("sections.system")}
        </Text>
        <SwitchRow
          id="pauseToggle"
          label={t("controls.pause.label")}
          desc={t("controls.pause.description")}
          checked={settings.pauseOtherPlayers}
          onChange={(v) => onUpdateSetting("pauseOtherPlayers", v)}
        />
        <Divider />
        {supportsMediaResumption && settings.pauseOtherPlayers && (
          <>
            <SwitchRow
              id="resumeToggle"
              label={t("controls.resume.label")}
              desc={t("controls.resume.description")}
              checked={settings.resumeAfterCeremony}
              onChange={(v) => onUpdateSetting("resumeAfterCeremony", v)}
            />
            <Divider />
          </>
        )}
        <SwitchRow
          id="volumePriorityToggle"
          label={t("controls.volume_priority.label")}
          desc={t("controls.volume_priority.description")}
          checked={settings.volumePriority}
          onChange={(v) => onUpdateSetting("volumePriority", v)}
        />
        <Divider />
        <SwitchRow
          id="autoUnmuteToggle"
          label={t("controls.auto_unmute.label")}
          desc={t("controls.auto_unmute.description")}
          checked={settings.autoUnmute}
          onChange={(v) => onUpdateSetting("autoUnmute", v)}
        />
      </Card>

      <Card className={styles.card}>
        <Text size={100} weight="semibold" block>
          {t("sections.data")}
        </Text>
        <div className={mergeClasses(styles.switchRow, styles.dataRow)}>
          <div className={styles.switchLabel}>
            <Text weight="medium">{t("controls.export.label")}</Text>
            <div className={styles.switchDesc}>{t("controls.export.description")}</div>
          </div>
          <Button
            appearance="secondary"
            icon={copyExportState === "copied" ? <ClipboardCheckmarkRegular /> : <ClipboardRegular />}
            onClick={handleExportSettings}
            disabled={exporting}
          >
            {copyExportState === "copied"
              ? t("controls.export.copied")
              : copyExportState === "error"
              ? t("controls.export.error")
              : t("controls.export.button")}
          </Button>
        </div>
        <Divider />
        <div className={mergeClasses(styles.switchRow, styles.dataRow)}>
          <div className={styles.switchLabel}>
            <Text weight="medium">{t("controls.import.label")}</Text>
            <div className={styles.switchDesc}>{t("controls.import.description")}</div>
          </div>
          <Button
            appearance="secondary"
            icon={importState === "success" ? <ClipboardCheckmarkRegular /> : <ClipboardRegular />}
            onClick={handleImportSettings}
            disabled={importing}
          >
            {importState === "success"
              ? t("controls.import.success")
              : importState === "empty"
              ? t("controls.import.empty")
              : importState === "error"
              ? t("controls.import.error")
              : t("controls.import.button")}
          </Button>
        </div>
      </Card>

      <DeviceDiscoveryCard />

      <Card className={styles.statusCard}>
        <div className={styles.infoRow}>
          <div>
            {t("status.last_ceremony")}: <strong>{status.lastActivation ?? "—"}</strong>
          </div>
          <div className={styles.ntpRow}>
            {t("status.ntp_sync")}: <strong>{status.lastNtpSync ?? "—"}</strong>
            <Button
              size="small"
              appearance="transparent"
              icon={
                <ArrowSync20Regular
                  className={syncing ? styles.spinIcon : undefined}
                />
              }
              disabled={syncing}
              onClick={onSyncNtp}
            >
              {t("buttons.sync")}
            </Button>
          </div>
        </div>
      </Card>
    </>
  );
}
