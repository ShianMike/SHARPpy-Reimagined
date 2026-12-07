import { CpuIcon, DownloadSimpleIcon, HardDriveIcon, MonitorIcon, PaletteIcon, PlayIcon, RulerIcon, SlidersHorizontalIcon } from "@phosphor-icons/react";
import { useState, type CSSProperties, type ReactNode } from "react";
import { CapabilityTable } from "./CapabilityTable";
import { GraphicsSettings } from "./GraphicsSettings";
import { AppearanceSettings } from "./AppearanceSettings";
import { UpdateSettings } from "./UpdateSettings";
import { UnitSettings } from "./UnitSettings";
import { StorageSettings } from "./StorageSettings";
import { WorkspaceSettings } from "./WorkspaceSettings";
import styles from "./SettingsView.module.css";

const SECTIONS = [
  { id: "workspace", label: "Workspace", icon: SlidersHorizontalIcon, description: "Keep your setup between sessions, or start fresh." },
  { id: "appearance", label: "Appearance", icon: PaletteIcon, description: "Choose how the workspace looks on your screen." },
  { id: "units", label: "Units", icon: RulerIcon, description: "Choose how temperature and wind values are displayed." },
  { id: "playback", label: "Playback", icon: PlayIcon, description: "Set the pace of forecast and live timelines." },
  { id: "graphics", label: "Map rendering", icon: MonitorIcon, description: "Balance map detail with performance on this computer." },
  { id: "storage", label: "Storage", icon: HardDriveIcon, description: "See what’s cached and free up space on this device." },
  { id: "diagnostics", label: "Device Info", icon: CpuIcon, description: "Graphics capabilities and the current renderer state." },
  { id: "updates", label: "Updates", icon: DownloadSimpleIcon, description: "See what’s new and get desktop updates." },
] as const;

export function SettingsView(): ReactNode {
  const [section, setSection] = useState<(typeof SECTIONS)[number]["id"]>("appearance");
  const current = SECTIONS.find((item) => item.id === section) ?? SECTIONS[0];
  return <div className={styles.view} data-testid="settings-view">
    <aside className={styles.sidebar}><header><h1>Settings</h1></header>
      <nav className={styles.navigation} aria-label="Settings sections" data-selection-track="vertical"
        style={{ "--selection-index": SECTIONS.indexOf(current) } as CSSProperties}>
        {SECTIONS.map((item) => <button key={item.id} type="button" aria-current={section === item.id ? "true" : undefined} aria-controls="settings-content" onClick={() => { setSection(item.id); }}><item.icon className="icon" aria-hidden="true" />{item.label}</button>)}
      </nav>
      <p className={styles.saved}>Changes save automatically on this device.</p>
    </aside>
    <section key={section} data-motion="fade" id="settings-content" className={styles.content} aria-labelledby="settings-section-title">
      <header className={styles.heading}><h2 id="settings-section-title">{current.label}</h2><p>{current.description}</p></header>
      <div className={styles.settingsBody}>
        {section === "workspace" ? <WorkspaceSettings /> : null}
        {section === "appearance" || section === "playback" ? <AppearanceSettings section={section} /> : null}
        {section === "graphics" ? <GraphicsSettings /> : null}
        {section === "units" ? <UnitSettings /> : null}
        {section === "storage" ? <StorageSettings /> : null}
        {section === "diagnostics" ? <div className={styles.section}><CapabilityTable /></div> : null}
        {section === "updates" ? <UpdateSettings /> : null}
      </div>
    </section>
  </div>;
}
