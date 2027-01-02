import { CloudLightningIcon, CloudRainIcon, ArrowSquareOutIcon, ArrowsClockwiseIcon, SnowflakeIcon, type Icon } from "@phosphor-icons/react";
import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import {
  OUTLOOK_DAYS,
  WPC_WINTER_PRODUCTS,
  WPC_WINTER_PRODUCT_LABELS,
  type OutlookDay,
  type OutlookProductKey,
  type WpcWinterProduct,
} from "../../types/map";
import { IconAction } from "../../ui/Controls";
import { OutlookDiscussionSummary } from "./OutlookDiscussionSummary";
import { SPC_PRODUCTS_BY_DAY, useBriefingOutlook } from "./useBriefingOutlook";
import styles from "./OutlookBriefing.module.css";

export type OutlookBriefingKind = "convective" | "ero" | "winter";

const KINDS: readonly { key: OutlookBriefingKind; label: string; short?: string; icon: Icon }[] = [
  { key: "convective", label: "Convective", icon: CloudLightningIcon },
  { key: "ero", label: "Excessive Rainfall", short: "Rainfall", icon: CloudRainIcon },
  { key: "winter", label: "Winter Weather", short: "Winter", icon: SnowflakeIcon },
];

const SPC_PRODUCTS: Record<OutlookProductKey, string> = {
  cat: "Categorical",
  torn: "Tornado",
  wind: "Wind",
  hail: "Hail",
  prob: "Severe Probability",
};
const utc = new Intl.DateTimeFormat("en-GB", { month: "short", day: "2-digit", hour: "2-digit", minute: "2-digit", hourCycle: "h23", timeZone: "UTC" });
const EMPTY_AREAS = [] as const;

export function OutlookBriefing({ initialKind = "convective" }: { initialKind?: OutlookBriefingKind }): ReactNode {
  const [kind, setKind] = useState<OutlookBriefingKind>(initialKind);
  const [day, setDay] = useState<OutlookDay>(1);
  const [spcProduct, setSpcProduct] = useState<OutlookProductKey>("cat");
  const [winterProduct, setWinterProduct] = useState<WpcWinterProduct>("winter-overall");
  const [now, setNow] = useState(Date.now);

  useEffect(() => {
    const update = (): void => { setNow(Date.now()); };
    const timer = window.setInterval(update, 30_000);
    window.addEventListener("focus", update);
    document.addEventListener("visibilitychange", update);
    return () => { window.clearInterval(timer); window.removeEventListener("focus", update); document.removeEventListener("visibilitychange", update); };
  }, []);

  const query = useBriefingOutlook(kind === "convective"
    ? { agency: "spc", day, product: spcProduct }
    : { agency: "wpc", day, product: kind === "winter" ? winterProduct : "ero" });

  const dayLabel = `Day ${String(day)}`;
  const nowIso = new Date(now).toISOString();
  const outlook = query.data?.outlook;
  const validFrom = outlook?.validFrom ?? null;
  const validTo = outlook?.validTo ?? null;
  const start = Date.parse(validFrom ?? "");
  const end = Date.parse(validTo ?? "");
  const available = outlook != null && validFrom !== null && validTo !== null && start < end && now < end
    && (outlook.issued === null || Date.parse(outlook.issued) <= now);
  const current = available && start <= now;
  const areas = available ? outlook.areas : EMPTY_AREAS;
  const ranked = useMemo(() => [...areas].filter((area) => !area.hatch).sort((a, b) => b.rank - a.rank), [areas]);
  const highest = ranked[0];
  const states = outlook?.affectedStates;
  const affectedAreas = highest === undefined ? "None" : states === undefined ? "Unavailable" : states.join(", ") || "None";
  const headline = available ? highest?.description || highest?.label || "No Areas Outlined" : query.isPending ? `Loading ${dayLabel} Outlook…` : "Outlook Unavailable";
  const legend = ranked.filter((area, index) => ranked.findIndex((item) => item.label === area.label) === index).reverse();

  const agency = kind === "convective" ? "Storm Prediction Center" : "Weather Prediction Center";
  const title = kind === "convective" ? "Convective Outlook" : kind === "ero" ? "Excessive Rainfall Outlook" : "Winter Weather Outlook";
  const sourceUrl = kind === "convective"
    ? `https://www.spc.noaa.gov/products/outlook/day${String(day)}otlk.html`
    : outlook?.sourceUrl || (kind === "winter"
      ? "https://www.wpc.ncep.noaa.gov/wwd/wssi/wssi.php"
      : `https://www.wpc.ncep.noaa.gov/qpf/ero.php?opt=curr&day=${String(day)}`);
  const agencyShort = kind === "convective" ? "NOAA / NWS SPC" : "NOAA / NWS WPC";
  const refreshLabel = kind === "convective" ? `Refresh ${dayLabel} outlook` : `Refresh ${dayLabel} WPC outlook`;

  const note = kind === "convective"
    ? (spcProduct === "cat"
      ? "Thunderstorm areas are separate from the five severe-risk categories."
      : spcProduct === "prob"
        ? "Combined probabilities cover tornadoes, damaging winds, or large hail within 25 miles of a point."
        : "Probabilities describe the chance of this hazard within 25 miles of a point.")
      + " Check local warnings for immediate hazards."
    : kind === "ero"
      ? "Excessive rainfall probabilities represent the chance of rainfall exceeding flash flood guidance within 25 miles of a point. Check local warnings for immediate flood hazards."
      : "Winter Storm Severity Index levels estimate potential societal impacts from snow, ice, and blowing snow. Check local winter warnings for specific advisories.";

  return (
    <section className={styles.briefing} aria-labelledby="outlook-briefing-title">
      <div className={styles.topBar}>
        <div className={styles.kinds} role="group" aria-label="Outlook category">
          {KINDS.map(({ key, label, short, icon: Icon }) => (
            <button key={key} type="button" aria-label={label} aria-pressed={kind === key} onClick={() => { setKind(key); }}>
              <Icon className="icon" aria-hidden="true" />
              {short === undefined ? label : <><span className={styles.full}>{label}</span><span className={styles.short}>{short}</span></>}
            </button>
          ))}
        </div>
        <div className={styles.currentTime}>
          <time dateTime={nowIso} title="Current time">
            <span className={styles.full}>{utc.format(now)}</span><span className={styles.short}>{nowIso.slice(11, 16)}</span> UTC
          </time>
          <IconAction
            icon={ArrowsClockwiseIcon}
            size="sm"
            label={refreshLabel}
            loading={query.isFetching}
            disabled={query.isFetching}
            onClick={() => { setNow(Date.now()); void query.refetch(); }}
          />
        </div>
      </div>

      <div className={styles.controls}>
        <div className={styles.choices} role="group"
          aria-label={kind === "convective" ? "SPC outlook day" : kind === "ero" ? "WPC outlook day" : "WPC winter outlook day"}>
          {OUTLOOK_DAYS.map((option) => (
            <button key={option} type="button" aria-pressed={day === option}
              onClick={() => {
                setDay(option);
                if (!SPC_PRODUCTS_BY_DAY[option].includes(spcProduct)) setSpcProduct("cat");
              }}>
              Day {option}
            </button>
          ))}
        </div>
        {kind === "convective" ? (
          <div key="convective" className={styles.choices} role="group" aria-label="SPC outlook product" data-motion="fade">
            {SPC_PRODUCTS_BY_DAY[day].map((key) => (
              <button key={key} type="button" aria-pressed={spcProduct === key} onClick={() => { setSpcProduct(key); }}>
                {SPC_PRODUCTS[key]}
              </button>
            ))}
          </div>
        ) : kind === "winter" ? (
          <div key="winter" className={styles.choices} role="group" aria-label="WPC winter outlook product" data-motion="fade">
            {WPC_WINTER_PRODUCTS.map((key) => (
              <button key={key} type="button" aria-pressed={winterProduct === key} onClick={() => { setWinterProduct(key); }}
                aria-label={WPC_WINTER_PRODUCT_LABELS[key].label} title={WPC_WINTER_PRODUCT_LABELS[key].label}>
                {WPC_WINTER_PRODUCT_LABELS[key].short}
              </button>
            ))}
          </div>
        ) : null}
      </div>

      <div className={styles.summary} aria-live="polite" aria-busy={query.isPending}>
        <div key={`${kind}:${String(day)}:${kind === "convective" ? spcProduct : kind === "winter" ? winterProduct : "ero"}:${String(available)}`}
          className={styles.risk} data-motion="fade" data-available={available}
          data-feedback={available ? undefined : query.isPending ? "loading" : query.isError ? "danger" : "info"}>
          <header className={styles.heading}>
            <h2 id="outlook-briefing-title">{title}</h2>
            {available ? <span className={styles.status} data-current={current}>{current ? "Current" : "Upcoming"}</span> : null}
            {legend.length === 0 ? null : (
              <ul className={styles.legend} aria-label="Outlined areas">
                {legend.map((area) => (
                  <li key={area.label} title={area.description}>
                    <i className={styles.swatch} style={{ "--risk-color": area.fill ?? area.stroke } as CSSProperties} aria-hidden="true" />
                    {area.label}
                  </li>
                ))}
              </ul>
            )}
          </header>
          <h3 aria-description={highest === undefined ? undefined : "Highest outlined area"}>{headline}</h3>
          {available ? (
            <dl className={styles.affected}>
              <dt>{legend.length > 1 ? "States in the Highest Category" : "Affected Areas"}</dt>
              <dd>{affectedAreas}</dd>
            </dl>
          ) : (
            <p className={styles.unavailable}>
              {query.isPending
                ? `Fetching the latest ${agencyShort.replace("NOAA / NWS ", "")} ${dayLabel} outlook.`
                : query.isError
                  ? `${kind === "convective" ? "SPC" : "WPC"} could not be reached. Refresh to try again.`
                  : `${kind === "convective" ? "SPC" : "WPC"} returned no active or upcoming outlook for ${dayLabel}.`}
            </p>
          )}
        </div>
        {available ? (
          <dl className={styles.times}>
            <div><dt>Issued</dt><dd>{outlook.issued === null ? "Not supplied" : <time dateTime={outlook.issued}>{utc.format(Date.parse(outlook.issued))} UTC</time>}</dd></div>
            <div><dt>Valid From</dt><dd><time dateTime={validFrom}>{utc.format(start)} UTC</time></dd></div>
            <div><dt>Valid Until</dt><dd><time dateTime={validTo}>{utc.format(end)} UTC</time></dd></div>
          </dl>
        ) : null}
        <OutlookDiscussionSummary discussion={available ? outlook.discussion : undefined} />
        {query.isError && available ? <p className={styles.notice} role="status" data-feedback="warning">Refresh failed. Showing the last valid outlook.</p> : null}
        <p className={styles.note}>{note}</p>
      </div>

      <footer className={styles.footer}>
        <span>{agency}</span>
        <a href={sourceUrl} target="_blank" rel="noopener noreferrer" aria-description={agency}>{agencyShort} <ArrowSquareOutIcon className="icon-sm" aria-hidden="true" /></a>
      </footer>
    </section>
  );
}
