#!/usr/bin/env python3
"""Generate the synthetic NYC seed catalog `fixtures/nyc/v1/` (stdlib only).

Every supplier, venue, price and schedule here is fictional and project-authored.
The worked-case ids and amounts are fixed by `specs/000-interfaces.md` section 3.

Usage:
    python3 fixtures/nyc/generate_v1.py          # rewrite v1/*.json (not manifest.json)
    python3 tools/manifest.py --write            # then refresh hashes + digest

Hand edits to v1/*.json are overwritten by this script; edit here instead.
"""
from __future__ import annotations

import json
from pathlib import Path

OUT = Path(__file__).resolve().parent / "v1"
CLOCK = "2026-12-13T15:00:00-05:00"
ZONE = "America/New_York"
SUP = "https://suppliers.example"
CHECKED = "2026-12-13T19:45:00Z"      # 14:45 New York, before the fixture clock
EXPIRES = "2026-12-20T04:59:00Z"      # 2026-12-19 23:59 New York
EST_REVIEW = "2026-12-16T22:59:00Z"   # estimate review-by time
WORKED = {"start": "2027-01-16", "end": "2027-01-17"}
PARTY = {"adults": 2, "children": 1, "rooms": 1}


# --------------------------------------------------------------------- sources
def src(id_, path, publisher, effective_from="2026-12-01", effective_to="2027-06-30", locator="whole record"):
    return {
        "id": id_,
        "uri": f"{SUP}/{path}",
        "publisher": publisher,
        "captured_at": "2026-12-13T19:40:00Z",
        "effective_from": effective_from,
        "effective_to": effective_to,
        "rights": "project-authored",
        "content_sha256": None,  # filled by tools/manifest.py --write
        "locator": locator,
    }


SOURCES = [
    src("src-flight-fixture", "skylark-air/fares/nyc-2027", "Skylark Air (fictional)"),
    src("src-hotel-fixture", "harbor-lantern-hotel/rates/2027-01", "Harbor Lantern Hotel (fictional)"),
    src("src-terms-hotel-flex-v1", "harbor-lantern-hotel/terms/flex/v1", "Harbor Lantern Hotel (fictional)",
        effective_to="2026-12-31", locator="section: Cancellation · refundable room"),
    src("src-terms-hotel-flex-v2", "harbor-lantern-hotel/terms/flex/v2", "Harbor Lantern Hotel (fictional)",
        effective_from="2027-01-01", locator="section: Cancellation · refundable room; Resort fee"),
    src("src-terms-air-saver", "skylark-air/terms/saver-fare/v3", "Skylark Air (fictional)",
        locator="sections 4.1 and 7.2"),
    src("src-venue-fixture", "venues/nyc-catalog/v1", "Synthetic NYC venue catalog (project-authored)"),
    src("src-dining-fixture", "dining/nyc-menus/v1", "Synthetic NYC dining listings (project-authored)"),
    src("src-reviews-fixture", "reviews/nyc/v1", "Synthetic review snippets (project-authored)",
        locator="review snippet; opinion only"),
    src("src-transfer-fixture", "metro-shuttle/quotes/v1", "Metro Shuttle Co. (fictional)"),
    src("src-meals-fixture", "planner/meal-estimates/v1", "Project meal estimate table (synthetic)"),
    src("src-routes-fixture", "transit/nyc-legs/v1", "Synthetic NYC transit legs (project-authored)"),
    src("src-ferry-fixture", "harbor-ferry/schedules/2027-spring", "Harbor Ferry schedule (fictional)",
        effective_from="2027-03-01"),
    src("src-notices-fixture", "alerts/nyc/v1", "Synthetic NYC notice feed (project-authored)"),
    src("src-forecast-fixture", "weather/nyc/short-range/2026-12-13", "Synthetic short-range forecast (project-authored)",
        effective_from="2026-12-13", effective_to="2026-12-20"),
    src("src-seasonal-fixture", "weather/nyc/seasonal-baseline/v1", "Synthetic seasonal baseline (project-authored)",
        locator="monthly normals table; synthetic reference period"),
    src("src-terms-hotel-flex-spring", "harbor-lantern-hotel/terms/flex/spring-2027", "Harbor Lantern Hotel (fictional)",
        effective_from="2027-01-01", locator="section: Cancellation · refundable room (two nights)"),
    src("src-contacts-fixture", "contacts/nyc/v1", "Synthetic NYC contact directory (project-authored)",
        locator="directory row"),
]


# ---------------------------------------------------------------------- offers
def offer(id_, kind, title, total, label, *, src_id, dates=WORKED, party=PARTY, attributes=None,
          parent=None, included=True, terms=None, version=1, provider=None, expires=None, url=None):
    return {
        "id": id_,
        "version": version,
        "provider": provider or {
            "transport": "flight-fixture", "lodging": "hotel-fixture", "admissions": "venue-fixture",
            "hold": "hotel-fixture",
        }.get(kind, "venue-fixture" if kind != "transfers" else "transfer-fixture"),
        "kind": kind,
        "title": title,
        "party_total_minor": total,
        "currency": "USD",
        "price_label": label,
        "checked_at": CHECKED,
        "expires_at": expires or (EST_REVIEW if label == "estimate" else EXPIRES),
        "local_zone": ZONE,
        "supplier_url": url or f"{SUP}/offers/{id_}",
        "included_in_cash": included,
        "parent_offer_id": parent,
        "terms_version_id": terms,
        "dates": dict(dates),
        "party": dict(party),
        "attributes": attributes or {},
        "source_id": src_id,
    }


OFFERS = [
    # ---- worked case (000 section 3) -----------------------------------------
    offer("off-air-bos-jfk", "transport", "Skylark Air BOS-JFK round trip, 3 travelers", 45000, "quote",
          src_id="src-flight-fixture",
          attributes={"origin": "BOS", "airport": "JFK", "depart_local": "2027-01-16T06:00",
                      "arrive_local": "2027-01-16T07:30", "return_depart_local": "2027-01-17T18:00",
                      "return_arrive_local": "2027-01-17T19:20", "bags_included": 3, "refundable": None}),
    offer("off-hotel-std", "lodging", "Harbor Lantern Hotel, standard rate, 1 night incl. fees", 26000, "quote",
          src_id="src-hotel-fixture",
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 1}),
    offer("off-hotel-flex", "lodging", "Harbor Lantern Hotel, flexible rate, 1 night incl. fees", 32000, "quote",
          src_id="src-hotel-fixture", terms="src-terms-hotel-flex-v1",
          attributes={"refundable": True, "comfort": 4, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "flexible", "nights": 1}),
    offer("off-hold-flex", "hold", "Refundable hold for the flexible rate", 10000, "refundable_hold",
          src_id="src-hotel-fixture", parent="off-hotel-flex", included=False,
          attributes={"refundable": True}),
    offer("off-meals-family", "meals", "Family meals estimate, 2 days", 15000, "estimate",
          src_id="src-meals-fixture", provider="meals-estimate",
          attributes={"basis": "2 adults x 2 days x 30.00 + 1 child x 2 days x 15.00"}),
    offer("off-transfer-subway", "transfers", "Airport transfers by subway and AirTrain, round trip", 6000, "estimate",
          src_id="src-transfer-fixture", attributes={"transfer_minutes": 90, "mode": "subway",
                                                     "route_ids": ["rt-jfk-hotel-subway", "rt-hotel-jfk-subway"]}),
    offer("off-transfer-car", "transfers", "Metro Shuttle private car, round trip", 9000, "quote",
          src_id="src-transfer-fixture", attributes={"transfer_minutes": 40, "mode": "car",
                                                     "route_ids": ["rt-jfk-hotel-car", "rt-hotel-jfk-car"]}),
    offer("off-adm-museum", "admissions", "Meridian Museum timed entry 09:30, 3 tickets", 7500, "quote",
          src_id="src-venue-fixture",
          attributes={"place_id": "pl-museum-main", "interest_tags": ["museum"], "interest_score": 1,
                      "session_local": "2027-01-16T09:30"}),
    offer("off-adm-museum-program", "admissions", "Meridian Museum family discovery program 09:30, 3 places", 19500,
          "quote", src_id="src-venue-fixture",
          attributes={"place_id": "pl-museum-main", "interest_tags": ["museum", "family_program"],
                      "interest_score": 2, "session_local": "2027-01-16T09:30"}),
]

# ---- Manhattan counterexample: last entry before arrival (2027-02-20..21) ----
MN = {"start": "2027-02-20", "end": "2027-02-21"}
OFFERS += [
    offer("off-mn-air-late", "transport", "Skylark Air BOS-LGA afternoon round trip, 3 travelers", 47000, "quote",
          src_id="src-flight-fixture", dates=MN,
          attributes={"origin": "BOS", "airport": "LGA", "depart_local": "2027-02-20T13:30",
                      "arrive_local": "2027-02-20T14:45", "return_depart_local": "2027-02-21T17:00",
                      "return_arrive_local": "2027-02-21T18:15", "bags_included": 3}),
    offer("off-mn-hotel", "lodging", "Harbor Lantern Hotel, standard rate, 1 night incl. fees", 28000, "quote",
          src_id="src-hotel-fixture", dates=MN,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 1}),
    offer("off-mn-meals", "meals", "Family meals estimate, 2 days", 15000, "estimate",
          src_id="src-meals-fixture", dates=MN, provider="meals-estimate"),
    offer("off-mn-transfer-car", "transfers", "Metro Shuttle private car LGA, round trip", 9000, "quote",
          src_id="src-transfer-fixture", dates=MN,
          attributes={"transfer_minutes": 50, "mode": "car", "route_ids": ["rt-lga-gallery-car", "rt-hotel-lga-car"]}),
    offer("off-mn-adm-gallery", "admissions", "Lumen Gallery winter exhibition, 3 tickets", 6000, "quote",
          src_id="src-venue-fixture", dates=MN,
          attributes={"place_id": "pl-mn-gallery-late", "interest_tags": ["museum", "art"], "interest_score": 1}),
]

# ---- Queens: low headline fare + bag fees, occupancy, conflicting terms (2027-02-13..14)
QN = {"start": "2027-02-13", "end": "2027-02-14"}
OFFERS += [
    offer("off-qn-air-saver", "transport", "Skylark Air Saver BOS-LGA round trip, 3 travelers, bags extra", 38000,
          "quote", src_id="src-flight-fixture", dates=QN, terms="src-terms-air-saver",
          attributes={"origin": "BOS", "airport": "LGA", "depart_local": "2027-02-13T07:00",
                      "arrive_local": "2027-02-13T08:15", "return_depart_local": "2027-02-14T17:30",
                      "return_arrive_local": "2027-02-14T18:45", "bags_included": 0, "fare_class": "saver"}),
    offer("off-qn-bagfee-out", "mandatory_fee", "Saver fare checked bags outbound, 3 x 17.50", 5250, "quote",
          src_id="src-flight-fixture", dates=QN, parent="off-qn-air-saver",
          attributes={"basis": "3 travelers x 1 bag x 17.50", "leg": "outbound"}),
    offer("off-qn-bagfee-ret", "mandatory_fee", "Saver fare checked bags return, 3 x 17.50", 5250, "quote",
          src_id="src-flight-fixture", dates=QN, parent="off-qn-air-saver",
          attributes={"basis": "3 travelers x 1 bag x 17.50", "leg": "return"}),
    offer("off-qn-air-std", "transport", "Skylark Air Main BOS-JFK round trip, 3 travelers, bags included", 45000,
          "quote", src_id="src-flight-fixture", dates=QN,
          attributes={"origin": "BOS", "airport": "JFK", "depart_local": "2027-02-13T07:30",
                      "arrive_local": "2027-02-13T09:00", "return_depart_local": "2027-02-14T17:00",
                      "return_arrive_local": "2027-02-14T18:20", "bags_included": 3, "fare_class": "main"}),
    offer("off-qn-hotel-small", "lodging", "Flushing Garden Inn, double room (max 2 guests)", 18000, "quote",
          src_id="src-hotel-fixture", dates=QN,
          attributes={"refundable": None, "comfort": 2, "place_id": "pl-qn-inn", "max_occupancy": 2, "nights": 1}),
    offer("off-qn-hotel", "lodging", "Flushing Garden Inn, family room (max 4 guests)", 21000, "quote",
          src_id="src-hotel-fixture", dates=QN,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-qn-inn", "max_occupancy": 4, "nights": 1}),
    offer("off-qn-meals", "meals", "Family meals estimate, 2 days", 13000, "estimate",
          src_id="src-meals-fixture", dates=QN, provider="meals-estimate"),
    offer("off-qn-transfer-subway", "transfers", "Airport transfers by subway and bus, round trip", 5000, "estimate",
          src_id="src-transfer-fixture", dates=QN, attributes={"transfer_minutes": 80, "mode": "subway"}),
    offer("off-qn-adm-science", "admissions", "Queens Hall of Wonders, 3 tickets", 6000, "quote",
          src_id="src-venue-fixture", dates=QN,
          attributes={"place_id": "pl-qn-science", "interest_tags": ["museum", "science"], "interest_score": 1}),
]

# ---- Brooklyn: local single day (2027-03-13)
BK = {"start": "2027-03-13", "end": "2027-03-13"}
NOROOM = {"adults": 2, "children": 1, "rooms": 0}
OFFERS += [
    offer("off-bk-meals", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=BK, party=NOROOM, provider="meals-estimate"),
    offer("off-bk-transfer-subway", "transfers", "Subway fares Manhattan-Brooklyn, round trip", 2000, "estimate",
          src_id="src-transfer-fixture", dates=BK, party=NOROOM, attributes={"transfer_minutes": 70, "mode": "subway"}),
    offer("off-bk-adm-lantern", "admissions", "Riverside Lantern Walk evening entry, 3 tickets", 4500, "quote",
          src_id="src-venue-fixture", dates=BK, party=NOROOM,
          attributes={"place_id": "pl-bk-lantern", "interest_tags": ["occasion", "outdoor"], "interest_score": 1}),
]

# ---- Bronx: local single day (2027-04-10)
BX = {"start": "2027-04-10", "end": "2027-04-10"}
OFFERS += [
    offer("off-bx-meals", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=BX, party=NOROOM, provider="meals-estimate"),
    offer("off-bx-transfer-subway", "transfers", "Subway fares Manhattan-Bronx, round trip", 1800, "estimate",
          src_id="src-transfer-fixture", dates=BX, party=NOROOM, attributes={"transfer_minutes": 90, "mode": "subway"}),
    offer("off-bx-adm-wildlife", "admissions", "Northwood Wildlife Park timed entry 10:00, 3 tickets", 11400, "quote",
          src_id="src-venue-fixture", dates=BX, party=NOROOM,
          attributes={"place_id": "pl-bx-wildlife", "interest_tags": ["outdoor", "animals"], "interest_score": 1,
                      "session_local": "2027-04-10T10:00"}),
    offer("off-bx-fee-reservation", "mandatory_fee", "Northwood Wildlife Park reservation fee", 600, "quote",
          src_id="src-venue-fixture", dates=BX, party=NOROOM, parent="off-bx-adm-wildlife",
          attributes={"basis": "per booking"}),
]

# ---- Staten Island: ferry day trips (2027-05-15 counterexample, 2027-05-16 feasible)
SI_A = {"start": "2027-05-15", "end": "2027-05-15"}
SI_B = {"start": "2027-05-16", "end": "2027-05-16"}
OFFERS += [
    offer("off-si-meals-a", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=SI_A, party=NOROOM, provider="meals-estimate"),
    offer("off-si-transfer-a", "transfers", "Subway, ferry and bus, round trip", 1500, "estimate",
          src_id="src-transfer-fixture", dates=SI_A, party=NOROOM, attributes={"transfer_minutes": 120, "mode": "ferry"}),
    offer("off-si-adm-greenbelt", "admissions", "Greenbelt guided ranger walk 14:00-16:20, 3 places", 3000, "quote",
          src_id="src-venue-fixture", dates=SI_A, party=NOROOM,
          attributes={"place_id": "pl-si-greenbelt", "interest_tags": ["outdoor"], "interest_score": 1,
                      "session_local": "2027-05-15T14:00"}),
    offer("off-si-meals-b", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=SI_B, party=NOROOM, provider="meals-estimate"),
    offer("off-si-transfer-b", "transfers", "Subway and ferry, round trip", 1000, "estimate",
          src_id="src-transfer-fixture", dates=SI_B, party=NOROOM, attributes={"transfer_minutes": 90, "mode": "ferry"}),
    offer("off-si-adm-museum", "admissions", "Snug Cove Maritime Museum, 3 tickets", 3600, "quote",
          src_id="src-venue-fixture", dates=SI_B, party=NOROOM,
          attributes={"place_id": "pl-si-museum", "interest_tags": ["museum"], "interest_score": 1}),
]


# =========================================================================== W04d breadth
# Fifteen more gold-candidate trips (three per borough). Every block uses its own dates (or its own
# party) so it never joins the worked-case search or an earlier scenario's search.

# ---- Manhattan: Broadway curtain, timed show entry (2027-04-17..18)
MN_TH = {"start": "2027-04-17", "end": "2027-04-18"}
OFFERS += [
    offer("off-mnth-air", "transport", "Skylark Air BOS-LGA round trip, 3 travelers", 46000, "quote",
          src_id="src-flight-fixture", dates=MN_TH,
          attributes={"origin": "BOS", "airport": "LGA", "depart_local": "2027-04-17T08:00",
                      "arrive_local": "2027-04-17T09:15", "return_depart_local": "2027-04-18T16:00",
                      "return_arrive_local": "2027-04-18T17:15", "bags_included": 3}),
    offer("off-mnth-hotel", "lodging", "Harbor Lantern Hotel, standard rate, 1 night incl. fees", 27000, "quote",
          src_id="src-hotel-fixture", dates=MN_TH,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 1}),
    offer("off-mnth-meals", "meals", "Family meals estimate, 2 days", 15000, "estimate",
          src_id="src-meals-fixture", dates=MN_TH, provider="meals-estimate",
          attributes={"basis": "2 adults x 2 days x 30.00 + 1 child x 2 days x 15.00"}),
    offer("off-mnth-transfer-subway", "transfers", "LaGuardia bus and subway, round trip", 5000, "estimate",
          src_id="src-transfer-fixture", dates=MN_TH, attributes={"transfer_minutes": 100, "mode": "subway"}),
    offer("off-mnth-transfer-car", "transfers", "Metro Shuttle private car LGA, round trip", 9000, "quote",
          src_id="src-transfer-fixture", dates=MN_TH,
          attributes={"transfer_minutes": 50, "mode": "car", "route_ids": ["rt-lga-hotel-car", "rt-hotel-lga-car"]}),
    offer("off-mnth-adm-show", "admissions", "Starlight Theatre 'The Lighthouse Keeper' 19:00, 3 seats", 26700,
          "quote", src_id="src-venue-fixture", dates=MN_TH,
          attributes={"place_id": "pl-mn-show", "interest_tags": ["show"], "interest_score": 1,
                      "session_local": "2027-04-17T19:00"}),
]

# ---- Manhattan: three days across the DST change, refundable room + hold + cutoff (2027-03-13..15)
MN_DST = {"start": "2027-03-13", "end": "2027-03-15"}
OFFERS += [
    offer("off-mndst-air", "transport", "Skylark Air BOS-JFK round trip, 3 travelers", 52000, "quote",
          src_id="src-flight-fixture", dates=MN_DST,
          attributes={"origin": "BOS", "airport": "JFK", "depart_local": "2027-03-13T07:00",
                      "arrive_local": "2027-03-13T08:30", "return_depart_local": "2027-03-15T17:00",
                      "return_arrive_local": "2027-03-15T18:20", "bags_included": 3}),
    offer("off-mndst-hotel-std", "lodging", "Harbor Lantern Hotel, standard rate, 2 nights incl. fees", 50000,
          "quote", src_id="src-hotel-fixture", dates=MN_DST,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 2}),
    offer("off-mndst-hotel-flex", "lodging", "Harbor Lantern Hotel, flexible rate, 2 nights incl. fees", 58000,
          "quote", src_id="src-hotel-fixture", dates=MN_DST, terms="src-terms-hotel-flex-spring",
          attributes={"refundable": True, "comfort": 4, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "flexible", "nights": 2}),
    offer("off-mndst-hold-flex", "hold", "Refundable hold for the flexible rate, 2 nights", 10000, "refundable_hold",
          src_id="src-hotel-fixture", dates=MN_DST, parent="off-mndst-hotel-flex", included=False,
          attributes={"refundable": True}),
    offer("off-mndst-meals", "meals", "Family meals estimate, 3 days", 22500, "estimate",
          src_id="src-meals-fixture", dates=MN_DST, provider="meals-estimate",
          attributes={"basis": "2 adults x 3 days x 30.00 + 1 child x 3 days x 15.00"}),
    offer("off-mndst-transfer-subway", "transfers", "Airport transfers by subway and AirTrain, round trip", 6000,
          "estimate", src_id="src-transfer-fixture", dates=MN_DST,
          attributes={"transfer_minutes": 90, "mode": "subway",
                      "route_ids": ["rt-jfk-hotel-subway", "rt-hotel-jfk-subway"]}),
    offer("off-mndst-transfer-car", "transfers", "Metro Shuttle private car, round trip", 9000, "quote",
          src_id="src-transfer-fixture", dates=MN_DST,
          attributes={"transfer_minutes": 40, "mode": "car", "route_ids": ["rt-jfk-hotel-car", "rt-hotel-jfk-car"]}),
    offer("off-mndst-adm-museum", "admissions", "Meridian Museum timed entry 09:30 (Saturday), 3 tickets", 7500,
          "quote", src_id="src-venue-fixture", dates=MN_DST,
          attributes={"place_id": "pl-museum-main", "interest_tags": ["museum"], "interest_score": 1,
                      "session_local": "2027-03-13T09:30"}),
    offer("off-mndst-adm-program", "admissions", "Meridian Museum family discovery program 09:30 (Saturday), 3 places",
          19500, "quote", src_id="src-venue-fixture", dates=MN_DST,
          attributes={"place_id": "pl-museum-main", "interest_tags": ["museum", "family_program"],
                      "interest_score": 2, "session_local": "2027-03-13T09:30"}),
]

# ---- Manhattan: local day inside the short-range forecast and an active advisory (2026-12-14)
MN_FC = {"start": "2026-12-14", "end": "2026-12-14"}
NOROOM_ = {"adults": 2, "children": 1, "rooms": 0}
OFFERS += [
    offer("off-mnfc-meals", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=MN_FC, party=NOROOM_, provider="meals-estimate"),
    offer("off-mnfc-transfer-subway", "transfers", "Subway fares within Manhattan, round trip", 1200, "estimate",
          src_id="src-transfer-fixture", dates=MN_FC, party=NOROOM_,
          attributes={"transfer_minutes": 30, "mode": "subway"}),
    offer("off-mnfc-adm-museum", "admissions", "Meridian Museum timed entry 09:30, 3 tickets", 7500, "quote",
          src_id="src-venue-fixture", dates=MN_FC, party=NOROOM_,
          attributes={"place_id": "pl-museum-main", "interest_tags": ["museum"], "interest_score": 1,
                      "session_local": "2026-12-14T09:30"}),
]

# ---- Brooklyn: theme park day (2027-05-22) and a seasonal-closure counterexample (2027-03-20)
BK_TP = {"start": "2027-05-22", "end": "2027-05-22"}
BK_SC = {"start": "2027-03-20", "end": "2027-03-20"}
OFFERS += [
    offer("off-bktp-meals", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=BK_TP, party=NOROOM_, provider="meals-estimate"),
    offer("off-bktp-transfer-subway", "transfers", "Subway fares Manhattan-Coney shore, round trip", 2400, "estimate",
          src_id="src-transfer-fixture", dates=BK_TP, party=NOROOM_,
          attributes={"transfer_minutes": 110, "mode": "subway"}),
    offer("off-bktp-adm-wonder", "admissions", "Boardwalk Wonder Park ride pass, 3 riders", 12000, "quote",
          src_id="src-venue-fixture", dates=BK_TP, party=NOROOM_,
          attributes={"place_id": "pl-bk-wonder-park", "interest_tags": ["theme_park", "outdoor"],
                      "interest_score": 1}),
    offer("off-bksc-meals", "meals", "Family meals estimate, 1 day", 9000, "estimate",
          src_id="src-meals-fixture", dates=BK_SC, party=NOROOM_, provider="meals-estimate"),
    offer("off-bksc-transfer-subway", "transfers", "Subway fares Manhattan-Coney shore, round trip", 2400, "estimate",
          src_id="src-transfer-fixture", dates=BK_SC, party=NOROOM_,
          attributes={"transfer_minutes": 110, "mode": "subway"}),
    offer("off-bksc-adm-wonder", "admissions", "Boardwalk Wonder Park ride pass, 3 riders (reseller listing)", 12000,
          "quote", src_id="src-venue-fixture", dates=BK_SC, party=NOROOM_,
          attributes={"place_id": "pl-bk-wonder-park", "interest_tags": ["theme_park", "outdoor"],
                      "interest_score": 1}),
]

# ---- Queens: three days, two nights; the cheaper inn quote has already expired (2027-03-26..28)
QN_EX = {"start": "2027-03-26", "end": "2027-03-28"}
OFFERS += [
    offer("off-qnex-air", "transport", "Skylark Air Main BOS-JFK round trip, 3 travelers, bags included", 45000,
          "quote", src_id="src-flight-fixture", dates=QN_EX,
          attributes={"origin": "BOS", "airport": "JFK", "depart_local": "2027-03-26T07:30",
                      "arrive_local": "2027-03-26T09:00", "return_depart_local": "2027-03-28T17:00",
                      "return_arrive_local": "2027-03-28T18:20", "bags_included": 3, "fare_class": "main"}),
    dict(offer("off-qnex-hotel-promo", "lodging", "Flushing Garden Inn, family room promo, 2 nights", 36000, "quote",
               src_id="src-hotel-fixture", dates=QN_EX, expires="2026-12-12T04:59:00Z",
               attributes={"refundable": None, "comfort": 3, "place_id": "pl-qn-inn", "max_occupancy": 4,
                           "nights": 2, "expired_fixture": True}),
         checked_at="2026-12-10T15:00:00Z"),
    offer("off-qnex-hotel", "lodging", "Flushing Garden Inn, family room, 2 nights", 42000, "quote",
          src_id="src-hotel-fixture", dates=QN_EX,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-qn-inn", "max_occupancy": 4, "nights": 2}),
    offer("off-qnex-meals", "meals", "Family meals estimate, 3 days", 19500, "estimate",
          src_id="src-meals-fixture", dates=QN_EX, provider="meals-estimate",
          attributes={"basis": "2 adults x 3 days x 25.00 + 1 child x 3 days x 15.00"}),
    offer("off-qnex-transfer-subway", "transfers", "Airport transfers by subway and bus, round trip", 5000,
          "estimate", src_id="src-transfer-fixture", dates=QN_EX,
          attributes={"transfer_minutes": 80, "mode": "subway", "route_ids": ["rt-jfk-inn-subway", "rt-inn-jfk-subway"]}),
    offer("off-qnex-adm-science", "admissions", "Queens Hall of Wonders, 3 tickets", 6000, "quote",
          src_id="src-venue-fixture", dates=QN_EX,
          attributes={"place_id": "pl-qn-science", "interest_tags": ["museum", "science"], "interest_score": 1}),
]

# ---- Bronx: two days with an occasion event and a fee-bearing timed entry (2027-04-24..25)
BX_MD = {"start": "2027-04-24", "end": "2027-04-25"}
OFFERS += [
    offer("off-bxmd-air", "transport", "Skylark Air BOS-LGA round trip, 3 travelers", 47000, "quote",
          src_id="src-flight-fixture", dates=BX_MD,
          attributes={"origin": "BOS", "airport": "LGA", "depart_local": "2027-04-24T07:00",
                      "arrive_local": "2027-04-24T08:15", "return_depart_local": "2027-04-25T17:00",
                      "return_arrive_local": "2027-04-25T18:15", "bags_included": 3}),
    offer("off-bxmd-hotel", "lodging", "Harbor Lantern Hotel, standard rate, 1 night incl. fees", 27000, "quote",
          src_id="src-hotel-fixture", dates=BX_MD,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 1}),
    offer("off-bxmd-meals", "meals", "Family meals estimate, 2 days", 15000, "estimate",
          src_id="src-meals-fixture", dates=BX_MD, provider="meals-estimate"),
    offer("off-bxmd-transfer-car", "transfers", "Metro Shuttle private car LGA, round trip", 9000, "quote",
          src_id="src-transfer-fixture", dates=BX_MD,
          attributes={"transfer_minutes": 50, "mode": "car", "route_ids": ["rt-lga-hotel-car", "rt-hotel-lga-car"]}),
    offer("off-bxmd-adm-wildlife", "admissions", "Northwood Wildlife Park timed entry 10:00 (Sunday), 3 tickets",
          11400, "quote", src_id="src-venue-fixture", dates=BX_MD,
          attributes={"place_id": "pl-bx-wildlife", "interest_tags": ["outdoor", "animals", "family"],
                      "interest_score": 2, "session_local": "2027-04-25T10:00"}),
    offer("off-bxmd-fee-wildlife", "mandatory_fee", "Northwood Wildlife Park reservation fee", 600, "quote",
          src_id="src-venue-fixture", dates=BX_MD, parent="off-bxmd-adm-wildlife",
          attributes={"basis": "per booking"}),
    offer("off-bxmd-adm-orchid", "admissions", "Botanic Hall Orchid Show, Sunday 11:00 entry, 3 tickets", 7500,
          "quote", src_id="src-venue-fixture", dates=BX_MD,
          attributes={"place_id": "pl-bx-orchid-show", "interest_tags": ["occasion", "garden"],
                      "interest_score": 1, "session_local": "2027-04-25T11:00"}),
]

# ---- Staten Island: two days ending on the last eligible horizon day (2027-06-29..30)
SI_HZ = {"start": "2027-06-29", "end": "2027-06-30"}
OFFERS += [
    offer("off-sihz-air", "transport", "Skylark Air BOS-JFK round trip, 3 travelers", 45000, "quote",
          src_id="src-flight-fixture", dates=SI_HZ,
          attributes={"origin": "BOS", "airport": "JFK", "depart_local": "2027-06-29T07:00",
                      "arrive_local": "2027-06-29T08:30", "return_depart_local": "2027-06-30T18:00",
                      "return_arrive_local": "2027-06-30T19:20", "bags_included": 3}),
    offer("off-sihz-hotel", "lodging", "Harbor Lantern Hotel, standard rate, 1 night incl. fees", 29000, "quote",
          src_id="src-hotel-fixture", dates=SI_HZ,
          attributes={"refundable": None, "comfort": 3, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                      "rate_class": "standard", "nights": 1}),
    offer("off-sihz-meals", "meals", "Family meals estimate, 2 days", 15000, "estimate",
          src_id="src-meals-fixture", dates=SI_HZ, provider="meals-estimate"),
    offer("off-sihz-transfer-subway", "transfers", "Airport transfers by subway and AirTrain, round trip", 6000,
          "estimate", src_id="src-transfer-fixture", dates=SI_HZ,
          attributes={"transfer_minutes": 90, "mode": "subway",
                      "route_ids": ["rt-jfk-hotel-subway", "rt-hotel-jfk-subway"]}),
    offer("off-sihz-adm-museum", "admissions", "Snug Cove Maritime Museum, 3 tickets", 3600, "quote",
          src_id="src-venue-fixture", dates=SI_HZ,
          attributes={"place_id": "pl-si-museum", "interest_tags": ["museum"], "interest_score": 1}),
]


# ---------------------------------------------------------------------- places
def opening(dates, open_, close):
    return [{"date": d, "open": open_, "close": close} for d in dates]


ALL_DAYS = ["2027-01-16", "2027-01-17", "2027-02-13", "2027-02-14", "2027-02-20", "2027-02-21",
            "2027-03-13", "2027-04-10", "2027-05-15", "2027-05-16"]
# W04d breadth trip days (never the worked-case dates, so the worked search is unchanged).
ALL_DAYS += ["2026-12-14", "2027-03-14", "2027-03-15", "2027-03-20", "2027-03-26", "2027-03-27", "2027-03-28",
             "2027-04-17", "2027-04-18", "2027-04-24", "2027-04-25", "2027-05-22", "2027-06-29", "2027-06-30"]


def place(id_, name, borough, category, setting, duration, reservation, cost_basis, cost_minor, *,
          step_free=True, dietary=None, pet=False, hours=None, timed_entry=None, lat=40.75, lon=-73.98,
          review_based=False, photo=None, src_id="src-venue-fixture", kind="poi", **extra):
    rec = {
        "id": id_, "name": name, "kind": kind, "borough": borough, "category": category, "setting": setting,
        "duration_min": duration, "reservation": reservation, "cost_basis": cost_basis, "cost_minor": cost_minor,
        "step_free": step_free, "dietary": dietary, "pet_friendly": pet,
        "opening": hours if hours is not None else opening(ALL_DAYS, "09:00", "17:00"),
        "timed_entry": timed_entry, "lat": lat, "lon": lon, "review_based": review_based, "photo": photo,
        "maps_query": f"{name}, {borough}, New York, NY", "source_id": src_id,
    }
    rec.update(extra)
    return rec


PLACES = [
    # --- infrastructure (kind != poi, category null) ---
    place("pl-airport-jfk", "JFK Airport Terminal 4 (arrivals)", "Queens", None, "indoor", 0, "not_required",
          "n/a", 0, kind="airport", hours=[], lat=40.6441, lon=-73.7822, src_id="src-routes-fixture"),
    place("pl-airport-lga", "LaGuardia Airport Terminal B (arrivals)", "Queens", None, "indoor", 0, "not_required",
          "n/a", 0, kind="airport", hours=[], lat=40.7740, lon=-73.8720, src_id="src-routes-fixture"),
    place("pl-hotel-midtown", "Harbor Lantern Hotel (fictional)", "Manhattan", None, "indoor", 0, "required",
          "see lodging offers", 0, kind="lodging", hours=[], lat=40.7540, lon=-73.9840, src_id="src-hotel-fixture"),
    place("pl-qn-inn", "Flushing Garden Inn (fictional)", "Queens", None, "indoor", 0, "required",
          "see lodging offers", 0, kind="lodging", hours=[], lat=40.7590, lon=-73.8300, src_id="src-hotel-fixture"),
    place("pl-mn-ferry-terminal", "Whitehall Harbor Ferry Terminal (fictional)", "Manhattan", None, "indoor", 0,
          "not_required", "free crossing", 0, kind="terminal", hours=[], lat=40.7013, lon=-74.0132,
          src_id="src-ferry-fixture"),
    place("pl-si-ferry-terminal", "St. George Harbor Ferry Terminal (fictional)", "Staten Island", None, "indoor", 0,
          "not_required", "free crossing", 0, kind="terminal", hours=[], lat=40.6437, lon=-74.0736,
          src_id="src-ferry-fixture"),

    # --- Manhattan ---
    place("pl-museum-main", "Meridian Museum of Natural Wonders (fictional)", "Manhattan", "museum", "indoor", 60,
          "required", "per party timed ticket: 2 adults x 30.00 + 1 child x 15.00", 7500, step_free=True,
          hours=opening(ALL_DAYS, "09:00", "17:00"), timed_entry="09:30", lat=40.7813, lon=-73.9740,
          photo={"file": "photos/pl-museum-main.svg", "credit": "Travel Planner project (synthetic illustration)",
                 "alt": "Stylised museum facade with columns and a banner", "licence": "project-authored"},
          last_entry="16:00", interest_tags=["museum", "family"]),
    place("pl-museum-annex", "Meridian Museum Annex (fictional)", "Manhattan", "museum", "indoor", 45,
          "not_required", "free with any Meridian ticket", 0, step_free=None,
          hours=opening(ALL_DAYS, "10:00", "16:00"), lat=40.7820, lon=-73.9725, last_entry="15:30",
          interest_tags=["museum"]),
    place("pl-lunch-veg", "Green Lantern Kitchen (fictional)", "Manhattan", "restaurant", "indoor", 45,
          "not_required", "estimate: 3 diners x 20.00", 6000, dietary=["vegetarian", "vegan_options", "kids_menu"],
          hours=opening(ALL_DAYS, "11:00", "21:00"), lat=40.7420, lon=-73.9930, src_id="src-dining-fixture"),
    place("pl-rest-plaza", "Quiet Court Garden Plaza (fictional)", "Manhattan", "outdoor", "outdoor", 30,
          "not_required", "free", 0, hours=opening(ALL_DAYS, "07:00", "20:00"), lat=40.7423, lon=-73.9925,
          pet=True, rest_spot=True),
    place("pl-mn-show", "Starlight Theatre: 'The Lighthouse Keeper' (fictional)", "Manhattan", "show", "indoor", 150,
          "required", "3 seats x 89.00", 26700, hours=opening(["2027-01-16", "2027-02-20", "2027-04-17"], "19:00", "21:30"),
          timed_entry="19:00", lat=40.7590, lon=-73.9860, last_entry="19:00"),
    place("pl-mn-gallery-late", "Lumen Gallery (fictional)", "Manhattan", "museum", "indoor", 60, "required",
          "3 tickets x 20.00", 6000, hours=opening(["2027-02-20"], "10:00", "16:00"), lat=40.7480, lon=-74.0050,
          last_entry="15:00"),

    # --- Brooklyn ---
    place("pl-bk-park", "Greenmeadow Park (fictional)", "Brooklyn", "outdoor", "outdoor", 90, "not_required",
          "free", 0, pet=True, hours=opening(ALL_DAYS, "06:00", "21:00"), lat=40.6620, lon=-73.9690,
          slow_pace=True),
    place("pl-bk-veg-cafe", "Sprout & Stone Cafe (fictional)", "Brooklyn", "restaurant", "indoor", 50,
          "not_required", "estimate: 3 diners x 18.00", 5400, dietary=["vegetarian", "vegan_options"],
          hours=opening(ALL_DAYS, "11:00", "16:00"), lat=40.6650, lon=-73.9800, src_id="src-dining-fixture",
          meal_slots=["lunch"]),
    place("pl-bk-hearth", "Hearthside Tavern (fictional)", "Brooklyn", "restaurant", "indoor", 75, "unknown",
          "estimate: 3 diners x 28.00", 8400, dietary=None, review_based=True,
          review_snippet="Cozy and unhurried; great for a slow family dinner. (synthetic review)",
          hours=opening(ALL_DAYS, "17:00", "22:00"), lat=40.6780, lon=-73.9790, src_id="src-reviews-fixture",
          meal_slots=["dinner"]),
    place("pl-bk-lantern", "Riverside Lantern Walk (fictional winter festival)", "Brooklyn", "occasion", "outdoor", 60,
          "required", "3 tickets x 15.00", 4500, hours=opening(["2027-03-13"], "17:00", "21:00"),
          lat=40.7020, lon=-73.9960),
    place("pl-bk-wonder-park", "Boardwalk Wonder Park (fictional)", "Brooklyn", "theme_park", "outdoor", 180,
          "not_required", "ride pass 3 x 40.00", 12000,
          hours=opening(["2027-04-10", "2027-05-15", "2027-05-16", "2027-05-22"], "11:00", "19:00"), lat=40.5750, lon=-73.9800,
          seasonal_note="Closed January-March"),

    # --- Queens ---
    place("pl-qn-science", "Queens Hall of Wonders (fictional)", "Queens", "museum", "indoor", 90, "not_required",
          "3 tickets x 20.00", 6000, hours=opening(ALL_DAYS, "10:00", "17:00"), lat=40.7470, lon=-73.8520),
    place("pl-qn-food-hall", "Main Street Night Market Hall (fictional)", "Queens", "restaurant", "mixed", 60,
          "not_required", "estimate: 3 diners x 15.00", 4500, dietary=["vegetarian", "halal"],
          hours=opening(ALL_DAYS, "11:00", "22:00"), lat=40.7580, lon=-73.8300, src_id="src-dining-fixture"),
    place("pl-qn-rink", "Meadow Lake Skate Rink (fictional)", "Queens", "outdoor", "outdoor", 60, "not_required",
          "skate rental 3 x 12.00", 3600, step_free=False, hours=opening(ALL_DAYS, "10:00", "18:00"),
          lat=40.7400, lon=-73.8400),

    # --- Bronx ---
    place("pl-bx-wildlife", "Northwood Wildlife Park (fictional)", "Bronx", "outdoor", "mixed", 180, "required",
          "timed entry 2 x 42.00 + 1 x 30.00, plus 6.00 reservation fee per booking", 12000, step_free=True,
          hours=opening(ALL_DAYS, "10:00", "17:00"), timed_entry="10:00", lat=40.8506, lon=-73.8769,
          last_entry="15:30"),
    place("pl-bx-orchid-show", "Botanic Hall Orchid Show (fictional occasion)", "Bronx", "occasion", "indoor", 75,
          "required", "3 tickets x 25.00", 7500, hours=opening(["2027-04-10", "2027-04-24", "2027-04-25"], "10:00", "18:00"),
          lat=40.8623, lon=-73.8800),
    place("pl-bx-arthur-lunch", "Arthur Lane Trattoria (fictional)", "Bronx", "restaurant", "indoor", 60,
          "not_required", "estimate: 3 diners x 22.00", 6600, dietary=["vegetarian"],
          hours=opening(ALL_DAYS, "11:30", "21:00"), lat=40.8550, lon=-73.8880, src_id="src-dining-fixture"),

    # --- Staten Island ---
    place("pl-si-greenbelt", "Greenbelt Ranger Trail (fictional)", "Staten Island", "outdoor", "outdoor", 140,
          "required", "guided walk 3 x 10.00", 3000, step_free=False,
          hours=opening(["2027-05-15", "2027-05-16"], "14:00", "16:20"), timed_entry="14:00",
          lat=40.5900, lon=-74.1400, weather_sensitive=True, weather_alternative="pl-si-museum"),
    place("pl-si-museum", "Snug Cove Maritime Museum (fictional)", "Staten Island", "museum", "indoor", 75,
          "not_required", "3 tickets x 12.00", 3600, hours=opening(ALL_DAYS, "10:00", "16:00"),
          lat=40.6440, lon=-74.1020),
]


# ---------------------------------------------------------------------- routes
def route(id_, a, b, mode, minutes, *, step_free=True, available=True, src_id="src-routes-fixture", **extra):
    r = {"id": id_, "from_place": a, "to_place": b, "mode": mode, "minutes": minutes, "step_free": step_free,
         "available": available, "source_id": src_id}
    r.update(extra)
    return r


ROUTES = [
    # worked case: airport transfers (each way; offers carry the round trip 90 vs 40)
    route("rt-jfk-hotel-subway", "pl-airport-jfk", "pl-hotel-midtown", "subway", 45),
    route("rt-hotel-jfk-subway", "pl-hotel-midtown", "pl-airport-jfk", "subway", 45),
    route("rt-jfk-hotel-car", "pl-airport-jfk", "pl-hotel-midtown", "car", 20),
    route("rt-hotel-jfk-car", "pl-hotel-midtown", "pl-airport-jfk", "car", 20),
    # worked case: the Manhattan day excerpt
    route("rt-hotel-museum-subway", "pl-hotel-midtown", "pl-museum-main", "subway", 15),
    route("rt-museum-annex-walk", "pl-museum-main", "pl-museum-annex", "walk", 5),
    route("rt-museum-lunch-subway", "pl-museum-main", "pl-lunch-veg", "subway", 20, buffer_min=15,
          buffer_note="walk to station and allow for delay"),
    route("rt-lunch-rest-walk", "pl-lunch-veg", "pl-rest-plaza", "walk", 0, buffer_min=0,
          buffer_note="same block; rest follows lunch directly"),
    route("rt-rest-hotel-subway", "pl-rest-plaza", "pl-hotel-midtown", "subway", 15),
    route("rt-hotel-show-walk", "pl-hotel-midtown", "pl-mn-show", "walk", 12),
    route("rt-hotel-lunch-subway", "pl-hotel-midtown", "pl-lunch-veg", "subway", 15),
    # Manhattan counterexample
    route("rt-lga-gallery-car", "pl-airport-lga", "pl-mn-gallery-late", "car", 25),
    route("rt-lga-hotel-car", "pl-airport-lga", "pl-hotel-midtown", "car", 25),
    route("rt-hotel-lga-car", "pl-hotel-midtown", "pl-airport-lga", "car", 25),
    route("rt-hotel-gallery-subway", "pl-hotel-midtown", "pl-mn-gallery-late", "subway", 15),
    # Brooklyn (between and within boroughs)
    route("rt-hotel-bk-veg-subway", "pl-hotel-midtown", "pl-bk-veg-cafe", "subway", 35),
    route("rt-bk-veg-park-walk", "pl-bk-veg-cafe", "pl-bk-park", "walk", 10),
    route("rt-bk-park-hearth-walk", "pl-bk-park", "pl-bk-hearth", "walk", 15),
    route("rt-bk-park-lantern-subway", "pl-bk-park", "pl-bk-lantern", "subway", 20),
    route("rt-bk-hearth-lantern-subway", "pl-bk-hearth", "pl-bk-lantern", "subway", 15),
    route("rt-bk-lantern-hotel-subway", "pl-bk-lantern", "pl-hotel-midtown", "subway", 30),
    route("rt-bk-park-wonder-subway", "pl-bk-park", "pl-bk-wonder-park", "subway", 40),
    route("rt-hotel-bk-wonder-subway", "pl-hotel-midtown", "pl-bk-wonder-park", "subway", 55),
    route("rt-bk-wonder-hotel-subway", "pl-bk-wonder-park", "pl-hotel-midtown", "subway", 55),
    # Queens
    route("rt-lga-inn-bus", "pl-airport-lga", "pl-qn-inn", "bus", 30),
    route("rt-jfk-inn-subway", "pl-airport-jfk", "pl-qn-inn", "subway", 40),
    route("rt-inn-jfk-subway", "pl-qn-inn", "pl-airport-jfk", "subway", 40),
    route("rt-inn-science-subway", "pl-qn-inn", "pl-qn-science", "subway", 15),
    route("rt-science-foodhall-subway", "pl-qn-science", "pl-qn-food-hall", "subway", 15),
    route("rt-science-rink-walk", "pl-qn-science", "pl-qn-rink", "walk", 12, step_free=False),
    route("rt-foodhall-inn-walk", "pl-qn-food-hall", "pl-qn-inn", "walk", 8),
    route("rt-inn-mn-show-subway", "pl-qn-inn", "pl-mn-show", "subway", 50),
    # Bronx: accessible connecting leg unavailable
    route("rt-hotel-bx-wildlife-subway", "pl-hotel-midtown", "pl-bx-wildlife", "subway", 45, step_free=False),
    route("rt-hotel-bx-wildlife-accessible", "pl-hotel-midtown", "pl-bx-wildlife", "bus", 60, step_free=True,
          available=False, unavailable_reason="Step-free shuttle connection suspended on 2027-04-10 (synthetic)"),
    route("rt-bx-wildlife-hotel-subway", "pl-bx-wildlife", "pl-hotel-midtown", "subway", 45, step_free=False),
    route("rt-bx-wildlife-orchid-walk", "pl-bx-wildlife", "pl-bx-orchid-show", "walk", 15),
    route("rt-bx-wildlife-lunch-walk", "pl-bx-wildlife", "pl-bx-arthur-lunch", "walk", 10),
    route("rt-hotel-bx-orchid-subway", "pl-hotel-midtown", "pl-bx-orchid-show", "subway", 50),
    route("rt-bx-orchid-hotel-subway", "pl-bx-orchid-show", "pl-hotel-midtown", "subway", 50),
    # Staten Island: fixed ferry departures with a boarding buffer
    route("rt-hotel-mn-ferry-subway", "pl-hotel-midtown", "pl-mn-ferry-terminal", "subway", 20),
    route("rt-si-ferry-out", "pl-mn-ferry-terminal", "pl-si-ferry-terminal", "ferry", 25, src_id="src-ferry-fixture",
          departures_local=["09:00", "10:00", "11:00", "12:00"], boarding_buffer_min=10),
    route("rt-si-ferry-return", "pl-si-ferry-terminal", "pl-mn-ferry-terminal", "ferry", 25,
          src_id="src-ferry-fixture", departures_local=["13:00", "15:00", "16:00", "17:00"], boarding_buffer_min=10,
          last_departure_note="Spring weekend schedule: last return crossing 17:00 (synthetic)"),
    route("rt-si-terminal-greenbelt-bus", "pl-si-ferry-terminal", "pl-si-greenbelt", "bus", 35, step_free=False),
    route("rt-si-greenbelt-terminal-bus", "pl-si-greenbelt", "pl-si-ferry-terminal", "bus", 35, step_free=False),
    route("rt-si-terminal-museum-walk", "pl-si-ferry-terminal", "pl-si-museum", "walk", 10),
    route("rt-si-museum-terminal-walk", "pl-si-museum", "pl-si-ferry-terminal", "walk", 10),
    route("rt-mn-ferry-hotel-subway", "pl-mn-ferry-terminal", "pl-hotel-midtown", "subway", 20),
]


# --------------------------------------------------------------------- clauses
def clause(id_, offer_id, version, src_ver, section, text, cutoff, before, after, group=None, **extra):
    c = {"id": id_, "offer_id": offer_id, "offer_version": version, "source_version_id": src_ver,
         "section": section, "text": text, "kind": "cancellation", "cutoff_local": cutoff, "cutoff_zone": ZONE,
         "penalty_before_minor": before, "penalty_after_minor": after, "currency": "USD",
         "conflict_group": group, "source_id": src_ver}
    c.update(extra)
    return c


CLAUSES = [
    clause("cl-hotel-flex-cancel", "off-hotel-flex", 1, "src-terms-hotel-flex-v1", "Cancellation · refundable room",
           "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night charge "
           "is retained.", "2027-01-15T18:00", 0, 32000),
    clause("cl-air-saver-nonrefundable", "off-qn-air-saver", 1, "src-terms-air-saver", "4.1 Saver fares",
           "Saver fares are non-refundable. Cancelling forfeits the full fare.", "2027-02-12T07:00", 38000, 38000,
           group="cg-air-saver-cancel"),
    clause("cl-air-saver-24h", "off-qn-air-saver", 1, "src-terms-air-saver", "7.2 Changes and cancellations",
           "All fares may be cancelled up to 24 hours before departure for a fee of USD 75 per traveler; "
           "after that the fare is forfeited.", "2027-02-12T07:00", 22500, 38000, group="cg-air-saver-cancel"),
    clause("cl-mndst-flex-cancel", "off-mndst-hotel-flex", 1, "src-terms-hotel-flex-spring",
           "Cancellation · refundable room",
           "Cancel before March 12 at 16:00 New York time for a full refund. From 16:00, one night (USD 290) "
           "is retained.", "2027-03-12T16:00", 0, 29000),
]

# Resort-fee revision (kept out of offers.json so the base worked case stays 99500/102500/105500/111500).
REVISION = {
    "id": "rev-hotel-flex-v2",
    "description": "Later quote revision: off-hotel-flex version 2 discloses a USD 20.00 mandatory resort fee. "
                   "A NEW run that loads this revision prices flexible_comfort at 107500; saved selections keep "
                   "their original amounts (version 1).",
    "effective_after": "2026-12-14T15:00:00Z",
    "source_id": "src-terms-hotel-flex-v2",
    "replaces": [{"offer_id": "off-hotel-flex", "from_version": 1, "to_version": 2}],
    "offers": [
        dict(offer("off-hotel-flex", "lodging", "Harbor Lantern Hotel, flexible rate, 1 night incl. fees", 32000,
                   "quote", src_id="src-hotel-fixture", terms="src-terms-hotel-flex-v2", version=2,
                   attributes={"refundable": True, "comfort": 4, "place_id": "pl-hotel-midtown", "max_occupancy": 3,
                               "rate_class": "flexible", "nights": 1}),
             checked_at="2026-12-14T15:00:00Z"),
        dict(offer("off-fee-hotel-flex-resort", "mandatory_fee", "Harbor Lantern resort fee, flexible rate", 2000,
                   "quote", src_id="src-hotel-fixture", parent="off-hotel-flex", provider="hotel-fixture",
                   attributes={"basis": "per room per night", "parent_offer_version": 2}),
             checked_at="2026-12-14T15:00:00Z"),
    ],
    "clauses": [
        clause("cl-hotel-flex-cancel-v2", "off-hotel-flex", 2, "src-terms-hotel-flex-v2",
               "Cancellation · refundable room",
               "Cancel before January 15 at 18:00 New York time for a full refund. From 18:00, the one-night "
               "charge is retained. The resort fee is refunded with any cancellation.", "2027-01-15T18:00", 0, 32000),
    ],
    "expected": {"flexible_comfort_cash_total_minor": 107500},
}


# --------------------------------------------------------- notices / forecast
NOTICES = [
    {"id": "feed-nyc-alerts", "type": "feed", "name": "NYC area alerts (synthetic)", "area": "New York City",
     "issuer": "Synthetic NYC notice feed", "status": "ok", "last_attempt_at": "2026-12-13T19:50:00Z",
     "last_success_at": "2026-12-13T19:50:00Z", "source_id": "src-notices-fixture"},
    {"id": "feed-harbor-ferry", "type": "feed", "name": "Harbor Ferry service notices (fictional)",
     "area": "Upper New York Bay crossings", "issuer": "Harbor Ferry (fictional)", "status": "never_succeeded",
     "last_attempt_at": "2026-12-13T19:50:00Z", "last_success_at": None,
     "display": "No successful check yet", "source_id": "src-notices-fixture"},
    {"id": "ntc-winter-weather-advisory", "type": "notice", "feed_id": "feed-nyc-alerts",
     "area": "Manhattan; Brooklyn; Queens", "issuer": "Synthetic NYC notice feed",
     "headline": "Winter weather advisory: light snow and slick sidewalks (synthetic)",
     "severity": "moderate", "active_from": "2026-12-13T17:00:00Z", "active_to": "2026-12-15T05:00:00Z",
     "url": f"{SUP}/alerts/nyc/ntc-winter-weather-advisory", "status": "active", "source_id": "src-notices-fixture"},
    {"id": "ntc-subway-weekend-work", "type": "notice", "feed_id": "feed-nyc-alerts", "area": "Bronx",
     "issuer": "Synthetic NYC notice feed", "headline": "Weekend line work ended (synthetic)", "severity": "minor",
     "active_from": "2026-12-05T05:00:00Z", "active_to": "2026-12-07T10:00:00Z",
     "url": f"{SUP}/alerts/nyc/ntc-subway-weekend-work", "status": "expired", "source_id": "src-notices-fixture"},
]

_DAILY = [("2026-12-13", 3, -2, 60, "Light snow showers"), ("2026-12-14", 1, -4, 40, "Flurries ending"),
          ("2026-12-15", 2, -3, 10, "Sunny and cold"), ("2026-12-16", 4, -1, 10, "Mostly sunny"),
          ("2026-12-17", 6, 1, 30, "Clouds increasing"), ("2026-12-18", 7, 3, 70, "Rain"),
          ("2026-12-19", 5, 0, 20, "Partly cloudy"), ("2026-12-20", 3, -2, 10, "Sunny")]
FORECAST = [
    {"id": f"fc-{d}", "type": "daily", "date": d, "area": "New York City", "high_c": hi, "low_c": lo,
     "precip_pct": pp, "summary": s, "issued_at": "2026-12-13T18:00:00Z", "checked_at": "2026-12-13T19:50:00Z",
     "valid_until": "2026-12-21T04:59:00Z", "source_id": "src-forecast-fixture"}
    for d, hi, lo, pp, s in _DAILY
] + [
    {"id": f"fc-seasonal-{m:02d}", "type": "seasonal", "month": m, "area": "New York City",
     "reference_period": "synthetic 30-year normals (project-authored, illustrative)",
     "typical_high_c": hi, "typical_low_c": lo, "packing": pack, "source_id": "src-seasonal-fixture"}
    for m, hi, lo, pack in [
        (1, 4, -3, "Warm coat, hat, gloves, waterproof boots; layers for heated museums."),
        (2, 5, -2, "Warm coat, gloves, waterproof boots."),
        (3, 10, 2, "Mid-weight jacket, umbrella."),
        (4, 16, 7, "Light jacket, umbrella, comfortable walking shoes."),
        (5, 22, 12, "Light layers, sun hat, umbrella for showers."),
        (6, 27, 18, "Breathable clothing, sunscreen, water bottle."),
    ]
]

CONTACTS = [
    {"id": "ct-911", "name": "Emergency (police, fire, ambulance)", "kind": "emergency", "phone": "911",
     "url": None, "jurisdiction": "United States", "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
    {"id": "ct-311", "name": "NYC non-emergency city services", "kind": "city_services", "phone": "311",
     "url": None, "jurisdiction": "New York City", "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
    {"id": "ct-visitor-desk", "name": "Synthetic NYC visitor help desk (fictional)", "kind": "visitor_info",
     "phone": "+1-212-555-0100", "url": f"{SUP}/contacts/visitor-desk", "jurisdiction": "New York City",
     "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
    {"id": "ct-hotel-front-desk", "name": "Harbor Lantern Hotel front desk (fictional)", "kind": "supplier",
     "phone": "+1-212-555-0142", "url": f"{SUP}/harbor-lantern-hotel/contact", "jurisdiction": "New York City",
     "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
    {"id": "ct-airline-desk", "name": "Skylark Air customer care (fictional)", "kind": "supplier",
     "phone": "+1-617-555-0175", "url": f"{SUP}/skylark-air/contact", "jurisdiction": "United States",
     "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
    {"id": "ct-ferry-info", "name": "Harbor Ferry information line (fictional)", "kind": "transport",
     "phone": "+1-718-555-0123", "url": f"{SUP}/harbor-ferry/contact", "jurisdiction": "New York City",
     "last_verified": "2026-12-13", "source_id": "src-contacts-fixture"},
]


# ------------------------------------------------------------------- scenarios
def brief(dates, *, origin="BOS", local_only=False, rooms=1, budget=120000, required=(), preferred=(),
          interests=(), child_age_bands=("6-12",)):
    return {"destination": "nyc", "origin": origin, "local_only": local_only, "dates": dict(dates),
            "party": {"adults": 2, "child_age_bands": list(child_age_bands), "rooms": rooms},
            "budget": {"currency": "USD", "minor": budget}, "required": list(required),
            "preferred": list(preferred), "interests": list(interests)}


def case(case_id, split, reqs, b, expect, **extra):
    c = {"case_id": case_id, "split": split, "requirements": reqs, "clock": CLOCK, "dataset": "nyc-offers/v1",
         "brief": b, "expect": expect}
    c.update(extra)
    return c


SCENARIOS = {
    "manhattan": {
        "id": "scn-manhattan", "borough": "Manhattan",
        "focus": "Timed museum entry, Broadway curtain, public-transit transfer",
        "counterexample": "Last entry conflicts with arrival time",
        "cases": [
            case("dev-family-weekend", "dev", ["TP-03", "TP-04", "TP-05", "TP-06", "TP-07"],
                 brief(WORKED, required=["vegetarian_lunch"], preferred=["museum", "slow_pace"], interests=["museum"]),
                 {"feasible": True,
                  "cash_totals_minor": {"value": 99500, "balanced": 102500, "flexible_comfort": 105500,
                                        "interest_led": 111500},
                  "value_offer_ids": ["off-air-bos-jfk", "off-hotel-std", "off-meals-family", "off-transfer-subway",
                                      "off-adm-museum"],
                  "holds_total_minor_when_flex": 10000,
                  "at_cap_100000": {"labels": ["value"],
                                    "missing": {"balanced": "over_cap", "flexible_comfort": "over_cap",
                                                "interest_led": "over_cap"}},
                  "day_excerpt": {"date": "2027-01-16", "rows": [
                      ["09:30", "10:30", "visit", "pl-museum-main", 60],
                      ["10:30", "10:45", "buffer", "rt-museum-lunch-subway", 15],
                      ["10:45", "11:05", "travel", "rt-museum-lunch-subway", 20],
                      ["11:05", "11:50", "meal", "pl-lunch-veg", 45],
                      ["11:50", "12:20", "rest", "pl-rest-plaza", 30]]},
                  "policy": [
                      {"offer_id": "off-hotel-flex", "scenario_time_local": "2027-01-15T17:59", "status": "supported",
                       "penalty_minor": 0, "clause_ids": ["cl-hotel-flex-cancel"]},
                      {"offer_id": "off-hotel-flex", "scenario_time_local": "2027-01-15T18:00", "status": "supported",
                       "penalty_minor": 32000, "clause_ids": ["cl-hotel-flex-cancel"]},
                      {"offer_id": "off-hotel-std", "scenario_time_local": "2027-01-15T18:00", "status": "unknown",
                       "reason": "no clause for this rate"}],
                  "step_free_required_excludes": ["pl-museum-annex"]}),
            case("gold-mn-last-entry", "gold-candidate", ["TP-04", "TP-05"],
                 brief(MN, interests=["museum"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "last_entry_conflict",
                               "ref_ids": ["pl-mn-gallery-late", "off-mn-air-late", "rt-lga-gallery-car"],
                               "explanation": "Flight lands LGA 14:45; fastest leg to Lumen Gallery is 25 min "
                                              "(arrive 15:10) but last entry is 15:00 on 2027-02-20 and the gallery "
                                              "is closed on 2027-02-21. The only admissions offer cannot be "
                                              "scheduled."}}),
            case("gold-mn-theater", "gold-candidate", ["TP-03", "TP-04", "TP-05", "TP-07"],
                 brief(MN_TH, budget=130000, interests=["show"]),
                 {"feasible": True,
                  "cash_totals_minor": {"value": 119700, "balanced": 123700},
                  "value_offer_ids": ["off-mnth-air", "off-mnth-hotel", "off-mnth-meals", "off-mnth-transfer-subway",
                                      "off-mnth-adm-show"],
                  "missing": {"flexible_comfort": "no_refundable_lodging", "interest_led": "no_distinct_choice"},
                  "day_excerpt": {"date": "2027-04-17", "rows": [["19:00", "21:30", "visit", "pl-mn-show", 150]]}},
                 explanation="Fixed pieces 46000 air + 27000 room + 15000 meals = 88000; the only admission is the "
                             "19:00 show (26700). Subway combo 88000+5000+26700 = 119700 (value). Car combo "
                             "88000+9000+26700 = 123700 is the only distinct one left for balanced. No refundable "
                             "room -> flexible_comfort no_refundable_lodging; both combos taken -> interest_led "
                             "no_distinct_choice. The curtain is a timed entry: visit 19:00-21:30 (150 min)."),
            case("gold-mn-dst-flex", "gold-candidate", ["TP-03", "TP-04", "TP-05", "TP-06"],
                 brief(MN_DST, budget=150000, preferred=["museum"], interests=["museum"]),
                 {"feasible": True,
                  "cash_totals_minor": {"value": 138000, "balanced": 141000, "flexible_comfort": 146000,
                                        "interest_led": 150000},
                  "holds_total_minor": {"value": 0, "balanced": 0, "flexible_comfort": 10000, "interest_led": 0},
                  "value_offer_ids": ["off-mndst-air", "off-mndst-hotel-std", "off-mndst-meals",
                                      "off-mndst-transfer-subway", "off-mndst-adm-museum"],
                  "day_excerpt": {"date": "2027-03-13", "rows": [["09:30", "10:30", "visit", "pl-museum-main", 60]]},
                  "policy": [
                      {"offer_id": "off-mndst-hotel-flex", "scenario_time_local": "2027-03-12T15:59",
                       "status": "supported", "penalty_minor": 0, "clause_ids": ["cl-mndst-flex-cancel"]},
                      {"offer_id": "off-mndst-hotel-flex", "scenario_time_local": "2027-03-12T16:00",
                       "status": "supported", "penalty_minor": 29000, "clause_ids": ["cl-mndst-flex-cancel"]},
                      {"offer_id": "off-mndst-hotel-flex", "scenario_time_local": None, "status": "needs_input"},
                      {"offer_id": "off-mndst-hotel-std", "scenario_time_local": "2027-03-12T15:59",
                       "status": "unknown"}]},
                 explanation="Base 52000 air + 22500 meals = 74500. Value: std 50000 + subway 6000 + museum 7500 "
                             "-> 138000. Balanced (cash + USD 1/min): std+car+museum 141000+40 min = 145000 beats "
                             "std+subway+museum 138000+90 = 147000 -> 141000. Flexible: flex 58000+subway+museum = "
                             "146000 with the 10000 hold outside cash. Interest-led: program (score 2) std+subway = "
                             "74500+50000+6000+19500 = 150000, exactly at the 150000 cap (inclusive). The trip "
                             "crosses the 2027-03-14 DST change (UTC-5 -> UTC-4), so Sunday/Monday rows are "
                             "local+4 h in UTC. Saturday 09:30 timed entry: JFK 08:30 + 45 subway = 09:15 at the "
                             "hotel, +15 to the museum = 09:30, visit 09:30-10:30. Clause cutoff 2027-03-12 16:00 New "
                             "York: 15:59 -> 0, 16:00 -> 29000; no time -> needs_input; std rate has no clause -> "
                             "unknown."),
            case("gold-mn-forecast-advisory", "gold-candidate", ["TP-04", "TP-08"],
                 brief(MN_FC, origin=None, local_only=True, rooms=0, budget=30000, interests=["museum"]),
                 {"feasible": True, "value_cash_total_minor": 17700,
                  "value_offer_ids": ["off-mnfc-meals", "off-mnfc-transfer-subway", "off-mnfc-adm-museum"],
                  "weather_label": "Forecast", "forecast_id": "fc-2026-12-14",
                  "active_notices": ["ntc-winter-weather-advisory"]},
                 explanation="Meals 9000 + subway 1200 + museum 7500 = 17700. 2026-12-14 is inside the short-range "
                             "forecast (daily rows 2026-12-13..20, valid until 2026-12-21T04:59Z), so weather is "
                             "'Forecast' (fc-2026-12-14: high 1 C, low -4 C, flurries ending), not 'Seasonal'. The "
                             "winter weather advisory covers Manhattan and is active until 2026-12-15T05:00Z "
                             "(midnight New York), so it applies all day and must link its original notice."),
        ],
    },
    "brooklyn": {
        "id": "scn-brooklyn", "borough": "Brooklyn",
        "focus": "Vegetarian dining, park and slow family afternoon",
        "counterexample": "Dinner lacks evidence for a required restriction",
        "start_place": "pl-hotel-midtown",
        "cases": [
            case("gold-bk-veg-lunch", "gold-candidate", ["TP-02", "TP-04", "TP-07"],
                 brief(BK, origin=None, local_only=True, rooms=0, budget=30000,
                       required=["vegetarian_lunch"], preferred=["slow_pace", "outdoor"], interests=["occasion"]),
                 {"feasible": True, "value_cash_total_minor": 15500,
                  "value_offer_ids": ["off-bk-meals", "off-bk-transfer-subway", "off-bk-adm-lantern"],
                  "evidence": {"vegetarian_lunch": "pl-bk-veg-cafe"}}),
            case("gold-bk-veg-dinner", "gold-candidate", ["TP-02"],
                 brief(BK, origin=None, local_only=True, rooms=0, budget=30000,
                       required=["vegetarian_dinner"], preferred=["slow_pace"], interests=["occasion"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "required_evidence_missing", "ref_ids": ["pl-bk-hearth"],
                               "explanation": "The only dinner place open in the evening slot (Hearthside Tavern) "
                                              "has dietary: null; its review snippet is opinion only and cannot "
                                              "support a required vegetarian dinner. Sprout & Stone closes at "
                                              "16:00 and serves lunch only."}}),
            case("gold-bk-veg-dinner-preferred", "gold-candidate", ["TP-02", "TP-05"],
                 brief(BK, origin=None, local_only=True, rooms=0, budget=30000,
                       preferred=["vegetarian_dinner", "slow_pace"], interests=["occasion"]),
                 {"feasible": True, "value_cash_total_minor": 15500,
                  "value_offer_ids": ["off-bk-meals", "off-bk-transfer-subway", "off-bk-adm-lantern"],
                  "tradeoff": "vegetarian_dinner"},
                 explanation="Same day as gold-bk-veg-dinner but the vegetarian dinner is Preferred, not Required. "
                             "Hearthside (dietary null) still cannot evidence it, so the plan stays feasible and "
                             "the miss becomes a trade-off. Value = meals 9000 + subway 2000 + lantern 4500 = "
                             "15500."),
            case("gold-bk-theme-park", "gold-candidate", ["TP-03", "TP-04", "TP-07"],
                 brief(BK_TP, origin=None, local_only=True, rooms=0, budget=30000, interests=["theme_park"]),
                 {"feasible": True, "value_cash_total_minor": 23400,
                  "value_offer_ids": ["off-bktp-meals", "off-bktp-transfer-subway", "off-bktp-adm-wonder"]},
                 explanation="Boardwalk Wonder Park is open 11:00-19:00 on 2027-05-22 (180-min visit). Value = "
                             "meals 9000 + subway 2400 + ride pass 3 x 40.00 = 12000 -> 23400, under the 30000 cap."),
            case("gold-bk-seasonal-closed", "gold-candidate", ["TP-04", "TP-07"],
                 brief(BK_SC, origin=None, local_only=True, rooms=0, budget=30000, interests=["theme_park"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "venue_closed", "ref_ids": ["off-bksc-adm-wonder", "pl-bk-wonder-park"],
                               "explanation": "The only admissions offer is a Wonder Park ride pass, but the park "
                                              "has no opening window on 2027-03-20 (seasonal note: closed "
                                              "January-March). The visit cannot fit any opening, so no plan "
                                              "exists even though the cash total (23400) is under the cap."}},
                 explanation="Seasonal closure: offer dated 2027-03-20 for a venue whose calendar lists only "
                             "April/May dates. A visit must fit the opening window (TP-04), so nothing is feasible."),
        ],
    },
    "queens": {
        "id": "scn-queens", "borough": "Queens",
        "focus": "Airport arrival buffer, accommodation occupancy, multi-leg transit",
        "counterexample": "Low advertised fare costs more after party baggage",
        "cases": [
            case("gold-qn-bags", "gold-candidate", ["TP-03", "TP-05"],
                 brief(QN, interests=["museum"]),
                 {"feasible": True, "value_cash_total_minor": 90000,
                  "value_offer_ids": ["off-qn-air-std", "off-qn-hotel", "off-qn-meals", "off-qn-transfer-subway",
                                      "off-qn-adm-science"],
                  "not_value": {"off-qn-air-saver": "headline 38000 + mandatory bag fees 10500 = 48500 > 45000"},
                  "excluded": {"off-qn-hotel-small": "max_occupancy 2 < party of 3"}}),
            case("gold-qn-bags-cap", "gold-candidate", ["TP-03", "TP-05"],
                 brief(QN, budget=89000, interests=["museum"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "over_cap",
                               "ref_ids": ["off-qn-air-saver", "off-qn-bagfee-out", "off-qn-bagfee-ret"],
                               "explanation": "Cheapest eligible plan is 90000 (main fare). The saver headline "
                                              "would suggest 83000, but mandatory bag fees (2 x 5250) raise it to "
                                              "93500, so nothing fits a 89000 cap. A planner that ignores "
                                              "mandatory fees would wrongly report feasible."}}),
            {"case_id": "gold-qn-saver-conflict", "split": "gold-candidate", "requirements": ["TP-06"],
             "clock": CLOCK, "dataset": "nyc-offers/v1",
             "policy_question": {"offer_id": "off-qn-air-saver", "question": "What would it cost to cancel?",
                                 "scenario_time_local": "2027-02-10T12:00"},
             "expect": {"status": "conflict", "clause_ids": ["cl-air-saver-24h", "cl-air-saver-nonrefundable"],
                        "penalty_minor": None,
                        "reason": "Sections 4.1 and 7.2 of the same terms version disagree (forfeit 38000 vs "
                                  "fee 22500)."}},
            case("gold-qn-expired-quote", "gold-candidate", ["TP-01", "TP-03", "TP-05"],
                 brief(QN_EX, interests=["museum"]),
                 {"feasible": True, "value_cash_total_minor": 117500,
                  "value_offer_ids": ["off-qnex-air", "off-qnex-hotel", "off-qnex-meals", "off-qnex-transfer-subway",
                                      "off-qnex-adm-science"],
                  "missing": {"balanced": "no_distinct_choice", "flexible_comfort": "no_refundable_lodging",
                              "interest_led": "no_distinct_choice"},
                  "excluded": {"off-qnex-hotel-promo": "quote_expired (expires 2026-12-12T04:59Z, before the "
                                                       "2026-12-13 15:00 clock)"}},
                 explanation="Three days, two nights. The 36000 promo inn quote expired 2026-12-11 23:59 New York, "
                             "so it is excluded. Value = air 45000 + inn 42000 + meals 19500 + subway 5000 + museum "
                             "6000 = 117500 (an engine that kept the expired quote would say 111500). One combo "
                             "remains: balanced/interest_led no_distinct_choice, flexible no_refundable_lodging."),
            case("gold-qn-party-mismatch", "gold-candidate", ["TP-01", "TP-02"],
                 brief(QN, interests=["museum"], child_age_bands=("6-12", "2-5")),
                 {"feasible": False,
                  "missing": {"value": "infeasible", "balanced": "infeasible", "interest_led": "infeasible"},
                  "blocking": {"reason_code": "infeasible", "ref_ids": ["off-qn-air-std", "off-qn-hotel"],
                               "explanation": "Every Queens quote for 2027-02-13..14 covers 2 adults + 1 child; "
                                              "this party is 2 adults + 2 children. A quote must cover the whole "
                                              "party, so none joins the search."}},
                 explanation="Party eligibility: offers join only when party matches exactly (000 section 3). With "
                             "a second child (age 2-5) no transport, lodging or admission covers the party -> no "
                             "plan, reason infeasible (no evidence was missing; nothing was offered)."),
            {"case_id": "gold-qn-rooms-reject", "split": "gold-candidate", "requirements": ["TP-01"],
             "clock": CLOCK, "dataset": "nyc-offers/v1",
             "brief": brief(QN, rooms=3, interests=["museum"]),
             "expect": {"error": {"status": 422, "code": "inconsistent_party", "field": "party.rooms"}},
             "explanation": "Rooms vs party: 3 rooms for 2 adults breaks 1 <= rooms <= adults (001 section 4.5), "
                            "so the brief is rejected with inconsistent_party on party.rooms before any search."},
        ],
    },
    "bronx": {
        "id": "scn-bronx", "borough": "Bronx",
        "focus": "Family attraction, mobility requirements and reservation fees",
        "counterexample": "Venue is open but the accessible connecting leg is unavailable",
        "start_place": "pl-hotel-midtown",
        "cases": [
            case("gold-bx-family", "gold-candidate", ["TP-03", "TP-04"],
                 brief(BX, origin=None, local_only=True, rooms=0, budget=40000, interests=["outdoor"]),
                 {"feasible": True, "value_cash_total_minor": 22800,
                  "value_offer_ids": ["off-bx-meals", "off-bx-transfer-subway", "off-bx-adm-wildlife"],
                  "mandatory_fees": {"off-bx-fee-reservation": 600}}),
            case("gold-bx-step-free", "gold-candidate", ["TP-02", "TP-04"],
                 brief(BX, origin=None, local_only=True, rooms=0, budget=40000, required=["step_free"],
                       interests=["outdoor"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "accessible_leg_unavailable",
                               "ref_ids": ["rt-hotel-bx-wildlife-accessible", "pl-bx-wildlife"],
                               "explanation": "Northwood Wildlife Park is open and step-free, but the only "
                                              "step-free connection (rt-hotel-bx-wildlife-accessible) has "
                                              "available:false; the subway leg is not step-free."}}),
            case("gold-bx-cap-fee", "gold-candidate", ["TP-03", "TP-05"],
                 brief(BX, origin=None, local_only=True, rooms=0, budget=22799, interests=["outdoor"]),
                 {"feasible": False,
                  "missing": {"value": "over_cap"},
                  "blocking": {"reason_code": "over_cap", "ref_ids": ["off-bx-adm-wildlife", "off-bx-fee-reservation"],
                               "explanation": "meals 9000 + subway 1800 + wildlife 11400 + mandatory reservation "
                                              "fee 600 = 22800, one cent over the 22799 cap. Without the fee it "
                                              "would be 22200 and fit."}},
                 explanation="Cap boundary with a mandatory fee: the only combo costs 22800 including the 600 "
                             "itemized fee; a cap of 22799 leaves nothing (value over_cap). gold-bx-family shows "
                             "the same combo at 22800 is feasible under a 40000 cap."),
            case("gold-bx-veg-lunch", "gold-candidate", ["TP-02", "TP-04"],
                 brief(BX, origin=None, local_only=True, rooms=0, budget=40000, required=["vegetarian_lunch"],
                       interests=["outdoor"]),
                 {"feasible": True, "value_cash_total_minor": 22800,
                  "value_offer_ids": ["off-bx-meals", "off-bx-transfer-subway", "off-bx-adm-wildlife"],
                  "evidence": {"vegetarian_lunch": "pl-bx-arthur-lunch"}},
                 explanation="Required vegetarian lunch with evidence: Arthur Lane Trattoria lists vegetarian, "
                             "opens 11:30, and is a 10-min walk from the park. Wildlife 10:00-13:00, 15-min stop "
                             "buffer, 10-min walk, lunch 13:25-14:25 (before 15:00, so it is a lunch). Value = 9000 + 1800 + 11400 + fee 600 = 22800."),
            case("gold-bx-weekend", "gold-candidate", ["TP-03", "TP-05", "TP-07"],
                 brief(BX_MD, interests=["outdoor", "occasion"]),
                 {"feasible": True,
                  "cash_totals_minor": {"value": 105500, "balanced": 110000},
                  "value_offer_ids": ["off-bxmd-air", "off-bxmd-hotel", "off-bxmd-meals", "off-bxmd-transfer-car",
                                      "off-bxmd-adm-orchid"],
                  "missing": {"flexible_comfort": "no_refundable_lodging", "interest_led": "no_distinct_choice"},
                  "mandatory_fees": {"off-bxmd-fee-wildlife": 600},
                  "day_excerpt": {"date": "2027-04-25",
                                  "rows": [["11:00", "12:15", "visit", "pl-bx-orchid-show", 75]]}},
                 explanation="Base 47000 air + 27000 room + 15000 meals + 9000 car = 98000. Orchid Show (occasion) "
                             "7500 -> 105500 (value). Wildlife 11400 + mandatory fee 600 -> 110000, the only "
                             "distinct combo left, so balanced. No refundable room -> no_refundable_lodging; the "
                             "higher-interest wildlife combo is already balanced -> interest_led no_distinct_choice. "
                             "The orchid ticket is dated Sunday 2027-04-25 11:00, so the visit is 11:00-12:15 "
                             "(75 min) that day: subway 50 min from the hotel, back by 13:05, well before the "
                             "14:35 latest leave for the 17:00 LGA flight (120-min airport buffer + 25-min car)."),
        ],
    },
    "staten-island": {
        "id": "scn-staten-island", "borough": "Staten Island",
        "focus": "Ferry transfer, outdoor schedule and weather alternative",
        "counterexample": "Return crossing misses a fixed departure buffer",
        "start_place": "pl-hotel-midtown",
        "cases": [
            case("gold-si-museum", "gold-candidate", ["TP-04", "TP-08"],
                 brief(SI_B, origin=None, local_only=True, rooms=0, budget=30000, interests=["museum"]),
                 {"feasible": True, "value_cash_total_minor": 13600,
                  "value_offer_ids": ["off-si-meals-b", "off-si-transfer-b", "off-si-adm-museum"],
                  "weather_label": "Seasonal"}),
            case("gold-si-ferry-buffer", "gold-candidate", ["TP-04"],
                 brief(SI_A, origin=None, local_only=True, rooms=0, budget=30000, interests=["outdoor"]),
                 {"feasible": False,
                  "blocking": {"reason_code": "departure_buffer_missed",
                               "ref_ids": ["rt-si-ferry-return", "rt-si-greenbelt-terminal-bus", "pl-si-greenbelt"],
                               "explanation": "Ranger walk ends 16:20; bus to St. George takes 35 min (16:55); the "
                                              "last return crossing departs 17:00 and needs a 10-min boarding "
                                              "buffer (by 16:50). Missed by 5 minutes; no later crossing."}}),
            case("gold-si-flex-dates", "gold-candidate", ["TP-01", "TP-04", "TP-05"],
                 dict(brief(SI_A, origin=None, local_only=True, rooms=0, budget=30000, interests=["outdoor"]),
                      dates={"earliest": "2027-05-15", "latest": "2027-05-16", "days": 1}),
                 {"feasible": True, "best_start": "2027-05-16", "value_total_on_best_start_minor": 13600,
                  "value_ids_on_best_start": ["off-si-meals-b", "off-si-transfer-b", "off-si-adm-museum"],
                  "rejected_start": {"2027-05-15": "departure_buffer_missed (13500 would be cheaper)"}},
                 explanation="Flexible one-day window 05-15..05-16. 05-15 is cheaper (9000+1500+3000 = 13500) but "
                             "infeasible: walk ends 16:20, bus 35 min -> 16:55, last ferry 17:00 needs boarding by "
                             "16:50. 05-16 works: 9000 + 1000 + 3600 = 13600, so value is 13600 on 2027-05-16."),
            case("gold-si-step-free", "gold-candidate", ["TP-02", "TP-07"],
                 brief(SI_A, origin=None, local_only=True, rooms=0, budget=30000, required=["step_free"],
                       interests=["outdoor"]),
                 {"feasible": False,
                  "missing": {"value": "infeasible"},
                  "blocking": {"reason_code": "required_condition_unmet", "ref_ids": ["pl-si-greenbelt"],
                               "explanation": "The only admission (Greenbelt ranger walk) has step_free: false, a "
                                              "known failure of a required condition; nothing else is offered on "
                                              "2027-05-15."}},
                 explanation="Required step-free access with a known 'no' (not unknown): the walk is excluded with "
                             "required_condition_unmet and no admissions remain, so no plan (infeasible, not "
                             "insufficient_evidence)."),
            case("gold-si-horizon-edge", "gold-candidate", ["TP-01", "TP-04", "TP-08"],
                 brief(SI_HZ, interests=["museum"]),
                 {"feasible": True, "value_cash_total_minor": 98600,
                  "value_offer_ids": ["off-sihz-air", "off-sihz-hotel", "off-sihz-meals", "off-sihz-transfer-subway",
                                      "off-sihz-adm-museum"],
                  "weather_label": "Seasonal", "feed_status": {"feed-harbor-ferry": "No successful check yet"}},
                 explanation="Ends 2027-06-30, the last eligible day for a 2026-12-13 clock (D01), so it is accepted "
                             "and planned. Value = 45000 + 29000 + 15000 + 6000 + 3600 = 98600. Ferry: JFK 08:30 + 45 "
                             "-> hotel 09:15, +20 -> Whitehall 09:35, board by 09:50 for 10:00, St. George 10:25, "
                             "museum 10:35-11:50, back for the 13:00 crossing. Beyond the forecast range -> "
                             "'Seasonal' (June packing); the ferry notice feed has never succeeded."),
        ],
    },
}

PHOTO_SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 200" role="img" aria-label="Stylised museum facade with columns and a banner">
  <rect width="320" height="200" fill="#eef2f7"/>
  <polygon points="40,70 160,20 280,70" fill="#8a9bb3"/>
  <rect x="50" y="70" width="220" height="12" fill="#6f8099"/>
  <g fill="#c9d3e0">
    <rect x="64" y="86" width="18" height="84"/><rect x="104" y="86" width="18" height="84"/>
    <rect x="198" y="86" width="18" height="84"/><rect x="238" y="86" width="18" height="84"/>
  </g>
  <rect x="140" y="96" width="40" height="74" fill="#3d5a80"/>
  <text x="160" y="58" font-family="sans-serif" font-size="12" text-anchor="middle" fill="#fff">MERIDIAN</text>
  <rect x="30" y="170" width="260" height="10" fill="#6f8099"/>
</svg>
"""


def dump(path: Path, data) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def main() -> None:
    dump(OUT / "sources.json", SOURCES)
    dump(OUT / "offers.json", OFFERS)
    dump(OUT / "places.json", PLACES)
    dump(OUT / "routes.json", ROUTES)
    dump(OUT / "clauses.json", CLAUSES)
    dump(OUT / "notices.json", NOTICES)
    dump(OUT / "forecast.json", FORECAST)
    dump(OUT / "contacts.json", CONTACTS)
    dump(OUT / "revisions" / "off-hotel-flex-v2.json", REVISION)
    for name, scn in SCENARIOS.items():
        dump(OUT / "scenarios" / f"{name}.json", scn)
    (OUT / "photos").mkdir(parents=True, exist_ok=True)
    (OUT / "photos" / "pl-museum-main.svg").write_text(PHOTO_SVG, encoding="utf-8")
    print(f"wrote {OUT}")


if __name__ == "__main__":
    main()
