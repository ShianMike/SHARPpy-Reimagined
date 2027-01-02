import { useId, type ReactNode } from "react";
import { ArrowCounterClockwiseIcon } from "@phosphor-icons/react";
import { DEFAULT_UNITS, TEMPERATURE_UNITS, WIND_UNITS } from "../../lib/displayUnits";
import { useUiStore } from "../../stores/uiStore";
import { Action } from "../../ui/Controls";
import styles from "./SettingsView.module.css";
import choices from "./PreferenceChoices.module.css";

const NAMES = { source: "Source units", "°C": "Celsius", "°F": "Fahrenheit", kt: "Knots", "km/h": "Kilometres/h", mph: "Miles/h", "m/s": "Metres/s" };

export function UnitSettings(): ReactNode {
  const name = useId();
  const units = useUiStore((state) => state.units);
  const changed = units.temperature !== DEFAULT_UNITS.temperature || units.wind !== DEFAULT_UNITS.wind;
  return <div className={styles.units}>
    <section className={choices.section}>
      <fieldset className={choices.fieldset}><legend>Temperature</legend>
        <div className={choices.options}>{TEMPERATURE_UNITS.map((value) => <label key={value} className={choices.unitChoice}>
          <input type="radio" name={`${name}-temperature`} aria-label={`${value === "source" ? "Auto" : value} ${NAMES[value]}`} value={value} checked={units.temperature === value} onChange={() => { useUiStore.getState().setUnits({ ...units, temperature: value }); }} />
          <strong>{value === "source" ? "Auto" : value}</strong>
          <small>{NAMES[value]}</small>
        </label>)}</div>
      </fieldset>
    </section>
    <section className={choices.section}>
      <fieldset className={choices.fieldset}><legend>Wind speed</legend>
        <div className={choices.options} data-columns="4">{WIND_UNITS.map((value) => <label key={value} className={choices.unitChoice}>
          <input type="radio" name={`${name}-wind`} aria-label={`${value} ${NAMES[value]}`} value={value} checked={units.wind === value} onChange={() => { useUiStore.getState().setUnits({ ...units, wind: value }); }} />
          <strong>{value}</strong>
          <small>{NAMES[value]}</small>
        </label>)}</div>
      </fieldset>
    </section>
    <footer className={choices.unitsFooter}><p>Beta applies this choice to temperature and dewpoint only. The Skew-T axis stays in °C, lapse rates in °C/km and barbs in kt. Classic keeps its units.</p><Action aria-label="Reset units" disabled={!changed} onClick={() => { useUiStore.getState().setUnits(DEFAULT_UNITS); }}><ArrowCounterClockwiseIcon className="icon-sm" aria-hidden="true" />Reset units</Action></footer>
  </div>;
}
