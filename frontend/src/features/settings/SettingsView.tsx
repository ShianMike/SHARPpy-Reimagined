import { CaretDownIcon, CaretRightIcon, CpuIcon, DownloadSimpleIcon, HardDriveIcon, ListIcon, MonitorIcon, PaletteIcon, PlayIcon, RulerIcon, SlidersHorizontalIcon } from "@phosphor-icons/react";
import { useRef, useState, type ReactNode } from "react";
import { CapabilityTable } from "./CapabilityTable";
import { GraphicsSettings } from "./GraphicsSettings";
import { AppearanceSettings, PlaybackSettings } from "./AppearanceSettings";
import { UpdateSettings } from "./UpdateSettings";
import { UnitSettings } from "./UnitSettings";
import { StorageSettings } from "./StorageSettings";
import { WorkspaceSettings } from "./WorkspaceSettings";
import styles from "./SettingsView.module.css";

const SECTIONS = [
  { id: "workspace", label: "Workspace", icon: SlidersHorizontalIcon, description: "Manage the setup that opens with the app." },
  { id: "appearance", label: "Appearance", icon: PaletteIcon, description: "Adjust UI scale, workspace theme and sounding colors." },
  { id: "units", label: "Units", icon: RulerIcon, description: "Set the units for temperature and wind speed." },
  { id: "playback", label: "Playback", icon: PlayIcon, description: "Set the pace of forecast and live timelines." },
  { id: "graphics", label: "Map Rendering", icon: MonitorIcon, description: "Balance map detail with performance on this computer." },
  { id: "storage", label: "Storage", icon: HardDriveIcon, description: "Manage downloaded weather data." },
  { id: "diagnostics", label: "Device Info", icon: CpuIcon, description: "Inspect the graphics device and map renderer." },
  { id: "updates", label: "Updates", icon: DownloadSimpleIcon, description: "Check your version and see what’s new." },
] as const;

export function SettingsView(): ReactNode {
  const [section, setSection] = useState<(typeof SECTIONS)[number]["id"]>("appearance");
  const [menuOpen, setMenuOpen] = useState(false);
  const menuButton = useRef<HTMLButtonElement>(null);
  const current = SECTIONS.find((item) => item.id === section) ?? SECTIONS[0];
  return <div className={styles.view} data-testid="settings-view">
    <aside className={styles.sidebar} onKeyDown={(event) => {
      if (menuOpen && event.key === "Escape") {
        event.stopPropagation();
        setMenuOpen(false);
        menuButton.current?.focus();
      }
    }}>
      <header>
        <h1>Settings</h1>
        <button type="button" ref={menuButton} className={styles.menuButton} aria-expanded={menuOpen}
          aria-controls="settings-navigation" onClick={() => { setMenuOpen(!menuOpen); }}>
          <ListIcon className="icon" aria-hidden="true" />Sections<CaretDownIcon className="icon-sm" aria-hidden="true" />
        </button>
      </header>
      <nav id="settings-navigation" className={styles.navigation} aria-label="Settings sections" data-open={menuOpen}>
        {SECTIONS.map((item) => <button key={item.id} type="button" aria-current={section === item.id ? "true" : undefined}
          aria-controls="settings-content" onClick={() => {
            setSection(item.id);
            if (menuOpen) {
              setMenuOpen(false);
              menuButton.current?.focus();
            }
          }}>
          <item.icon className="icon" weight={section === item.id ? "fill" : "regular"} aria-hidden="true" />
          <span>{item.label}<small aria-hidden="true">{item.description}</small></span>
          {section === item.id ? <CaretRightIcon className="icon-sm" aria-hidden="true" /> : null}
        </button>)}
      </nav>
      <p className={styles.saved}>Changes save automatically on this device.</p>
    </aside>
    <section key={section} data-motion="fade" id="settings-content" className={styles.content} aria-labelledby="settings-section-title">
      <header className={styles.heading}><h2 id="settings-section-title">{current.label}</h2><p>{current.description}</p></header>
      <div className={styles.settingsBody}>
        {section === "workspace" ? <WorkspaceSettings /> : null}
        {section === "appearance" ? <AppearanceSettings /> : null}
        {section === "playback" ? <PlaybackSettings /> : null}
        {section === "graphics" ? <GraphicsSettings /> : null}
        {section === "units" ? <UnitSettings /> : null}
        {section === "storage" ? <StorageSettings /> : null}
        {section === "diagnostics" ? <div className={styles.section}><CapabilityTable /></div> : null}
        {section === "updates" ? <UpdateSettings /> : null}
      </div>
    </section>
  </div>;
}
