import type {
  ErrorBody,
  EventPage,
  PolicyAnswer,
  PolicyQuestion,
  RunStatus,
  Selection,
  SelectionRequest,
  TripBrief,
  Trip,
  TripPatch,
  VariantsResponse,
} from './types';

export const API_BASE = '/api/v1';

/** Typed error raised for any non-2xx response. `errors` holds every field error (422). */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly field: string | null;
  readonly retryable: boolean;
  readonly errors: ErrorBody[];

  constructor(status: number, errors: ErrorBody[]) {
    const first = errors[0] ?? { code: `http_${status}`, field: null, retryable: status >= 500 };
    super(first.message ?? first.code);
    this.name = 'ApiError';
    this.status = status;
    this.code = first.code;
    this.field = first.field ?? null;
    this.retryable = first.retryable ?? false;
    this.errors = errors.length ? errors : [first];
  }

  /** Optimistic-concurrency conflict: 409/412 stale_revision. */
  get isStale(): boolean {
    return this.code === 'stale_revision' || this.status === 412;
  }
}

/** Network failure (no HTTP response at all). */
export class NetworkError extends Error {
  constructor(cause: unknown) {
    super('Network unavailable');
    this.name = 'NetworkError';
    this.cause = cause;
  }
}

/** Parse either `{error:{...}}` or `{errors:[...]}` into a flat list. */
export function parseErrorEnvelope(status: number, body: unknown): ErrorBody[] {
  if (body && typeof body === 'object') {
    const b = body as Record<string, unknown>;
    if (Array.isArray(b.errors)) return b.errors as ErrorBody[];
    if (b.error && typeof b.error === 'object') return [b.error as ErrorBody];
  }
  return [{ code: `http_${status}`, field: null, retryable: status >= 500 || status === 429 }];
}

export interface RequestOptions {
  method?: string;
  body?: unknown;
  headers?: Record<string, string>;
  signal?: AbortSignal;
  contentType?: string;
}

export interface ApiResponse<T> { data: T; headers: Headers; status: number }

export async function request<T>(path: string, opts: RequestOptions = {}): Promise<ApiResponse<T>> {
  const headers: Record<string, string> = { Accept: 'application/json', ...opts.headers };
  if (opts.body !== undefined) headers['Content-Type'] = opts.contentType ?? 'application/json';
  let res: Response;
  try {
    res = await fetch(`${API_BASE}${path}`, {
      method: opts.method ?? 'GET',
      headers,
      body: opts.body === undefined ? undefined : JSON.stringify(opts.body),
      credentials: 'same-origin',
      signal: opts.signal,
    });
  } catch (err) {
    if ((err as Error)?.name === 'AbortError') throw err;
    throw new NetworkError(err);
  }
  const text = await res.text();
  let json: unknown = null;
  if (text) {
    try {
      json = JSON.parse(text);
    } catch {
      json = null;
    }
  }
  if (!res.ok) throw new ApiError(res.status, parseErrorEnvelope(res.status, json));
  return { data: json as T, headers: res.headers, status: res.status };
}

export function newIdempotencyKey(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  // Fallback for non-secure contexts without randomUUID: RFC 4122 v4 from getRandomValues.
  const b = c!.getRandomValues(new Uint8Array(16));
  b[6] = (b[6] & 0x0f) | 0x40;
  b[8] = (b[8] & 0x3f) | 0x80;
  const h = [...b].map((x) => x.toString(16).padStart(2, '0')).join('');
  return `${h.slice(0, 8)}-${h.slice(8, 12)}-${h.slice(12, 16)}-${h.slice(16, 20)}-${h.slice(20)}`;
}

export interface TripHandle extends Trip { etag: string }

function etagOf(headers: Headers, revision: number): string {
  return headers.get('ETag') ?? `"${revision}"`;
}

export const api = {
  async createTrip(brief: TripBrief): Promise<TripHandle> {
    const r = await request<Trip>('/trips', { method: 'POST', body: brief });
    return { ...r.data, etag: etagOf(r.headers, r.data.revision) };
  },

  /** RFC 7396 merge patch with If-Match (quoted revision); 412 → ApiError(isStale), 428 if missing. */
  async patchTrip(tripId: string, etag: string, patch: TripPatch): Promise<TripHandle> {
    const r = await request<Trip>(`/trips/${encodeURIComponent(tripId)}`, {
      method: 'PATCH',
      body: patch,
      contentType: 'application/merge-patch+json',
      headers: { 'If-Match': etag },
    });
    return { ...r.data, etag: etagOf(r.headers, r.data.revision) };
  },

  /** 202 RunStatus (queued). Same key + body → same run; 409 idempotency_conflict / stale_revision. */
  async createRun(tripId: string, tripRevision: number, idempotencyKey = newIdempotencyKey()) {
    const r = await request<RunStatus>(`/trips/${encodeURIComponent(tripId)}/runs`, {
      method: 'POST',
      body: { trip_revision: tripRevision },
      headers: { 'Idempotency-Key': idempotencyKey },
    });
    return r.data;
  },

  async getRun(runId: string) {
    return (await request<RunStatus>(`/runs/${encodeURIComponent(runId)}`)).data;
  },

  async listEvents(runId: string, after: number, signal?: AbortSignal) {
    return (await request<EventPage>(`/runs/${encodeURIComponent(runId)}/events?after=${after}`, { signal })).data;
  },

  async getVariants(runId: string) {
    return (await request<VariantsResponse>(`/runs/${encodeURIComponent(runId)}/variants`)).data;
  },

  async cancelRun(runId: string) {
    return (await request<RunStatus>(`/runs/${encodeURIComponent(runId)}/cancel`, { method: 'POST' })).data;
  },

  async putSelection(tripId: string, body: SelectionRequest) {
    return (await request<Selection>(`/trips/${encodeURIComponent(tripId)}/selection`, { method: 'PUT', body })).data;
  },

  /** Returns null on 404 (nothing saved yet). */
  async getSelection(tripId: string): Promise<Selection | null> {
    try {
      return (await request<Selection>(`/trips/${encodeURIComponent(tripId)}/selection`)).data;
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) return null;
      throw err;
    }
  },

  async askPolicy(runId: string, q: PolicyQuestion) {
    return (await request<PolicyAnswer>(`/runs/${encodeURIComponent(runId)}/policy-answers`, { method: 'POST', body: q })).data;
  },
};
