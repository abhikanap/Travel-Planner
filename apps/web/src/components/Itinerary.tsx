import { useId } from 'react';
import type { Variant } from '../api/types';
import { VARIANT_LABEL_TEXT, clockOf, formatCivil } from '../lib/format';
import { ImageWithFallback } from './ImageWithFallback';
import { PLACE_MEDIA } from '../lib/media';

const KIND_TEXT = { visit: 'Visit', meal: 'Meal', travel: 'Travel', buffer: 'Buffer', rest: 'Rest' } as const;

export function Itinerary({ variants, focusedId, onFocus }: { variants: Variant[]; focusedId: string | null; onFocus: (id: string) => void }) {
  const uid = useId();
  const v = variants.find((x) => x.variant_id === focusedId) ?? variants[0];
  if (!v) return <p className="empty">No itinerary yet.</p>;
  return (
    <div>
      <div className="field inline">
        <label htmlFor={`${uid}-plan`}>Plan</label>
        <select id={`${uid}-plan`} value={v.variant_id} onChange={(e) => onFocus(e.target.value)}>
          {variants.map((x) => <option key={x.variant_id} value={x.variant_id}>{VARIANT_LABEL_TEXT[x.label]}</option>)}
        </select>
      </div>
      {v.days.map((d, di) => {
        const zone = d.rows[0]?.timezone ?? 'America/New_York';
        return (
          <section key={d.date} className="day" aria-labelledby={`${uid}-day-${di}`} style={{ ['--i' as string]: di }}>
            <h3 id={`${uid}-day-${di}`}>Day {di + 1} · {formatCivil(d.date)} · {d.borough}</h3>
            <p className="hint">Times are local to New York ({zone}).</p>
            <table className="data itinerary">
              <caption className="sr-only">Day {di + 1} itinerary, {formatCivil(d.date)}, times in {zone}</caption>
              <thead><tr><th scope="col">Local time</th><th scope="col">Planned item</th><th scope="col">Duration</th></tr></thead>
              <tbody>
                {d.rows.map((r, ri) => (
                  <tr key={ri} className={`row-${r.kind}`}>
                    <td data-label="Local time" className="mono">{clockOf(r.start_local)}–{clockOf(r.end_local)}</td>
                    <td data-label="Planned item">
                      <div className="item">
                        {r.ref_id && PLACE_MEDIA[r.ref_id] && (r.kind === 'visit' || r.kind === 'meal') && (
                          <ImageWithFallback src={PLACE_MEDIA[r.ref_id].url} alt={PLACE_MEDIA[r.ref_id].alt} title={r.title} credit={PLACE_MEDIA[r.ref_id].credit} />
                        )}
                        <div>
                          <span className={`kind kind-${r.kind}`}>{KIND_TEXT[r.kind]}</span> {r.title}
                          {r.maps_url && (
                            <a className="maps" href={r.maps_url} target="_blank" rel="noopener noreferrer"
                              aria-label={`Open ${r.title} in Maps (opens in a new tab)`}>Open in Maps</a>
                          )}
                        </div>
                      </div>
                    </td>
                    <td data-label="Duration">{r.duration_min} min</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        );
      })}
    </div>
  );
}
