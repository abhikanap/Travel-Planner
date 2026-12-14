# Product

The acceptance example is a two-day family visit to NYC. The party wants a museum, a vegetarian lunch and an unhurried afternoon. They compare a lower-cost stay with a more flexible hotel rate and ask, "What would it cost to cancel on Friday?" To answer, the planner needs dates, a whole-party price breakdown and the clause attached to that particular rate.

## Traveler journey

```mermaid
flowchart LR
    A[Enter trip and party] --> B{Brief valid?}
    B -->|No: field errors, entries kept| A
    B -->|Yes| C[Watch the run live]
    C --> D{Feasible plans?}
    D -->|Yes| E[Compare up to four plans]
    D -->|None: reasons per label| F[Edit cap or conditions, new run]
    F --> C
    E --> G[Offers, itinerary, cancellation Q&A]
    G --> H[Select, save, reload]
```

## Requirements and what is built

Status: **Built** means it is implemented and verified on the real stack. **Partly** means some of it is built and the rest is described. **Proposed** means it is designed but not implemented.

| ID | Behaviour | Status | Observable acceptance |
| --- | --- | --- | --- |
| TP-01 | Destination, origin or local-only, fixed dates or a flexible window, age bands, rooms, cash cap | Built | NYC local clock controls the inclusive horizon (2027-06-30 for the fixture clock). A two-day stay has one hotel night. Invalid input gets field-level errors and entries are kept |
| TP-02 | Each condition is **Required** or **Preferred**: step-free access, pets, vegetarian lunch or dinner, refundable stay, slow pace, interests | Built | An unknown required fact moves the item to **Excluded** with a one-line reason ("Step-free entry unverified"). A missed preference appears under **Trade-offs**. A blank origin prompts for an origin or **Local-only trip**. Every quote covers the whole party |
| TP-03 | Offer table: type, whole-party total, price label, local expiry and zone, supplier link | Built | Sorted by total ascending, then last checked descending, then offer ID. Labels are **Quote**, **Estimate** and **Refundable hold**. The USD 100 hold has its own row outside the cash total. Every row opens its supplier link |
| TP-04 | Day tables headed **Local time**, **Planned item**, **Duration** | Built, with known gaps | A labelled buffer between stops, distinct from the travel leg. Rest has its own row. Day one starts after arrival plus transfer, and the last activity ends before departure minus transfer and the 120-min airport buffer. Visits fit opening, timed-entry and last-entry windows. Ferry crossings, step-free legs and paths of up to 3 legs are modelled. **Gaps:** evening shows after 20:00 and dated tickets (see [evaluation](evaluation.md#xfail-policy)) |
| TP-05 | Up to **four** plans: **Value**, **Balanced**, **Flexible/Comfort**, **Interest-led**. Select, save, reload | Built | Every pair differs in an offer or a scheduled stop. Shows "N of 4" and one reason per missing label. Over-cap plans cannot be selected. A binding cap invites editing and a new run |
| TP-06 | Ask about one fare or rate, for example "What would it cost to cancel on Friday?" | Built (deterministic resolver) | Quotes the clause, names its section and gives the local deadline. USD 0 at 17:59 and USD 320 at 18:00 on 15 January. The USD 260 rate returns **Unknown**. Conflicting terms also show **Unknown**, with a different reason. An ambiguous rate asks which one applies |
| TP-07 | Browse restaurants, museums, shows, outdoor activities, theme parks and occasions | Partly | Catalog records carry fit, setting, duration, reservation, cost basis, source and **Review-based**. Step-free exclusion is built. A browsing screen is **Proposed** |
| TP-08 | Forecasts with last-checked time, **Seasonal** guidance beyond range, alerts and official contacts | Proposed | Fixture files exist (`forecast.json`, `notices.json`, `contacts.json`), but they are not yet served or shown |
| TP-09 | Keyboard-only journey, text itinerary with **Open in Maps**, image fallback | Built | Verified by keyboard at 1280 and 390 px. Each stop row links to a Google Maps search, and a broken image shows its title and alt text |
| TP-10 | Points program and hypothetical balance | Proposed | Not in the brief or the fixtures |
| TP-11 | Rome and Barcelona destination packs | Proposed | Phase 2 |
| TP-12 | Reviewed, printable itinerary export | Proposed | `GET /trips/{id}/export` returns 501 |
| TP-13 | **How this plan is being made**, live and after completion | Built | Real stage transitions, counts, validation outcomes, retries, elapsed time and terminal state. Reconnect resumes the run. See [execution lifecycle](lifecycle.md) |

## Screens

| Screen | Component (`apps/web/src/components`) | What it shows | Exceptional state |
| --- | --- | --- | --- |
| Trip brief | `TripBriefForm.tsx` | Origin or local-only, dates, party, budget, Required/Preferred conditions, interests | Inline field errors with an error summary, and entries kept |
| Planning status | `Inspector.tsx` | Live stage list with counts, tools and elapsed time | "Reconnecting · last event …", then resume. Failed and canceled are distinct terminal states |
| Compare | `Compare.tsx` | Four cards: total, holds, travel minutes, stops, trade-offs, exclusions | A reason card for each missing label. "Deterministic fallback used" when the model was not used |
| Offers | `OfferTable.tsx` | Sorted cost lines with labels, expiry and supplier links | Hold marked "not in cash total" |
| Itinerary | `Itinerary.tsx` | Day tables with maps links and photos | Image fallback |
| Policy Q&A | `PolicyQA.tsx` | Question, scenario time, quoted clause, section, deadline, penalty | **Unknown** with its reason |
| Saved plan | `SavedPlan.tsx` | Selected plan and revision after reload | Expired offers listed without repricing |

![Policy answer at 18:00: the refundable room costs USD 320 to cancel](../evidence/W05a/screenshots/1280-09-policy-1800.png)

## Worked acceptance case

The fixture clock is frozen at 13 December 2026, 15:00 in New York. The offers are fictional, in USD, for 16–17 January 2027. Two adults and one child aged 6–12 travel with a USD 1,200 cap. Round-trip air costs 450 for the party, lodging 260 for one night including fees, food 150, transfers 60 and admissions 75.

| Label | What determines it | Change from Value | Cash total |
| --- | --- | --- | ---: |
| Value | Lowest cash total | Baseline room, subway transfers and museum ticket | 995 |
| Balanced | Lowest cash + USD 1 per transfer minute | Car transfers 90 instead of 60 (40 min instead of 90) | 1,025 |
| Flexible/Comfort | Refundable room with supported terms, then lowest cash | Refundable room 320 instead of 260, plus a USD 100 refundable hold outside cash | 1,055 |
| Interest-led | Highest interest score, then lowest cash | Museum programme 195 instead of the 75 ticket | 1,115 |

With a USD 1,000 cap, only Value is shown, and Balanced, Flexible/Comfort and Interest-led each get an over-cap reason quoting their own plan's total. Raise the cap to USD 1,200 and rerun, and all four can be saved. Distinctness is checked on selected offer IDs and scheduled stop IDs.

If a USD 20 mandatory resort fee is later found on the refundable rate (offer version 2), a new run totals 1,075 for that plan. A saved selection keeps its original amounts.

The hotel policy, section "Cancellation · refundable room", says: "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge is retained." For the 320 room the answer is USD 0 at 17:59 and USD 320 at 18:00. The 260 rate has no terms on file and returns **Unknown**. A museum annex with unknown step-free access is excluded when step-free access is required.

### Day one of the Value plan

| Local time (New York) | Planned item | Duration |
| --- | --- | --- |
| 09:30–10:30 | Museum visit in its timed-entry window | 60 min |
| 10:30–10:45 | Buffer · walk to station and allow for delay | 15 min |
| 10:45–11:05 | Travel · train to the lunch neighbourhood | 20 min |
| 11:05–11:50 | Vegetarian lunch | 45 min |
| 11:50–12:20 | Unscheduled rest | 30 min |

This excerpt is asserted by the eval case `dev-family-weekend` against the running stack.

## Phase 2 boundary (Proposed)

Phase 2 starts with one Italian city (Rome proposed) and Barcelona. The traveler reviews every field before downloading a local PDF that includes a checklist link for the destination and consular jurisdiction, with a review date. Each missing confirmation is labelled. The planner does not collect passport scans. The European Commission directs applicants to the relevant consulate for the details of their case. [European Commission application guidance](https://home-affairs.ec.europa.eu/policies/schengen/schengen-visas/applying-schengen-visa_en)
