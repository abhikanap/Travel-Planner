# W02a · NYC fixtures and registry: evidence

| File | What it proves |
| --- | --- |
| `manifest-write.log` | `python3 tools/manifest.py --write` filled source `content_sha256`, wrote `manifest.json` (15 files plus the digest) and refreshed the release's fixture digest and entry hashes |
| `manifest-check.log` | `python3 tools/manifest.py --check` exits 0. Hashes and digest match. IDs are unique. Every `source_id`, `offer_id`, `place_id`, `parent_offer_id`, `route_ids`, `from_place`/`to_place`, `feed_id` and scenario reference resolves. Worked-case IDs and amounts match 000 §3. An independent label engine gives **99500 / 102500 / 105500 / 111500**. At cap 100000 only Value remains and the other three are `over_cap`. The resort-fee revision gives Flexible/Comfort **107500**. Each scenario's expected value total is recomputed |
| `negative-check.log` | Three corrupted copies in a scratch directory, passed with `--dir`, each fail with exit 1. **A**: worked amount edited without a manifest refresh (hash, digest, stale source hash, worked-case drift and label drift caught). **B**: dangling place, parent and route endpoint, an unknown source and a duplicate ID, with the manifest refreshed so only integrity checks can catch them. **C**: resort fee removed from the revision (revision total drift caught) |

Fixture digest at commit: `ad29b0ab0ca7d661b2a767c29e4bd196c6db2501f96b26aaf302dddb769d9215`.

## Coverage: borough × category (POI places)

| Borough | museum | restaurant | show | outdoor | theme_park | occasion |
| --- | --- | --- | --- | --- | --- | --- |
| Manhattan | pl-museum-main, pl-museum-annex (step_free null), pl-mn-gallery-late | pl-lunch-veg (vegetarian) | pl-mn-show (19:00 curtain) | pl-rest-plaza (rest) | | |
| Brooklyn | | pl-bk-veg-cafe, pl-bk-hearth (dietary null, review-based) | | pl-bk-park | pl-bk-wonder-park | pl-bk-lantern |
| Queens | pl-qn-science | pl-qn-food-hall | | pl-qn-rink (step_free false) | | |
| Bronx | | pl-bx-arthur-lunch | | pl-bx-wildlife | | pl-bx-orchid-show |
| Staten Island | pl-si-museum (weather alternative) | | | pl-si-greenbelt | | |

Infrastructure places (`kind` ≠ `poi`, `category: null`): `pl-airport-jfk`, `pl-airport-lga`, `pl-hotel-midtown`, `pl-qn-inn`, `pl-mn-ferry-terminal`, `pl-si-ferry-terminal`.

## Counterexamples encoded in data (`fixtures/nyc/v1/scenarios/*.json`)

| Borough | Feasible case | Counterexample case → expected blocking reason | Data that causes it |
| --- | --- | --- | --- |
| Manhattan | `dev-family-weekend` (dev split): 4 labels, day excerpt, policy 0 at 17:59 and 32000 at 18:00, std rate unknown | `gold-mn-last-entry` → `last_entry_conflict` | `off-mn-air-late` lands 14:45, `rt-lga-gallery-car` 25 min, `pl-mn-gallery-late` last entry 15:00 and closed the next day |
| Brooklyn | `gold-bk-veg-lunch` value 15500 | `gold-bk-veg-dinner` → `required_evidence_missing` | `pl-bk-hearth.dietary: null` (only a review snippet); the vegetarian café is lunch-only and closes at 16:00 |
| Queens | `gold-qn-bags` value 90000 (main fare, family room) | `gold-qn-bags-cap` (cap 89000) → `over_cap`; `gold-qn-saver-conflict` → policy `conflict` | `off-qn-air-saver` 38000 plus `off-qn-bagfee-out`/`-ret` mandatory fees 2 × 5250 = 48500 > 45000; `off-qn-hotel-small` max_occupancy 2; clauses `cl-air-saver-*` share `conflict_group` |
| Bronx | `gold-bx-family` value 22800 (includes the 600 reservation fee) | `gold-bx-step-free` → `accessible_leg_unavailable` | `rt-hotel-bx-wildlife-accessible.available: false`; the subway leg has `step_free: false` |
| Staten Island | `gold-si-museum` value 13600 | `gold-si-ferry-buffer` → `departure_buffer_missed` | Walk ends 16:20, then the 35-min bus arrives 16:55. The last `rt-si-ferry-return` departs 17:00 with `boarding_buffer_min: 10` |

Weather and notices: the forecast is daily for 2026-12-13..20 only, with seasonal baselines for months 1–6, so January trips are labelled **Seasonal**. Notices include one `active` (`ntc-winter-weather-advisory`), one `expired` (`ntc-subway-weekend-work`) and the feed `feed-harbor-ferry` with status `never_succeeded` ("No successful check yet"). Contacts use 911 and 311, which are real; all other numbers are fictional 555-01xx numbers.
