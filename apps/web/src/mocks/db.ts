import type { Selection, Trip, TripBrief } from '../api/types';

export interface MockRun {
  run_id: string;
  trip_id: string;
  trip_revision: number;
  brief: TripBrief;
  created_at: number;
  canceled_at: number | null;
  key: string;
  body: string;
}

export interface MockDb {
  trips: Record<string, Trip>;
  runs: Record<string, MockRun>;
  selections: Record<string, Selection>;
}

const KEY = 'tp.mockdb.v1';
let memory: MockDb | null = null;

const hasSession = () => {
  try {
    return typeof sessionStorage !== 'undefined';
  } catch {
    return false;
  }
};

/** Browser mock state lives in sessionStorage so a page reload keeps trips, runs and selections. */
export function readDb(): MockDb {
  if (memory) return memory;
  if (hasSession()) {
    try {
      const raw = sessionStorage.getItem(KEY);
      if (raw) return (memory = JSON.parse(raw) as MockDb);
    } catch {
      /* fall through */
    }
  }
  return (memory = { trips: {}, runs: {}, selections: {} });
}

export function writeDb(db: MockDb) {
  memory = db;
  if (hasSession()) sessionStorage.setItem(KEY, JSON.stringify(db));
}

export function resetDb() {
  memory = { trips: {}, runs: {}, selections: {} };
  if (hasSession()) sessionStorage.removeItem(KEY);
}
